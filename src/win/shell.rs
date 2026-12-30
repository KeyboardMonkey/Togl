//! Taskbar, Explorer and desktop.

use super::util::{reg_delete, reg_first_byte, reg_set_string, reg_string, wide};
use crate::logic::Bin;
use crate::tiles::State;
use std::path::{Component, Path, Prefix};
use windows::core::{w, Interface, BSTR, PCWSTR};
use windows::Win32::Foundation::LPARAM;
use windows::Win32::Storage::FileSystem::GetDriveTypeW;
use windows::Win32::System::Com::{CoCreateInstance, IServiceProvider, CLSCTX_ALL, CLSCTX_LOCAL_SERVER};
use windows::Win32::System::Registry::HKEY_CURRENT_USER;
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::System::WindowsProgramming::DRIVE_FIXED;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::{FindWindowW, SW_SHOWNORMAL};

const REFUSED: &str = "Windows refused";

fn bar() -> APPBARDATA {
    APPBARDATA {
        cbSize: size_of::<APPBARDATA>() as u32,
        hWnd: unsafe { FindWindowW(w!("Shell_TrayWnd"), None).unwrap_or_default() },
        ..Default::default()
    }
}

pub fn taskbar() -> State {
    let mut b = bar();
    if b.hWnd.is_invalid() {
        return State::unavailable("No taskbar");
    }
    State::on_off(unsafe { SHAppBarMessage(ABM_GETSTATE, &mut b) } as u32 & ABS_AUTOHIDE != 0)
}

pub fn set_taskbar(on: bool) -> Result<(), String> {
    let mut b = bar();
    if b.hWnd.is_invalid() {
        return Err("No taskbar".into());
    }
    b.lParam = LPARAM(if on { ABS_AUTOHIDE } else { ABS_ALWAYSONTOP } as isize);
    unsafe { SHAppBarMessage(ABM_SETSTATE, &mut b) };
    if taskbar().is_on() == on {
        Ok(())
    } else {
        Err(REFUSED.into())
    }
}

// Bits of the first field of SHELLSTATE.
const SHOW_ALL: i32 = 1;
const SHOW_EXTENSIONS: i32 = 2;

fn shell_state(mask: SSF_MASK) -> SHELLSTATEA {
    let mut s = SHELLSTATEA::default();
    unsafe { SHGetSetSettings(Some(&mut s), mask, false) };
    s
}

fn set_shell_state(mask: SSF_MASK, bit: i32, on: bool) -> Result<(), String> {
    let mut s = shell_state(mask);
    s._bitfield1 = if on { s._bitfield1 | bit } else { s._bitfield1 & !bit };
    unsafe { SHGetSetSettings(Some(&mut s), mask, true) };
    refresh_explorer();
    if (shell_state(mask)._bitfield1 & bit != 0) == on {
        Ok(())
    } else {
        Err(REFUSED.into())
    }
}

pub fn hidden() -> State {
    State::named(shell_state(SSF_SHOWALLOBJECTS)._bitfield1 & SHOW_ALL != 0, "Shown", "Hidden")
}

pub fn set_hidden(on: bool) -> Result<(), String> {
    set_shell_state(SSF_SHOWALLOBJECTS, SHOW_ALL, on)
}

pub fn extensions() -> State {
    State::named(shell_state(SSF_SHOWEXTENSIONS)._bitfield1 & SHOW_EXTENSIONS != 0, "Shown", "Hidden")
}

pub fn set_extensions(on: bool) -> Result<(), String> {
    set_shell_state(SSF_SHOWEXTENSIONS, SHOW_EXTENSIONS, on)
}

/// Reloads the open Explorer windows and the desktop, so the change shows.
fn refresh_explorer() {
    unsafe {
        if let Ok(windows) = CoCreateInstance::<_, IShellWindows>(&ShellWindows, None, CLSCTX_ALL) {
            for i in 0..windows.Count().unwrap_or(0) {
                if let Ok(view) = windows.Item(&VARIANT::from(i)).and_then(|w| shell_view(&w)) {
                    let _ = view.Refresh();
                }
            }
        }
        if let Ok(view) = desktop_view() {
            let _ = view.Refresh();
        }
    }
}

fn shell_view(window: &windows::Win32::System::Com::IDispatch) -> windows::core::Result<IShellView> {
    unsafe {
        let browser: IShellBrowser = window.cast::<IServiceProvider>()?.QueryService(&SID_STopLevelBrowser)?;
        browser.QueryActiveShellView()
    }
}

fn desktop_view() -> windows::core::Result<IShellView> {
    unsafe {
        let windows: IShellWindows = CoCreateInstance(&ShellWindows, None, CLSCTX_LOCAL_SERVER)?;
        let mut hwnd = 0;
        let desktop = windows.FindWindowSW(
            &VARIANT::from(CSIDL_DESKTOP as i32),
            &VARIANT::default(),
            SWC_DESKTOP,
            &mut hwnd,
            SWFO_NEEDDISPATCH,
        )?;
        shell_view(&desktop)
    }
}

pub fn icons() -> State {
    let flags =
        desktop_view().and_then(|v| v.cast::<IFolderView2>()).and_then(|v| unsafe { v.GetCurrentFolderFlags() });
    match flags {
        Ok(f) => State::named(f & FWF_NOICONS.0 as u32 == 0, "Shown", "Hidden"),
        Err(_) => State::unavailable("No desktop found"),
    }
}

pub fn set_icons(on: bool) -> Result<(), String> {
    let no_icons = FWF_NOICONS.0 as u32;
    desktop_view()
        .and_then(|v| v.cast::<IFolderView2>())
        .and_then(|v| unsafe { v.SetCurrentFolderFlags(no_icons, if on { 0 } else { no_icons }) })
        .map_err(|_| REFUSED)?;
    if icons().is_on() == on {
        Ok(())
    } else {
        Err(REFUSED.into())
    }
}

/// Starts a program through Explorer, which runs without admin rights even
/// when Togl was started with them.
pub fn start_unelevated(exe: &str, args: &str) -> windows::core::Result<()> {
    unsafe {
        let background = desktop_view()?.GetItemObject::<windows::Win32::System::Com::IDispatch>(SVGIO_BACKGROUND)?;
        let app: IShellDispatch2 = background.cast::<IShellFolderViewDual>()?.Application()?.cast()?;
        app.ShellExecute(
            &BSTR::from(exe),
            &VARIANT::from(BSTR::from(args)),
            &VARIANT::default(),
            &VARIANT::default(),
            &VARIANT::from(SW_SHOWNORMAL.0),
        )
    }
}

const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";

fn run_command() -> Option<String> {
    Some(format!("\"{}\" --background", std::env::current_exe().ok()?.display()))
}

/// Where Windows keeps what the user switched off in Task Manager or Settings.
const APPROVED: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";

pub fn starts_with_windows() -> bool {
    let switched_off = reg_first_byte(HKEY_CURRENT_USER, APPROVED, "Togl").is_some_and(|b| b & 1 == 1);
    !switched_off && reg_string(HKEY_CURRENT_USER, RUN, "Togl").is_some_and(|v| Some(v) == run_command())
}

pub fn set_start_with_windows(on: bool) -> bool {
    match run_command() {
        Some(cmd) if on => {
            reg_delete(HKEY_CURRENT_USER, APPROVED, "Togl");
            reg_set_string(HKEY_CURRENT_USER, RUN, "Togl", &cmd)
        }
        _ => reg_delete(HKEY_CURRENT_USER, RUN, "Togl"),
    }
}

/// Whether the file will still be there, and nobody else's, at the next sign-in.
/// A USB stick, a network folder or the folder for temporary files is no place
/// to start a program from every day.
pub fn is_lasting(exe: &Path) -> bool {
    let Ok(exe) = exe.canonicalize() else { return false };
    let Some(Component::Prefix(p)) = exe.components().next() else { return false };
    let (Prefix::Disk(letter) | Prefix::VerbatimDisk(letter)) = p.kind() else { return false };
    let root = wide(&format!("{}:\\", letter as char));
    let fixed = unsafe { GetDriveTypeW(PCWSTR(root.as_ptr())) } == DRIVE_FIXED;
    fixed && !std::env::temp_dir().canonicalize().is_ok_and(|temp| exe.starts_with(temp))
}

fn this_copy_lasts() -> bool {
    std::env::current_exe().is_ok_and(|exe| is_lasting(&exe))
}

/// What the first start does about "Start with Windows".
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum FirstStart {
    /// Togl starts with Windows now.
    On,
    /// The user decided about it before, and that stays.
    AsBefore,
    /// This copy lies in a place that may be gone tomorrow.
    NotHere,
}

pub fn first_start() -> FirstStart {
    let decided = reg_string(HKEY_CURRENT_USER, RUN, "Togl").is_some()
        || reg_first_byte(HKEY_CURRENT_USER, APPROVED, "Togl").is_some();
    if !this_copy_lasts() {
        FirstStart::NotHere
    } else if decided {
        follow_this_copy();
        FirstStart::AsBefore
    } else {
        set_start_with_windows(true);
        FirstStart::On
    }
}

/// After an update or a move, Windows should start the copy the user started
/// last. Whether it starts one at all stays as it is.
pub fn follow_this_copy() {
    if !this_copy_lasts() {
        return;
    }
    if let (Some(old), Some(new)) = (reg_string(HKEY_CURRENT_USER, RUN, "Togl"), run_command()) {
        if old != new {
            reg_set_string(HKEY_CURRENT_USER, RUN, "Togl", &new);
        }
    }
}

/// Opens one of Togl's own addresses in the user's browser.
pub fn open_link(url: &'static str) {
    let url = wide(url);
    unsafe {
        ShellExecuteW(None, w!("open"), PCWSTR(url.as_ptr()), None, None, SW_SHOWNORMAL);
    }
}

/// Opens Windows' own screenshot tool, with the shortcut that Windows gives it.
pub fn snip() -> Result<(), String> {
    let key = |k: VIRTUAL_KEY, up: bool| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: k,
                dwFlags: if up { KEYEVENTF_KEYUP } else { KEYBD_EVENT_FLAGS(0) },
                ..Default::default()
            },
        },
    };
    let keys = [VK_LWIN, VK_LSHIFT, VK_S];
    let list: Vec<INPUT> =
        keys.iter().map(|k| key(*k, false)).chain(keys.iter().rev().map(|k| key(*k, true))).collect();
    if unsafe { SendInput(&list, size_of::<INPUT>() as i32) } == list.len() as u32 {
        Ok(())
    } else {
        Err("Windows refused".into())
    }
}

/// Counts what is in the Recycle Bins of all drives.
pub fn bin() -> Option<Bin> {
    let mut info = SHQUERYRBINFO { cbSize: size_of::<SHQUERYRBINFO>() as u32, ..Default::default() };
    unsafe { SHQueryRecycleBinW(PCWSTR::null(), &mut info).ok()? };
    Some(Bin { items: info.i64NumItems.try_into().ok()?, bytes: info.i64Size.try_into().ok()? })
}

/// Deletes for good what is in the Recycle Bins. Only for use after the user
/// has said yes.
pub fn empty_bin() -> Result<(), String> {
    let quiet = SHERB_NOCONFIRMATION | SHERB_NOPROGRESSUI | SHERB_NOSOUND;
    let result = unsafe { SHEmptyRecycleBinW(None, PCWSTR::null(), quiet) };
    // Windows also reports an error when somebody else was faster.
    if result.is_ok() || bin().is_some_and(|b| b.items == 0) {
        Ok(())
    } else {
        Err("Not all could be deleted".into())
    }
}

/// Opens the notes app that comes with Windows.
pub fn sticky_notes() -> Result<(), String> {
    let app = w!(r"shell:AppsFolder\Microsoft.MicrosoftStickyNotes_8wekyb3d8bbwe!App");
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        // The tile says what went wrong, so Windows need not.
        fMask: SEE_MASK_FLAG_NO_UI,
        lpFile: app,
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    unsafe { ShellExecuteExW(&mut info) }.map_err(|_| "Not on this PC".into())
}
