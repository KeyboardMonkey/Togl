//! The icon next to the clock and its menu.

use super::util::wide;
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HWND, POINT, RECT};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::{LoadIconMetric, LIM_SMALL};
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

pub const WM_TRAY: u32 = WM_APP + 2;
const ID: u32 = 1;

fn data(hwnd: HWND) -> NOTIFYICONDATAW {
    NOTIFYICONDATAW { cbSize: size_of::<NOTIFYICONDATAW>() as u32, hWnd: hwnd, uID: ID, ..Default::default() }
}

pub fn add(hwnd: HWND) {
    let mut d = data(hwnd);
    d.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP | NIF_SHOWTIP;
    d.uCallbackMessage = WM_TRAY;
    for (to, from) in d.szTip.iter_mut().zip(wide("Togl")) {
        *to = from;
    }
    unsafe {
        let module = GetModuleHandleW(None).unwrap_or_default();
        // Resource number 1 is the app icon.
        let icon = PCWSTR(1 as _);
        d.hIcon = LoadIconMetric(Some(module.into()), icon, LIM_SMALL)
            .or_else(|_| LoadIconW(Some(module.into()), icon))
            .unwrap_or_default();
        let _ = Shell_NotifyIconW(NIM_ADD, &d);
        d.Anonymous.uVersion = NOTIFYICON_VERSION_4;
        let _ = Shell_NotifyIconW(NIM_SETVERSION, &d);
    }
}

pub fn remove(hwnd: HWND) {
    unsafe {
        let _ = Shell_NotifyIconW(NIM_DELETE, &data(hwnd));
    }
}

pub fn rect(hwnd: HWND) -> Option<RECT> {
    let id = NOTIFYICONIDENTIFIER {
        cbSize: size_of::<NOTIFYICONIDENTIFIER>() as u32,
        hWnd: hwnd,
        uID: ID,
        ..Default::default()
    };
    unsafe { Shell_NotifyIconGetRect(&id).ok().filter(|r| r.right > r.left) }
}

/// One line of a popup menu.
pub struct Line {
    pub id: usize,
    pub text: String,
    pub checked: bool,
    /// Starts a new column.
    pub column: bool,
}

impl Line {
    pub fn new(id: usize, text: impl Into<String>) -> Line {
        Line { id, text: text.into(), checked: false, column: false }
    }
}

/// Shows a menu and returns the chosen id. An empty text draws a line.
pub fn menu(hwnd: HWND, at: POINT, lines: &[Line]) -> usize {
    unsafe {
        let Ok(menu) = CreatePopupMenu() else { return 0 };
        for l in lines {
            let mut flags = if l.text.is_empty() { MF_SEPARATOR } else { MF_STRING };
            if l.checked {
                flags |= MF_CHECKED;
            }
            if l.column {
                flags |= MF_MENUBARBREAK;
            }
            let t = wide(&l.text);
            let _ = AppendMenuW(menu, flags, l.id, PCWSTR(t.as_ptr()));
        }
        // Without this the menu stays open when the user clicks elsewhere.
        let _ = SetForegroundWindow(hwnd);
        let flags = TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON;
        let chosen = TrackPopupMenu(menu, flags, at.x, at.y, None, hwnd, None);
        let _ = PostMessageW(Some(hwnd), WM_NULL, Default::default(), Default::default());
        let _ = DestroyMenu(menu);
        chosen.0 as usize
    }
}

pub fn ask(hwnd: HWND, message: &str) -> bool {
    let m = wide(message);
    unsafe {
        MessageBoxW(Some(hwnd), PCWSTR(m.as_ptr()), w!("Togl"), MB_YESNO | MB_ICONWARNING | MB_DEFBUTTON2) == IDYES
    }
}

pub fn tell(hwnd: HWND, message: &str) {
    let m = wide(message);
    unsafe {
        MessageBoxW(Some(hwnd), PCWSTR(m.as_ptr()), w!("Togl"), MB_OK | MB_ICONINFORMATION);
    }
}
