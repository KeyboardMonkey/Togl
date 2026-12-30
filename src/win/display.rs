//! HDR and refresh rate, on all screens at once.

use super::util::text;
use crate::logic::{self, Screen};
use crate::tiles::{Kind, State};
use windows::core::PCWSTR;
use windows::Win32::Devices::Display::*;
use windows::Win32::Foundation::{ERROR_SUCCESS, LUID, WIN32_ERROR};
use windows::Win32::Graphics::Gdi::*;

// Windows 11 24H2 separates HDR from automatic colour management. The bindings
// do not know these two calls yet, so they are declared here.
const GET_ADVANCED_COLOR_INFO_2: i32 = 15;
const SET_HDR_STATE: i32 = 16;

#[repr(C)]
struct ColorInfo2 {
    header: DISPLAYCONFIG_DEVICE_INFO_HEADER,
    value: u32,
    encoding: u32,
    bits: u32,
    active_mode: u32,
}

#[repr(C)]
struct SetHdr {
    header: DISPLAYCONFIG_DEVICE_INFO_HEADER,
    value: u32,
}

const _: () = assert!(size_of::<DISPLAYCONFIG_DEVICE_INFO_HEADER>() == 20);
const _: () = assert!(size_of::<ColorInfo2>() == 36);
const _: () = assert!(size_of::<SetHdr>() == 24);
const _: () = assert!(size_of::<DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO>() == 32);
const _: () = assert!(size_of::<DISPLAYCONFIG_SET_ADVANCED_COLOR_STATE>() == 24);

struct Target {
    adapter: LUID,
    id: u32,
    /// `None` when the screen has no HDR.
    hdr: Option<bool>,
    /// The 24H2 call answered for this screen.
    modern: bool,
}

fn header(kind: i32, size: usize, adapter: LUID, id: u32) -> DISPLAYCONFIG_DEVICE_INFO_HEADER {
    DISPLAYCONFIG_DEVICE_INFO_HEADER {
        r#type: DISPLAYCONFIG_DEVICE_INFO_TYPE(kind),
        size: size as u32,
        adapterId: adapter,
        id,
    }
}

fn targets() -> Vec<Target> {
    let mut paths = Vec::new();
    // The number of screens can change between the two calls.
    for _ in 0..3 {
        let (mut np, mut nm) = (0u32, 0u32);
        unsafe {
            if GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut np, &mut nm) != ERROR_SUCCESS {
                return Vec::new();
            }
            paths = vec![DISPLAYCONFIG_PATH_INFO::default(); np as usize];
            let mut modes = vec![DISPLAYCONFIG_MODE_INFO::default(); nm as usize];
            let r = QueryDisplayConfig(
                QDC_ONLY_ACTIVE_PATHS,
                &mut np,
                paths.as_mut_ptr(),
                &mut nm,
                modes.as_mut_ptr(),
                None,
            );
            if r == ERROR_SUCCESS {
                paths.truncate(np as usize);
                break;
            }
            paths.clear();
        }
    }
    paths
        .iter()
        .map(|p| {
            let (adapter, id) = (p.targetInfo.adapterId, p.targetInfo.id);
            let (hdr, modern) = color_info(adapter, id);
            Target { adapter, id, hdr, modern }
        })
        .collect()
}

fn color_info(adapter: LUID, id: u32) -> (Option<bool>, bool) {
    unsafe {
        let mut new = ColorInfo2 {
            header: header(GET_ADVANCED_COLOR_INFO_2, size_of::<ColorInfo2>(), adapter, id),
            value: 0,
            encoding: 0,
            bits: 0,
            active_mode: 0,
        };
        if DisplayConfigGetDeviceInfo(&mut new.header) == 0 {
            // Bit 4: HDR supported. Bit 5: HDR switched on by the user.
            return ((new.value & 0x10 != 0).then_some(new.value & 0x20 != 0), true);
        }
        let mut old = DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO {
            header: header(
                DISPLAYCONFIG_DEVICE_INFO_GET_ADVANCED_COLOR_INFO.0,
                size_of::<DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO>(),
                adapter,
                id,
            ),
            ..Default::default()
        };
        if DisplayConfigGetDeviceInfo(&mut old.header) == 0 {
            // Bit 0: supported. Bit 1: on. Bit 2: wide colour is enforced, which
            // is not HDR.
            let v = old.Anonymous.value;
            return ((v & 1 != 0 && v & 4 == 0).then_some(v & 2 != 0), false);
        }
    }
    (None, false)
}

pub fn hdr() -> State {
    let states: Vec<bool> = targets().iter().filter_map(|t| t.hdr).collect();
    match logic::combine(&states) {
        None => State::unavailable("No HDR screen"),
        Some(Kind::Mixed) => State::new(Kind::Mixed, "Mixed"),
        Some(kind) => State::on_off(kind == Kind::On),
    }
}

pub fn set_hdr(on: bool) -> Result<(), String> {
    let mut failed = false;
    for t in targets().iter().filter(|t| t.hdr == Some(!on)) {
        let code = unsafe {
            if t.modern {
                let s =
                    SetHdr { header: header(SET_HDR_STATE, size_of::<SetHdr>(), t.adapter, t.id), value: on as u32 };
                DisplayConfigSetDeviceInfo(&s.header)
            } else {
                let mut s = DISPLAYCONFIG_SET_ADVANCED_COLOR_STATE {
                    header: header(
                        DISPLAYCONFIG_DEVICE_INFO_SET_ADVANCED_COLOR_STATE.0,
                        size_of::<DISPLAYCONFIG_SET_ADVANCED_COLOR_STATE>(),
                        t.adapter,
                        t.id,
                    ),
                    ..Default::default()
                };
                s.Anonymous.value = on as u32;
                DisplayConfigSetDeviceInfo(&s.header)
            }
        };
        failed |= WIN32_ERROR(code as u32) != ERROR_SUCCESS;
    }
    if failed {
        Err("Windows refused".into())
    } else {
        Ok(())
    }
}

/// The active screens: device name, current mode, all modes of the same size.
fn screens() -> Vec<([u16; 32], DEVMODEW, Screen)> {
    let mut out = Vec::new();
    for i in 0.. {
        let mut dev = DISPLAY_DEVICEW { cb: size_of::<DISPLAY_DEVICEW>() as u32, ..Default::default() };
        unsafe {
            if !EnumDisplayDevicesW(None, i, &mut dev, 0).as_bool() {
                break;
            }
            if !dev.StateFlags.contains(DISPLAY_DEVICE_ATTACHED_TO_DESKTOP) {
                continue;
            }
            let name = PCWSTR(dev.DeviceName.as_ptr());
            let mut now = DEVMODEW { dmSize: size_of::<DEVMODEW>() as u16, ..Default::default() };
            if text(&dev.DeviceName).is_empty()
                || !EnumDisplaySettingsExW(name, ENUM_CURRENT_SETTINGS, &mut now, ENUM_DISPLAY_SETTINGS_FLAGS(0))
                    .as_bool()
            {
                continue;
            }
            let mut rates = Vec::new();
            for m in 0.. {
                let mut mode = DEVMODEW { dmSize: size_of::<DEVMODEW>() as u16, ..Default::default() };
                if !EnumDisplaySettingsExW(
                    name,
                    ENUM_DISPLAY_SETTINGS_MODE(m),
                    &mut mode,
                    ENUM_DISPLAY_SETTINGS_FLAGS(0),
                )
                .as_bool()
                {
                    break;
                }
                let same = (mode.dmPelsWidth, mode.dmPelsHeight, mode.dmBitsPerPel)
                    == (now.dmPelsWidth, now.dmPelsHeight, now.dmBitsPerPel);
                if same && !rates.contains(&mode.dmDisplayFrequency) {
                    rates.push(mode.dmDisplayFrequency);
                }
            }
            out.push((dev.DeviceName, now, Screen { now: now.dmDisplayFrequency, rates }));
        }
    }
    out
}

pub fn refresh() -> State {
    logic::refresh_state(&screens().into_iter().map(|s| s.2).collect::<Vec<_>>())
}

pub fn set_refresh(fast: bool) -> Result<(), String> {
    let (mut changed, mut failed) = (false, false);
    for (name, mut mode, screen) in screens() {
        let Some(hz) = screen.target(fast) else { continue };
        mode.dmDisplayFrequency = hz;
        mode.dmFields = DM_PELSWIDTH | DM_PELSHEIGHT | DM_BITSPERPEL | DM_DISPLAYFREQUENCY;
        let name = PCWSTR(name.as_ptr());
        unsafe {
            let ok = ChangeDisplaySettingsExW(name, Some(&mode), None, CDS_TEST, None) == DISP_CHANGE_SUCCESSFUL
                && ChangeDisplaySettingsExW(name, Some(&mode), None, CDS_UPDATEREGISTRY | CDS_NORESET, None)
                    == DISP_CHANGE_SUCCESSFUL;
            changed |= ok;
            failed |= !ok;
        }
    }
    if changed {
        // Applies all screens in one step.
        failed |= unsafe { ChangeDisplaySettingsExW(None, None, None, CDS_TYPE(0), None) } != DISP_CHANGE_SUCCESSFUL;
    }
    if failed {
        Err("Windows refused".into())
    } else {
        Ok(())
    }
}
