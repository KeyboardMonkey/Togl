//! Contrast theme, dark mode, mouse acceleration, animations, night tint and
//! do not disturb.

use super::util::{build, reg_dword, reg_set_dword, system_fn};
use crate::tiles::{Kind, State};
use std::ffi::c_void;
use windows::core::{s, w, GUID, HRESULT, PCWSTR, PWSTR};
use windows::Win32::Foundation::{LPARAM, WPARAM};
use windows::Win32::System::Com::{CoCreateInstance, CoTaskMemFree, CLSCTX_LOCAL_SERVER};
use windows::Win32::System::Registry::HKEY_CURRENT_USER;
use windows::Win32::UI::Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW};
use windows::Win32::UI::WindowsAndMessaging::*;

const REFUSED: &str = "Windows refused";

fn spi(action: SYSTEM_PARAMETERS_INFO_ACTION, param: u32, data: *mut c_void, save: bool) -> bool {
    let flags = if save { SPIF_UPDATEINIFILE | SPIF_SENDCHANGE } else { SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0) };
    unsafe { SystemParametersInfoW(action, param, Some(data), flags).is_ok() }
}

fn done(ok: bool) -> Result<(), String> {
    if ok {
        Ok(())
    } else {
        Err(REFUSED.into())
    }
}

/// Waits up to three seconds for a change to arrive, and until it has held for
/// `calm` tenths of a second.
fn settles(arrived: impl Fn() -> bool, calm: u32) -> bool {
    let mut held = 0;
    for _ in 0..30 {
        std::thread::sleep(std::time::Duration::from_millis(100));
        held = if arrived() { held + 1 } else { 0 };
        if held >= calm {
            return true;
        }
    }
    false
}

fn high_contrast() -> Option<HIGHCONTRASTW> {
    let mut hc = HIGHCONTRASTW { cbSize: size_of::<HIGHCONTRASTW>() as u32, ..Default::default() };
    let size = hc.cbSize;
    spi(SPI_GETHIGHCONTRAST, size, &mut hc as *mut _ as _, false).then_some(hc)
}

pub fn contrast_on() -> bool {
    high_contrast().is_some_and(|hc| hc.dwFlags.contains(HCF_HIGHCONTRASTON))
}

pub fn contrast() -> State {
    match high_contrast() {
        Some(hc) => State::on_off(hc.dwFlags.contains(HCF_HIGHCONTRASTON)),
        None => State::unavailable("Not available"),
    }
}

pub fn set_contrast(on: bool) -> Result<(), String> {
    // The name of the user's own contrast theme is handed back unchanged.
    let mut hc = high_contrast().ok_or(REFUSED)?;
    if on {
        hc.dwFlags |= HCF_HIGHCONTRASTON;
    } else {
        hc.dwFlags &= !HCF_HIGHCONTRASTON;
    }
    let size = hc.cbSize;
    // Windows changes the whole theme in the background. A second change during
    // that time gets lost, so the tile stays busy until it is over.
    done(spi(SPI_SETHIGHCONTRAST, size, &mut hc as *mut _ as _, true) && settles(|| contrast_on() == on, 15))
}

const PERSONALIZE: &str = r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize";

pub fn dark_on() -> bool {
    reg_dword(HKEY_CURRENT_USER, PERSONALIZE, "AppsUseLightTheme") == Some(0)
}

pub fn dark() -> State {
    let system = reg_dword(HKEY_CURRENT_USER, PERSONALIZE, "SystemUsesLightTheme").map_or(dark_on(), |v| v == 0);
    match (dark_on(), system) {
        (true, true) => State::on_off(true),
        (false, false) => State::on_off(false),
        _ => State::new(Kind::Mixed, "Mixed"),
    }
}

pub fn set_dark(on: bool) -> Result<(), String> {
    let v = !on as u32;
    let ok = reg_set_dword(HKEY_CURRENT_USER, PERSONALIZE, "AppsUseLightTheme", v)
        && reg_set_dword(HKEY_CURRENT_USER, PERSONALIZE, "SystemUsesLightTheme", v);
    unsafe {
        // Tells every window that the colours changed. A hung one is skipped.
        SendMessageTimeoutW(
            HWND_BROADCAST,
            WM_SETTINGCHANGE,
            WPARAM(0),
            LPARAM(w!("ImmersiveColorSet").as_ptr() as isize),
            SMTO_ABORTIFHUNG,
            200,
            None,
        );
    }
    done(ok)
}

pub fn mouse() -> State {
    let mut v = [0i32; 3];
    if spi(SPI_GETMOUSE, 0, v.as_mut_ptr() as _, false) {
        State::on_off(v[2] != 0)
    } else {
        State::unavailable("Not available")
    }
}

pub fn set_mouse(on: bool) -> Result<(), String> {
    // The values Windows itself writes for "Enhance pointer precision".
    let mut v: [i32; 3] = if on { [6, 10, 1] } else { [0, 0, 0] };
    done(spi(SPI_SETMOUSE, 0, v.as_mut_ptr() as _, true))
}

pub fn animations() -> State {
    let mut on = 0i32;
    if spi(SPI_GETCLIENTAREAANIMATION, 0, &mut on as *mut i32 as _, false) {
        State::on_off(on != 0)
    } else {
        State::unavailable("Not available")
    }
}

pub fn set_animations(on: bool) -> Result<(), String> {
    // This action takes the value itself in place of a pointer.
    done(spi(SPI_SETCLIENTAREAANIMATION, 0, on as usize as *mut c_void, true))
}

/// A warm colour over all screens. Windows drops it when Togl ends.
pub fn set_tint(on: bool) -> Result<(), String> {
    type Init = unsafe extern "system" fn() -> i32;
    type Effect = unsafe extern "system" fn(*const [f32; 25]) -> i32;
    let (Some(init), Some(effect)) = (
        system_fn("magnification.dll", s!("MagInitialize")),
        system_fn("magnification.dll", s!("MagSetFullscreenColorEffect")),
    ) else {
        return Err("Not available".into());
    };
    let (g, b) = if on { (0.80, 0.55) } else { (1.0, 1.0) };
    #[rustfmt::skip]
    let matrix: [f32; 25] = [
        1.0, 0.0, 0.0, 0.0, 0.0,
        0.0, g,   0.0, 0.0, 0.0,
        0.0, 0.0, b,   0.0, 0.0,
        0.0, 0.0, 0.0, 1.0, 0.0,
        0.0, 0.0, 0.0, 0.0, 1.0,
    ];
    unsafe {
        let init: Init = std::mem::transmute(init);
        let effect: Effect = std::mem::transmute(effect);
        done(init() != 0 && effect(&matrix) != 0)
    }
}

// Do not disturb has no public interface. Windows' own bell button uses this
// one; other open-source tools found and described it. Togl uses it only on
// the builds it is known to work on, and reads every change back.
const DND_CLASS: GUID = GUID::from_u128(0xF53321FA_34F8_4B7F_B9A3_361877CB94CF);
const DND_BUILDS: std::ops::RangeInclusive<u32> = 26100..=26299;
const DND_OFF: PCWSTR = w!("Microsoft.QuietHoursProfile.Unrestricted");
const DND_ON: PCWSTR = w!("Microsoft.QuietHoursProfile.PriorityOnly");

#[windows::core::interface("6BFF4732-81EC-4FFB-AE67-B6C1BC29631F")]
unsafe trait IQuietHoursSettings: windows::core::IUnknown {
    unsafe fn user_selected_profile(&self, profile: *mut PWSTR) -> HRESULT;
    unsafe fn set_user_selected_profile(&self, profile: PCWSTR) -> HRESULT;
}

fn dnd_service() -> Option<IQuietHoursSettings> {
    if !DND_BUILDS.contains(&build()) {
        return None;
    }
    unsafe { CoCreateInstance(&DND_CLASS, None, CLSCTX_LOCAL_SERVER).ok() }
}

fn dnd_profile(service: &IQuietHoursSettings) -> Option<String> {
    unsafe {
        let mut p = PWSTR::null();
        service.user_selected_profile(&mut p).ok().ok()?;
        if p.is_null() {
            return None;
        }
        let name = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as _));
        name.filter(|n| n.starts_with("Microsoft.QuietHoursProfile."))
    }
}

pub fn dnd() -> State {
    match dnd_service().as_ref().and_then(dnd_profile) {
        Some(name) => State::on_off(!name.ends_with(".Unrestricted")),
        None => State::unavailable("Not on this Windows"),
    }
}

pub fn set_dnd(on: bool) -> Result<(), String> {
    let service = dnd_service().ok_or("Not on this Windows")?;
    // An unknown answer means the interface changed: leave it alone.
    dnd_profile(&service).ok_or("Not on this Windows")?;
    unsafe { service.set_user_selected_profile(if on { DND_ON } else { DND_OFF }).ok().map_err(|_| REFUSED)? };
    // An open connection keeps answering with the old value, so every look needs
    // a new one.
    let now = || dnd_service().as_ref().and_then(dnd_profile);
    done(settles(|| now().is_some_and(|name| name.ends_with(".Unrestricted") != on), 1))
}
