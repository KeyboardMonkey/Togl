//! Everything that talks to Windows: start-up, the window and its messages.

pub mod audio;
pub mod brightness;
pub mod clock;
pub mod devices;
pub mod display;
pub mod gfx;
pub mod helper;
pub mod language;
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

use crate::layout::SMALLEST;
use crate::tiles::Tile;
use panel::{Effect, Panel};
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
use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, SetDefaultDllDirectories, LOAD_LIBRARY_SEARCH_SYSTEM32};
use windows::Win32::System::SystemInformation::GetTickCount64;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, GetDpiForWindow, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::NIN_SELECT;
use windows::Win32::UI::WindowsAndMessaging::*;
use worker::{Cmd, WM_EVENTS};

/// The tray icon was chosen with the keyboard.
const NIN_KEYSELECT: u32 = NIN_SELECT | 1;
const CLASS: PCWSTR = w!("ToglPanel");
const WM_SHOW: u32 = WM_APP + 3;
const WM_NETWORK: u32 = WM_APP + 4;
/// Another copy of Togl takes over.
const WM_MAKE_WAY: u32 = WM_APP + 5;
/// Another copy of Togl asks for the version of this one.
const WM_VERSION: u32 = WM_APP + 6;

const T_POLL: usize = 1;
const T_SECOND: usize = 2;
const T_EDGE: usize = 3;
const T_NETWORK: usize = 4;
const T_ICON: usize = 5;
const T_CLOCK: usize = 6;

thread_local! {
    static PANEL: RefCell<Option<Panel>> = const { RefCell::new(None) };
    static TICKS: Cell<u32> = const { Cell::new(0) };
    /// A menu or a question is open.
    static MODAL: Cell<bool> = const { Cell::new(false) };
    /// When another window took over.
    static LEFT_AT: Cell<u64> = const { Cell::new(0) };
    static ICON_TRIES: Cell<u32> = const { Cell::new(0) };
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
            let Ok(other) = FindWindowW(CLASS, None) else { return };
            let mut pid = 0;
            let thread = GetWindowThreadProcessId(other, Some(&mut pid));
            let background = args.iter().any(|a| a == "--background");
            let newer = || {
                version_of(other) > version()
                    && !tray::ask(HWND::default(), "A newer Togl is running. Replace it with this older one?")
            };
            if background || !is_other_copy(pid) || newer() {
                let _ = AllowSetForegroundWindow(pid);
                if !background {
                    let _ = PostMessageW(Some(other), WM_SHOW, WPARAM(0), LPARAM(0));
                }
                return;
            }
            if !replace(other, thread, pid) {
                tray::tell(
                    HWND::default(),
                    "Another copy of Togl is still running.\n\n\
                     Right-click its icon next to the clock, choose Exit, and start this one again.",
                );
                return;
            }
        }
        if let Err(e) = start(args.iter().any(|a| a == "--background")) {
            tray::tell(HWND::default(), &format!("Togl could not start.\n\n{}", e.message()));
        }
    }
}

fn version() -> usize {
    crate::logic::version_number(env!("CARGO_PKG_VERSION"))
}

/// The version of the running copy. 0 for the first test versions, which do
/// not know the question.
fn version_of(window: HWND) -> usize {
    let mut answer = 0;
    unsafe {
        SendMessageTimeoutW(window, WM_VERSION, WPARAM(0), LPARAM(0), SMTO_ABORTIFHUNG, 2000, Some(&mut answer));
    }
    answer
}

/// Whether the running Togl is a different file, such as an older version.
fn is_other_copy(pid: u32) -> bool {
    unsafe {
        let Ok(process) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return false };
        let process = util::Owned(process);
        match (helper::image(process.0), helper::image(GetCurrentProcess())) {
            // One file can have several names, for example through a link.
            (Some(running), Some(own)) => running != own && !util::same_file(&running, &own),
            _ => false,
        }
    }
}

/// Ends the running copy, so that the one the user has just started takes its
/// place.
fn replace(window: HWND, thread: u32, pid: u32) -> bool {
    unsafe {
        let rights = PROCESS_SYNCHRONIZE | PROCESS_TERMINATE;
        let Ok(process) = OpenProcess(rights, false, pid) else { return false };
        let process = util::Owned(process);
        let ended = |ms| WaitForSingleObject(process.0, ms) == WAIT_OBJECT_0;
        let mut answer = 0;
        SendMessageTimeoutW(window, WM_MAKE_WAY, WPARAM(0), LPARAM(0), SMTO_ABORTIFHUNG, 2000, Some(&mut answer));
        // Giving Wi-Fi back can take it a few seconds.
        if answer == 1 && ended(8000) {
            return true;
        }
        // The first test versions do not know that message.
        tray::remove(window);
        let _ = PostThreadMessageW(thread, WM_QUIT, WPARAM(0), LPARAM(0));
        ended(2000) || TerminateProcess(process.0, 0).is_ok() && ended(2000)
    }
}

unsafe fn start(background: bool) -> windows::core::Result<()> {
    unsafe {
        // The keyboard language is read and switched from this thread.
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let module = GetModuleHandleW(None)?;
        let class = WNDCLASSW {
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
            WS_EX_APPWINDOW,
            CLASS,
            w!("Togl"),
            // The frame gives the window its shadow and its place in Alt+Tab.
            // Togl draws over all of it.
            WS_POPUP | WS_THICKFRAME | WS_SYSMENU | WS_MINIMIZEBOX,
            0,
            0,
            400,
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
        PANEL.with(|p| *p.borrow_mut() = Some(panel));
        tray::add(hwnd);
        SetTimer(Some(hwnd), T_ICON, 1000, None);
        if !store::get(|s| s.set_up) {
            // A copy in a passing place asks again once it has a lasting one.
            if shell::first_start() != shell::FirstStart::NotHere {
                store::change(|s| (s.set_up, s.welcomed) = (true, false));
            }
        } else if !background {
            shell::follow_this_copy();
        }
        network_changed();
        if !background {
            show(hwnd);
        }

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        // Everything is saved and given back. Without this, a thread that waits
        // for a slow screen or device could keep Togl alive.
        store::finish();
        let _ = TerminateProcess(GetCurrentProcess(), 0);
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

/// The part of the window under the pointer: an edge that resizes it, an empty
/// place that moves it, or a control.
fn part(hwnd: HWND, screen: POINT) -> u32 {
    let mut r = RECT::default();
    unsafe {
        let _ = GetWindowRect(hwnd, &mut r);
    }
    let dpi = unsafe { GetDpiForWindow(hwnd) };
    let edge = (6 * dpi / 96) as i32;
    if with(|p| p.arranging()) == Some(true) {
        // The corner that the drawing shows then.
        let grip = (22 * dpi / 96) as i32;
        if screen.x >= r.right - grip && screen.y >= r.bottom - grip {
            return HTBOTTOMRIGHT;
        }
    }
    let (left, right) = (screen.x < r.left + edge, screen.x >= r.right - edge);
    let (top, bottom) = (screen.y < r.top + edge, screen.y >= r.bottom - edge);
    match (left, right, top, bottom) {
        (true, _, true, _) => HTTOPLEFT,
        (_, true, true, _) => HTTOPRIGHT,
        (true, _, _, true) => HTBOTTOMLEFT,
        (_, true, _, true) => HTBOTTOMRIGHT,
        (true, ..) => HTLEFT,
        (_, true, ..) => HTRIGHT,
        (_, _, true, _) => HTTOP,
        (.., true) => HTBOTTOM,
        _ => {
            let (x, y) = logical(POINT { x: screen.x - r.left, y: screen.y - r.top });
            if with(|p| p.is_empty_at(x, y)) == Some(true) {
                HTCAPTION
            } else {
                HTCLIENT
            }
        }
    }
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
            WM_ACTIVATE => {
                if wp.0 & 0xFFFF == WA_INACTIVE as usize {
                    LEFT_AT.set(GetTickCount64());
                }
                None
            }
            // The whole window belongs to the panel.
            WM_NCCALCSIZE => done,
            // Keeps Windows from drawing its own frame when the focus changes.
            WM_NCACTIVATE => Some(DefWindowProcW(hwnd, msg, wp, LPARAM(-1))),
            WM_NCHITTEST => Some(LRESULT(part(hwnd, point(lp)) as isize)),
            WM_NCMOUSEMOVE => {
                with(|p| p.mouse_left());
                None
            }
            // Would open the menu that Windows gives to title bars.
            WM_NCRBUTTONUP => done,
            WM_SETCURSOR if lp.0 as u32 & 0xFFFF == HTCLIENT && with(|p| p.over_link()) == Some(true) => {
                SetCursor(LoadCursorW(None, IDC_HAND).ok());
                Some(LRESULT(1))
            }
            WM_GETMINMAXINFO => {
                let dpi = GetDpiForWindow(hwnd) as f32 / 96.0;
                let info = &mut *(lp.0 as *mut MINMAXINFO);
                let least = |v: f32| (v * dpi).ceil() as i32;
                info.ptMinTrackSize = POINT { x: least(SMALLEST.0), y: least(SMALLEST.1) };
                done
            }
            WM_SIZE => {
                if wp.0 as u32 == SIZE_MINIMIZED {
                    let _ = KillTimer(Some(hwnd), T_POLL);
                    let _ = KillTimer(Some(hwnd), T_CLOCK);
                } else {
                    let size = point(lp);
                    let dpi = GetDpiForWindow(hwnd) as f32 / 96.0;
                    with(|p| p.resized(size.x, size.y, dpi));
                    if with(|p| p.visible) == Some(true) {
                        SetTimer(Some(hwnd), T_POLL, 1500, None);
                        clock_tick(hwnd);
                    }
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
                    T_CLOCK => {
                        clock_tick(hwnd);
                        with(|p| {
                            if p.shows_time() {
                                p.repaint();
                            }
                        });
                    }
                    T_SECOND => {
                        with(|p| p.second());
                        seconds(hwnd);
                    }
                    T_EDGE => {
                        with(|p| p.edge());
                    }
                    T_ICON => {
                        ICON_TRIES.set(ICON_TRIES.get() + 1);
                        if tray::keep_visible(hwnd) || ICON_TRIES.get() > 20 {
                            let _ = KillTimer(Some(hwnd), T_ICON);
                        }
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
                // The taskbar came, went or moved. It must not cover the last line.
                let taskbar = msg == WM_SETTINGCHANGE && wp.0 as u32 == SPI_SETWORKAREA.0;
                if taskbar && with(|p| p.visible) == Some(true) && !IsIconic(hwnd).as_bool() {
                    place(hwnd);
                }
                None
            }
            WM_DPICHANGED => {
                // Windows proposes the same size on the new screen.
                let r = *(lp.0 as *const RECT);
                let flags = SWP_NOZORDER | SWP_NOACTIVATE;
                let _ = SetWindowPos(hwnd, None, r.left, r.top, r.right - r.left, r.bottom - r.top, flags);
                done
            }
            WM_DISPLAYCHANGE => {
                if with(|p| p.visible) == Some(true) {
                    place(hwnd);
                    with(|p| p.workers.poll(true));
                }
                done
            }
            WM_EXITSIZEMOVE => {
                let mut r = RECT::default();
                let _ = GetWindowRect(hwnd, &mut r);
                if let Some(size) = with(|p| p.size()) {
                    store::change(|s| {
                        s.at = Some((r.left, r.top));
                        s.size = size;
                    });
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
                        // The click itself has just taken the focus away from
                        // a window that was in front.
                        let in_front = GetForegroundWindow() == hwnd || GetTickCount64() - LEFT_AT.get() < 400;
                        if with(|p| p.visible) == Some(true) && in_front && !IsIconic(hwnd).as_bool() {
                            hide(hwnd);
                        } else {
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
            WM_VERSION => Some(LRESULT(version() as isize)),
            WM_MAKE_WAY if wp.0 == 0 => {
                // The other copy gets its answer first.
                let _ = PostMessageW(Some(hwnd), WM_MAKE_WAY, WPARAM(1), LPARAM(0));
                Some(LRESULT(1))
            }
            WM_MAKE_WAY => {
                exit(hwnd);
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
                Effect::Hide => hide(hwnd),
                Effect::OnTop => unsafe {
                    let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
                    let _ = SetWindowPos(hwnd, Some(level()), 0, 0, 0, 0, flags);
                },
                Effect::Open(url) => shell::open_link(url),
                Effect::UndoFirstStart => {
                    if shell::starts_with_windows() {
                        shell::set_start_with_windows(false);
                    }
                    tray::let_go(hwnd);
                }
                Effect::PickCurrency { from } => pick_currency(hwnd, from),
                Effect::Confirm(tile, text) => {
                    let since = std::time::Instant::now();
                    let yes = modal(|| tray::ask(hwnd, &text));
                    // Nobody reads that fast: the second half of a double-click.
                    let yes = yes && since.elapsed().as_millis() > unsafe { GetDoubleClickTime() } as u128 + 200;
                    with(|p| p.confirmed(tile, yes));
                }
                Effect::PickCity(tile) => pick_city(hwnd, tile),
                Effect::NextLanguage => {
                    let result = language::next();
                    with(|p| p.finished(Tile::Language, result));
                }
                Effect::Snip => {
                    // Togl itself does not belong in the picture.
                    hide(hwnd);
                    let result = shell::snip();
                    with(|p| p.finished(Tile::Snip, result));
                }
                Effect::Note => {
                    let result = shell::sticky_notes();
                    with(|p| p.finished(Tile::Note, result));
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

fn pick_city(hwnd: HWND, tile: Tile) {
    const NO_CLOCK: usize = crate::cities::CITIES.len() + 1;
    let current = store::get(|s| if tile == Tile::Clock2 { s.city2 } else { s.city3 });
    let mut lines: Vec<Line> = crate::cities::CITIES
        .iter()
        .enumerate()
        .map(|(i, c)| Line { id: i + 1, text: c.name.into(), checked: current == Some(c), column: i == 18 || i == 36 })
        .collect();
    if current.is_some() {
        lines.push(Line::new(0, ""));
        lines.push(Line::new(NO_CLOCK, "No clock"));
    }
    let mut at = POINT::default();
    unsafe {
        let _ = GetCursorPos(&mut at);
    }
    match modal(|| tray::menu(hwnd, at, &lines)) {
        0 => {}
        n => {
            // "No clock" has a number that no city has.
            let city = crate::cities::CITIES.get(n - 1);
            with(|p| p.picked_city(tile, city));
        }
    }
}

fn tray_menu(hwnd: HWND, at: POINT) {
    let start = shell::starts_with_windows();
    let lines = [Line { checked: start, ..Line::new(1, "Start with Windows") }, Line::new(0, ""), Line::new(2, "Exit")];
    match modal(|| tray::menu(hwnd, at, &lines)) {
        1 => {
            if !shell::set_start_with_windows(!start) {
                modal(|| tray::tell(hwnd, "Windows did not allow the change."));
            }
        }
        2 => exit(hwnd),
        _ => {}
    }
}

fn exit(hwnd: HWND) {
    hide(hwnd);
    with(|p| {
        p.stop_timer();
        p.stop_tint();
    });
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
        let _ = KillTimer(Some(hwnd), T_CLOCK);
        let _ = ShowWindow(hwnd, SW_HIDE);
    }
}

fn show(hwnd: HWND) {
    if with(|p| p.visible) != Some(true) {
        with(|p| p.shown());
        place(hwnd);
        unsafe {
            SetTimer(Some(hwnd), T_POLL, 1500, None);
            clock_tick(hwnd);
        }
    }
    unsafe {
        let _ = ShowWindow(hwnd, if IsIconic(hwnd).as_bool() { SW_RESTORE } else { SW_SHOW });
        let _ = SetForegroundWindow(hwnd);
    }
}

/// Wakes the clocks just after the next full second. Only runs while the window
/// is open.
fn clock_tick(hwnd: HWND) {
    unsafe {
        let past = windows::Win32::System::SystemInformation::GetLocalTime().wMilliseconds as u32;
        SetTimer(Some(hwnd), T_CLOCK, 1000 - past.min(999) + 5, None);
    }
}

fn level() -> HWND {
    if store::get(|s| s.on_top) {
        HWND_TOPMOST
    } else {
        HWND_NOTOPMOST
    }
}

/// Puts the window where the user left it, the first time in the corner next to
/// the clock. A window that no longer fits its screen is moved back onto it.
fn place(hwnd: HWND) {
    let dark = with(|p| p.dark()).unwrap_or(false);
    let (saved, size) = store::get(|s| (s.at, s.size));
    unsafe {
        let anchor = match (saved, tray::rect(hwnd)) {
            (Some((x, y)), _) => POINT { x, y },
            (_, Some(r)) => POINT { x: (r.left + r.right) / 2, y: (r.top + r.bottom) / 2 },
            _ => POINT { x: GetSystemMetrics(SM_CXSCREEN) - 1, y: GetSystemMetrics(SM_CYSCREEN) - 1 },
        };
        let monitor = MonitorFromPoint(anchor, MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = GetMonitorInfoW(monitor, &mut info);
        let (mut dx, mut dy) = (96, 96);
        let _ = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
        let dpi = dx as f32 / 96.0;
        let (work, full) = (info.rcWork, info.rcMonitor);
        let w = ((size.0 * dpi).round() as i32).min(work.right - work.left);
        let h = ((size.1 * dpi).round() as i32).min(work.bottom - work.top);
        let margin = (12.0 * dpi) as i32;
        let (x, y) = saved.unwrap_or((
            if work.left > full.left { work.left + margin } else { work.right - margin - w },
            if work.top > full.top { work.top + margin } else { work.bottom - margin - h },
        ));
        let x = x.clamp(work.left, work.right - w);
        let y = y.clamp(work.top, work.bottom - h);
        let _ = SetWindowPos(hwnd, Some(level()), x, y, w, h, SWP_NOACTIVATE | SWP_FRAMECHANGED);
        let dark = BOOL::from(dark);
        let _ = DwmSetWindowAttribute(hwnd, DWMWA_USE_IMMERSIVE_DARK_MODE, &dark as *const _ as _, 4);
        let _ = InvalidateRect(Some(hwnd), None, false);
    }
}
