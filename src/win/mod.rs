//! Everything that talks to Windows: start-up, the window and its messages.

pub mod audio;
pub mod brightness;
pub mod devices;
pub mod display;
pub mod gfx;
pub mod helper;
pub mod net;
pub mod panel;
pub mod power;
pub mod radio;
pub mod rates;
pub mod shell;
pub mod store;
pub mod system;
pub mod tray;
pub mod util;
pub mod worker;

use panel::{Effect, Panel, WIDTH};
use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use tray::{Line, WM_TRAY};
use windows::core::{w, BOOL, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::NetworkManagement::IpHelper::MIB_NOTIFICATION_TYPE;
use windows::Win32::NetworkManagement::IpHelper::{NotifyIpInterfaceChange, MIB_IPINTERFACE_ROW};
use windows::Win32::Networking::WinSock::AF_UNSPEC;
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, SetDefaultDllDirectories, LOAD_LIBRARY_SEARCH_SYSTEM32};
use windows::Win32::System::SystemInformation::GetTickCount64;
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::NIN_SELECT;
use windows::Win32::UI::WindowsAndMessaging::*;
use worker::{Cmd, WM_EVENTS};

/// The tray icon was chosen with the keyboard.
const NIN_KEYSELECT: u32 = NIN_SELECT | 1;
const CLASS: PCWSTR = w!("ToglPanel");
const WM_SHOW: u32 = WM_APP + 3;
const WM_NETWORK: u32 = WM_APP + 4;

const T_POLL: usize = 1;
const T_SECOND: usize = 2;
const T_EDGE: usize = 3;
const T_NETWORK: usize = 4;

thread_local! {
    static PANEL: RefCell<Option<Panel>> = const { RefCell::new(None) };
    static TICKS: Cell<u32> = const { Cell::new(0) };
    /// A menu or a question is open.
    static MODAL: Cell<bool> = const { Cell::new(false) };
    static HIDDEN_AT: Cell<u64> = const { Cell::new(0) };
    static TASKBAR_CREATED: Cell<u32> = const { Cell::new(0) };
}

static WINDOW: AtomicIsize = AtomicIsize::new(0);
static WATCHING: AtomicBool = AtomicBool::new(false);

/// Runs `f` on the panel. `None` while the panel is already in use further up
/// the call stack, which happens when Windows sends a message from inside a call.
fn with<T>(f: impl FnOnce(&mut Panel) -> T) -> Option<T> {
    PANEL.with(|p| p.try_borrow_mut().ok()?.as_mut().map(f))
}

pub fn run() {
    unsafe {
        // Before anything else: load DLLs from System32 only.
        let _ = SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32);
    }
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().is_some_and(|a| a == "--helper") {
        if let Some(name) = args.get(1) {
            helper::serve(name);
        }
        return;
    }
    // The panel works without admin rights. Started with them, it hands over to
    // a normal copy of itself.
    if helper::started_elevated() {
        let _com = util::Com::new();
        let exe = std::env::current_exe().unwrap_or_default();
        let again = args.iter().any(|a| a == "--again");
        if !again && shell::start_unelevated(&exe.to_string_lossy(), "--again").is_ok() {
            return;
        }
        // The panel never runs with admin rights without saying so.
        tray::tell(
            HWND::default(),
            "Togl was started with admin rights and could not switch to a normal start.\n\n\
             Start it with a double-click instead. Togl asks for admin rights when it needs them.",
        );
        return;
    }
    unsafe {
        let _mutex = CreateMutexW(None, false, w!("Local\\Togl-single-instance"));
        if GetLastError() == ERROR_ALREADY_EXISTS {
            if let Ok(other) = FindWindowW(CLASS, None) {
                let mut pid = 0;
                GetWindowThreadProcessId(other, Some(&mut pid));
                let _ = AllowSetForegroundWindow(pid);
                let _ = PostMessageW(Some(other), WM_SHOW, WPARAM(0), LPARAM(0));
            }
            return;
        }
        if let Err(e) = start(args.iter().any(|a| a == "--background")) {
            tray::tell(HWND::default(), &format!("Togl could not start.\n\n{}", e.message()));
        }
    }
}

unsafe fn start(background: bool) -> windows::core::Result<()> {
    unsafe {
        let module = GetModuleHandleW(None)?;
        let class = WNDCLASSW {
            style: CS_DROPSHADOW,
            lpfnWndProc: Some(window),
            hInstance: module.into(),
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            hIcon: LoadIconW(Some(module.into()), PCWSTR(1 as _)).unwrap_or_default(),
            lpszClassName: CLASS,
            ..Default::default()
        };
        if RegisterClassW(&class) == 0 {
            return Err(windows::core::Error::from_thread());
        }
        let hwnd = CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
            CLASS,
            w!("Togl"),
            WS_POPUP,
            0,
            0,
            WIDTH as i32,
            400,
            None,
            None,
            Some(module.into()),
            None,
        )?;
        WINDOW.store(hwnd.0 as isize, Ordering::Relaxed);
        let round = DWMWCP_ROUND;
        let _ = DwmSetWindowAttribute(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE, &round as *const _ as _, 4);
        TASKBAR_CREATED.set(RegisterWindowMessageW(w!("TaskbarCreated")));

        let panel = Panel::new(hwnd)?;
        let pinned = panel.pinned;
        PANEL.with(|p| *p.borrow_mut() = Some(panel));
        tray::add(hwnd);
        network_changed();
        if !background || pinned {
            show(hwnd);
        }

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        Ok(())
    }
}

/// Watches for a plugged or unplugged cable, once "Wi-Fi off on LAN" is used.
fn network_changed() {
    let wanted = store::get(|s| s.lan_wifi || s.wifi_owed);
    if wanted && !WATCHING.swap(true, Ordering::Relaxed) {
        let mut handle = HANDLE::default();
        unsafe {
            let _ = NotifyIpInterfaceChange(AF_UNSPEC, Some(on_network), None, true, &mut handle);
        }
    }
}

unsafe extern "system" fn on_network(_: *const c_void, _: *const MIB_IPINTERFACE_ROW, _: MIB_NOTIFICATION_TYPE) {
    let hwnd = HWND(WINDOW.load(Ordering::Relaxed) as _);
    unsafe {
        let _ = PostMessageW(Some(hwnd), WM_NETWORK, WPARAM(0), LPARAM(0));
    }
}

fn point(lp: LPARAM) -> POINT {
    POINT { x: lp.0 as i16 as i32, y: (lp.0 >> 16) as i16 as i32 }
}

fn logical(p: POINT) -> (f32, f32) {
    let scale = with(|p| p.scale).unwrap_or(1.0);
    (p.x as f32 / scale, p.y as f32 / scale)
}

unsafe extern "system" fn window(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let handled = unsafe { message(hwnd, msg, wp, lp) };
    effects(hwnd);
    handled.unwrap_or_else(|| unsafe { DefWindowProcW(hwnd, msg, wp, lp) })
}

unsafe fn message(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> Option<LRESULT> {
    let done = Some(LRESULT(0));
    unsafe {
        match msg {
            WM_PAINT => {
                let mut ps = PAINTSTRUCT::default();
                BeginPaint(hwnd, &mut ps);
                let mut r = RECT::default();
                let _ = GetClientRect(hwnd, &mut r);
                with(|p| p.paint(r.right as u32, r.bottom as u32));
                let _ = EndPaint(hwnd, &ps);
                done
            }
            WM_ERASEBKGND => Some(LRESULT(1)),
            WM_LBUTTONDOWN => {
                let (x, y) = logical(point(lp));
                SetCapture(hwnd);
                if with(|p| p.mouse_down(x, y)) == Some(true) && with(|p| p.dragging_tile()) == Some(true) {
                    SetTimer(Some(hwnd), T_EDGE, 100, None);
                }
                done
            }
            WM_MOUSEMOVE => {
                let (x, y) = logical(point(lp));
                with(|p| p.mouse_move(x, y));
                let mut t = TRACKMOUSEEVENT {
                    cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: hwnd,
                    dwHoverTime: 0,
                };
                let _ = TrackMouseEvent(&mut t);
                done
            }
            WM_LBUTTONUP => {
                let (x, y) = logical(point(lp));
                let _ = KillTimer(Some(hwnd), T_EDGE);
                with(|p| p.mouse_up(x, y));
                let _ = ReleaseCapture();
                seconds(hwnd);
                network_changed();
                done
            }
            WM_CAPTURECHANGED => {
                let _ = KillTimer(Some(hwnd), T_EDGE);
                with(|p| p.drag_lost());
                done
            }
            WM_MOUSELEAVE => {
                with(|p| p.mouse_left());
                done
            }
            WM_MOUSEWHEEL => {
                let mut at = point(lp);
                let _ = ScreenToClient(hwnd, &mut at);
                let (x, y) = logical(at);
                let up = (wp.0 >> 16) as i16 > 0;
                with(|p| p.wheel(x, y, up));
                done
            }
            WM_CHAR => {
                with(|p| p.typed(char::from_u32(wp.0 as u32).unwrap_or('\0')));
                done
            }
            WM_KEYDOWN => {
                let shift = GetKeyState(VK_SHIFT.0 as i32) < 0;
                match VIRTUAL_KEY(wp.0 as u16) {
                    VK_TAB => with(|p| p.tab(shift)),
                    VK_DOWN => with(|p| p.tab(false)),
                    VK_UP => with(|p| p.tab(true)),
                    // Bit 30: the key is held down and repeats.
                    VK_RETURN | VK_SPACE if lp.0 & (1 << 30) == 0 => with(|p| p.enter()),
                    VK_LEFT => with(|p| p.arrow(false, shift)),
                    VK_RIGHT => with(|p| p.arrow(true, shift)),
                    VK_PRIOR => with(|p| p.wheel(-1.0, -1.0, true)),
                    VK_NEXT => with(|p| p.wheel(-1.0, -1.0, false)),
                    VK_ESCAPE => with(|p| p.escape()),
                    _ => return None,
                };
                seconds(hwnd);
                network_changed();
                done
            }
            WM_ACTIVATE if wp.0 & 0xFFFF == WA_INACTIVE as usize => {
                let keep = MODAL.get() || with(|p| p.pinned || p.busy() || !p.visible).unwrap_or(true);
                if !keep {
                    hide(hwnd);
                }
                done
            }
            WM_TIMER => {
                match wp.0 {
                    T_POLL => {
                        let n = TICKS.get().wrapping_add(1);
                        TICKS.set(n);
                        with(|p| p.tick(n));
                    }
                    T_SECOND => {
                        with(|p| p.second());
                        seconds(hwnd);
                    }
                    T_EDGE => {
                        with(|p| p.edge());
                    }
                    T_NETWORK => {
                        let _ = KillTimer(Some(hwnd), T_NETWORK);
                        with(|p| p.workers.cmd(Cmd::Lan));
                    }
                    _ => {}
                }
                done
            }
            WM_EVENTS => {
                let list = worker::events();
                with(|p| p.events(list));
                done
            }
            // The address arrives a little after the cable, so look again when
            // it has been quiet for a moment.
            WM_NETWORK => {
                if store::get(|s| s.lan_wifi || s.wifi_owed) {
                    SetTimer(Some(hwnd), T_NETWORK, 2500, None);
                }
                done
            }
            WM_SETTINGCHANGE | WM_SYSCOLORCHANGE | WM_THEMECHANGED => {
                with(|p| {
                    p.colors_changed();
                    if p.visible {
                        p.workers.poll(false);
                    }
                });
                None
            }
            WM_DISPLAYCHANGE | WM_DPICHANGED => {
                if with(|p| p.visible) == Some(true) {
                    place(hwnd);
                    with(|p| p.workers.poll(true));
                }
                done
            }
            WM_EXITSIZEMOVE => {
                let mut r = RECT::default();
                let _ = GetWindowRect(hwnd, &mut r);
                if with(|p| p.pinned) == Some(true) {
                    store::change(|s| s.pinned_at = Some((r.left, r.top)));
                }
                done
            }
            WM_SHOW => {
                show(hwnd);
                done
            }
            WM_TRAY => {
                match lp.0 as u32 & 0xFFFF {
                    NIN_SELECT | NIN_KEYSELECT => {
                        // The click that closes the panel has already hidden it
                        // by taking the focus away.
                        let just_hidden = GetTickCount64() - HIDDEN_AT.get() < 300;
                        if with(|p| p.visible) == Some(true) {
                            hide(hwnd);
                        } else if !just_hidden {
                            show(hwnd);
                        }
                    }
                    WM_CONTEXTMENU => tray_menu(hwnd, POINT { x: wp.0 as i16 as i32, y: (wp.0 >> 16) as i16 as i32 }),
                    _ => {}
                }
                done
            }
            WM_ENDSESSION if wp.0 != 0 => {
                worker::give_wifi_back();
                done
            }
            WM_CLOSE => {
                hide(hwnd);
                done
            }
            WM_DESTROY => {
                PostQuitMessage(0);
                done
            }
            m if m == TASKBAR_CREATED.get() && m != 0 => {
                tray::add(hwnd);
                done
            }
            _ => None,
        }
    }
}

/// Keeps the one-second timer running exactly while the countdown needs it.
fn seconds(hwnd: HWND) {
    thread_local!(static RUNNING: Cell<bool> = const { Cell::new(false) });
    let wanted = with(|p| p.timer_running()).unwrap_or(false);
    if wanted != RUNNING.replace(wanted) {
        unsafe {
            if wanted {
                SetTimer(Some(hwnd), T_SECOND, 1000, None);
            } else {
                let _ = KillTimer(Some(hwnd), T_SECOND);
            }
        }
    }
}

fn effects(hwnd: HWND) {
    loop {
        let Some(list) = with(|p| std::mem::take(&mut p.effects)) else { return };
        if list.is_empty() {
            return;
        }
        for e in list {
            match e {
                Effect::Place => place(hwnd),
                Effect::Hide => hide(hwnd),
                Effect::MoveWindow => unsafe {
                    let _ = ReleaseCapture();
                    SendMessageW(hwnd, WM_NCLBUTTONDOWN, Some(WPARAM(HTCAPTION as usize)), Some(LPARAM(0)));
                },
                Effect::PickCurrency { from } => pick_currency(hwnd, from),
                Effect::Confirm(tile, text) => {
                    let yes = modal(|| tray::ask(hwnd, &text));
                    with(|p| p.confirmed(tile, yes));
                }
                Effect::ConfirmReset => {
                    if modal(|| tray::ask(hwnd, "Put all tiles back to their first order and size?")) {
                        with(|p| p.reset_layout());
                    }
                }
            }
        }
    }
}

fn modal<T>(f: impl FnOnce() -> T) -> T {
    let before = MODAL.replace(true);
    let r = f();
    MODAL.set(before);
    r
}

fn pick_currency(hwnd: HWND, from: bool) {
    let current = store::get(|s| if from { s.from.clone() } else { s.to.clone() });
    let lines: Vec<Line> = crate::currency::CURRENCIES
        .iter()
        .enumerate()
        .map(|(i, (code, name))| Line {
            id: i + 1,
            text: format!("{code}  {name}"),
            checked: *code == current,
            column: i == 24,
        })
        .collect();
    let mut at = POINT::default();
    unsafe {
        let _ = GetCursorPos(&mut at);
    }
    let chosen = modal(|| tray::menu(hwnd, at, &lines));
    if let Some((code, _)) = chosen.checked_sub(1).and_then(|i| crate::currency::CURRENCIES.get(i)) {
        with(|p| p.picked(from, code));
    }
}

fn tray_menu(hwnd: HWND, at: POINT) {
    let start = shell::starts_with_windows();
    let lines = [
        Line::new(1, "Open Togl"),
        Line::new(0, ""),
        Line { checked: start, ..Line::new(2, "Start with Windows") },
        Line::new(3, "Reset layout"),
        Line::new(4, "About Togl"),
        Line::new(0, ""),
        Line::new(5, "Exit"),
    ];
    match modal(|| tray::menu(hwnd, at, &lines)) {
        1 => show(hwnd),
        2 => {
            if !shell::set_start_with_windows(!start) {
                modal(|| tray::tell(hwnd, "Windows did not allow the change."));
            }
        }
        3 => {
            with(|p| p.effects.push(Effect::ConfirmReset));
        }
        4 => modal(|| {
            tray::tell(
                hwnd,
                concat!(
                    "Togl ",
                    env!("CARGO_PKG_VERSION"),
                    "\n\nOne-click switches for Windows.\n",
                    env!("CARGO_PKG_REPOSITORY"),
                    "\n\nFree and open source under the MIT license."
                ),
            )
        }),
        5 => exit(hwnd),
        _ => {}
    }
}

fn exit(hwnd: HWND) {
    hide(hwnd);
    with(|p| p.stop_timer());
    worker::give_wifi_back();
    tray::remove(hwnd);
    unsafe {
        let _ = DestroyWindow(hwnd);
    }
}

fn hide(hwnd: HWND) {
    with(|p| p.hidden());
    unsafe {
        let _ = KillTimer(Some(hwnd), T_POLL);
        HIDDEN_AT.set(GetTickCount64());
        let _ = ShowWindow(hwnd, SW_HIDE);
    }
}

fn show(hwnd: HWND) {
    if with(|p| p.visible) != Some(true) {
        with(|p| p.shown());
        place(hwnd);
        unsafe {
            SetTimer(Some(hwnd), T_POLL, 1500, None);
        }
    }
    unsafe {
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetForegroundWindow(hwnd);
    }
}

/// Puts the panel next to its tray icon, or where the user pinned it, and fits
/// it to the screen.
fn place(hwnd: HWND) {
    let Some((pinned, height, dark)) = with(|p| (p.pinned, p.height(), p.dark())) else { return };
    let saved = store::get(|s| s.pinned_at);
    unsafe {
        let mut now = RECT::default();
        let _ = GetWindowRect(hwnd, &mut now);
        let shown = IsWindowVisible(hwnd).as_bool();
        let icon = tray::rect(hwnd);
        let anchor = match (pinned, saved, icon) {
            (true, Some((x, y)), _) => POINT { x, y },
            (true, None, _) if shown => POINT { x: now.left, y: now.top },
            (_, _, Some(r)) => POINT { x: (r.left + r.right) / 2, y: (r.top + r.bottom) / 2 },
            _ => POINT { x: GetSystemMetrics(SM_CXSCREEN) - 1, y: GetSystemMetrics(SM_CYSCREEN) - 1 },
        };
        let monitor = MonitorFromPoint(anchor, MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = GetMonitorInfoW(monitor, &mut info);
        let (mut dx, mut dy) = (96, 96);
        let _ = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
        let dpi = dx as f32 / 96.0;
        let (work, full) = (info.rcWork, info.rcMonitor);
        let margin = (12.0 * dpi) as i32;
        let room = (work.bottom - work.top - 2 * margin) as f32 / dpi;
        // On a small screen the whole panel shrinks a little.
        let height = with(|p| {
            p.room = room;
            p.fit()
        })
        .unwrap_or(height);
        let scale = dpi * (room / height).min(1.0);
        with(|p| p.scale = scale);
        let (w, h) = ((WIDTH * scale).round() as i32, (height * scale).round() as i32);

        let (x, y) = if pinned && (saved.is_some() || shown) {
            (anchor.x, anchor.y)
        } else {
            let x = if work.left > full.left { work.left + margin } else { work.right - margin - w };
            let y = if work.top > full.top { work.top + margin } else { work.bottom - margin - h };
            (x, y)
        };
        let x = x.clamp(work.left, (work.right - w).max(work.left));
        let y = y.clamp(work.top, (work.bottom - h).max(work.top));
        if pinned && saved.is_none() {
            store::change(|s| s.pinned_at = Some((x, y)));
        }
        let _ = SetWindowPos(hwnd, Some(HWND_TOPMOST), x, y, w, h, SWP_NOACTIVATE);
        let dark = BOOL::from(dark);
        let _ = DwmSetWindowAttribute(hwnd, DWMWA_USE_IMMERSIVE_DARK_MODE, &dark as *const _ as _, 4);
        let _ = InvalidateRect(Some(hwnd), None, false);
    }
}
