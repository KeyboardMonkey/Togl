//! The icon next to the clock and its menu.

use super::store;
use super::util::{reg_dword, reg_keys, reg_set_dword, reg_string, wide};
use windows::core::{w, GUID, PCWSTR};
use windows::Win32::Foundation::{HWND, POINT, RECT};
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Registry::HKEY_CURRENT_USER;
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
    for (to, from) in d.szTip.iter_mut().zip(wide(concat!("Togl ", env!("CARGO_PKG_VERSION")))) {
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

/// Windows 11 keeps one key here for every icon, with the switch that the user
/// finds in Settings under "Other system tray icons".
const ICONS: &str = r"Control Panel\NotifyIconSettings";

/// The key of this copy's icon. Windows writes it a moment after the icon
/// appears. Windows 10 has none.
fn own_key() -> Option<String> {
    let exe = std::env::current_exe().ok()?.to_string_lossy().to_lowercase();
    reg_keys(HKEY_CURRENT_USER, ICONS).into_iter().map(|k| format!("{ICONS}\\{k}")).find(|key| {
        let path = reg_string(HKEY_CURRENT_USER, key, "ExecutablePath").unwrap_or_default();
        full_path(&path).is_some_and(|p| p.to_lowercase() == exe)
    })
}

/// Windows writes a known folder at the start of a path as its id in braces.
pub fn full_path(path: &str) -> Option<String> {
    let Some((id, rest)) = path.strip_prefix('{').and_then(|p| p.split_once('}')) else {
        return Some(path.into());
    };
    let id = GUID::try_from(id).ok()?;
    unsafe {
        let folder = SHGetKnownFolderPath(&id, KF_FLAG_DEFAULT, None).ok()?;
        let text = folder.to_string();
        CoTaskMemFree(Some(folder.0 as _));
        Some(text.ok()? + rest)
    }
}

/// Keeps the icon visible next to the clock, unless the user has already
/// decided about it. Returns false while Windows does not know the icon yet.
pub fn keep_visible(hwnd: HWND) -> bool {
    if store::get(|s| s.icon_kept) == Some(false) {
        return true;
    }
    let Some(key) = own_key() else { return false };
    if reg_dword(HKEY_CURRENT_USER, &key, "IsPromoted").is_none() && set_visible(&key, true) {
        store::change(|s| s.icon_kept = Some(true));
        // The taskbar reads the switch when an icon arrives.
        remove(hwnd);
        add(hwnd);
    }
    true
}

fn set_visible(key: &str, on: bool) -> bool {
    reg_set_dword(HKEY_CURRENT_USER, key, "IsPromoted", on as u32)
}

/// Leaves it to Windows again to hide the icon behind the small arrow. A choice
/// that Togl did not make stays as it is.
pub fn let_go(hwnd: HWND) {
    let kept = store::get(|s| s.icon_kept) == Some(true);
    store::change(|s| s.icon_kept = Some(false));
    if kept && own_key().is_some_and(|key| set_visible(&key, false)) {
        remove(hwnd);
        add(hwnd);
    }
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
