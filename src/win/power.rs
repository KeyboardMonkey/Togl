//! Best performance, Energy saver, keep awake and shutting down.

use super::util::{system_fn, Owned};
use crate::tiles::{Kind, State};
use windows::core::{s, w, GUID, PCSTR};
use windows::Win32::Foundation::{ERROR_SUCCESS, HANDLE};
use windows::Win32::Security::*;
use windows::Win32::System::Power::*;
use windows::Win32::System::Shutdown::*;
use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

const REFUSED: &str = "Windows refused";

/// Balanced, best power efficiency, best performance. Settings store the index.
const MODES: [GUID; 3] = [
    GUID::zeroed(),
    GUID::from_u128(0x961CC777_2547_4F9D_8174_7D86181B8A7A),
    GUID::from_u128(0xDED574B5_45A0_4F42_8737_46345C09C238),
];
const PERFORMANCE: u8 = 2;

type GetMode = unsafe extern "system" fn(*mut GUID) -> u32;
type SetMode = unsafe extern "system" fn(*const GUID) -> u32;

// Windows 11 only, so looked up when needed.
const GET: [PCSTR; 2] = [s!("PowerGetUserConfiguredACPowerMode"), s!("PowerGetUserConfiguredDCPowerMode")];
const SET: [PCSTR; 2] = [s!("PowerSetUserConfiguredACPowerMode"), s!("PowerSetUserConfiguredDCPowerMode")];

fn get_mode(source: usize) -> Option<u8> {
    let f: GetMode = unsafe { std::mem::transmute(system_fn("powrprof.dll", GET[source])?) };
    let mut g = GUID::zeroed();
    if unsafe { f(&mut g) } != 0 {
        return None;
    }
    MODES.iter().position(|m| *m == g).map(|i| i as u8)
}

fn set_mode(source: usize, mode: u8) -> bool {
    let Some(f) = system_fn("powrprof.dll", SET[source]) else { return false };
    let f: SetMode = unsafe { std::mem::transmute(f) };
    unsafe { f(&MODES[mode.min(2) as usize]) == 0 }
}

fn status() -> SYSTEM_POWER_STATUS {
    let mut s = SYSTEM_POWER_STATUS::default();
    unsafe {
        let _ = GetSystemPowerStatus(&mut s);
    }
    s
}

fn on_battery() -> bool {
    status().ACLineStatus == 0
}

fn saver_on() -> bool {
    status().SystemStatusFlag == 1
}

pub fn performance() -> State {
    let Some(mode) = get_mode(on_battery() as usize) else {
        return State::unavailable("Needs Windows 11");
    };
    if saver_on() {
        return State::unavailable("Energy saver is on");
    }
    State::on_off(mode == PERFORMANCE)
}

/// Returns the modes to remember while "Best performance" is on.
pub fn set_performance(on: bool, before: Option<(u8, u8)>) -> Result<Option<(u8, u8)>, String> {
    let (ac, dc) = if on { (PERFORMANCE, PERFORMANCE) } else { before.unwrap_or((0, 0)) };
    let now = (get_mode(0).unwrap_or(0), get_mode(1).unwrap_or(0));
    if !(set_mode(0, ac) && set_mode(1, dc)) {
        return Err("Not in this power plan".into());
    }
    // A mode of "best performance" is nothing to go back to.
    let keep = |m: u8| if m == PERFORMANCE { 0 } else { m };
    Ok(on.then_some((keep(now.0), keep(now.1))))
}

const SAVER_GROUP: GUID = GUID::from_u128(0xDE830923_A562_41AF_A086_E3A2C6BAD2DA);
const SAVER_THRESHOLD: GUID = GUID::from_u128(0xE69653CA_CF7F_4F05_AA73_CB833FA90AD4);

fn with_scheme<T>(f: impl FnOnce(*const GUID) -> Option<T>) -> Option<T> {
    unsafe {
        let mut scheme = std::ptr::null_mut();
        if PowerGetActiveScheme(None, &mut scheme) != ERROR_SUCCESS || scheme.is_null() {
            return None;
        }
        let r = f(scheme);
        let _ = windows::Win32::Foundation::LocalFree(Some(windows::Win32::Foundation::HLOCAL(scheme as _)));
        r
    }
}

fn threshold() -> Option<u32> {
    with_scheme(|scheme| unsafe {
        let mut v = 0;
        (PowerReadDCValueIndex(None, Some(scheme), Some(&SAVER_GROUP), Some(&SAVER_THRESHOLD), &mut v) == 0)
            .then_some(v)
    })
}

fn set_threshold(v: u32) -> bool {
    with_scheme(|scheme| unsafe {
        (PowerWriteDCValueIndex(None, scheme, Some(&SAVER_GROUP), Some(&SAVER_THRESHOLD), v) == 0
            && PowerSetActiveScheme(None, Some(scheme)) == ERROR_SUCCESS)
            .then_some(())
    })
    .is_some()
}

pub fn saver() -> State {
    let s = status();
    // 128: no battery. 255: unknown.
    if s.BatteryFlag == 255 || s.BatteryFlag & 128 != 0 {
        return State::unavailable("No battery");
    }
    if s.ACLineStatus != 0 {
        return State::unavailable("Only on battery");
    }
    State::new(
        if s.SystemStatusFlag == 1 { Kind::On } else { Kind::Off },
        if s.SystemStatusFlag == 1 { "On" } else { "Off" },
    )
}

/// Energy saver starts below a battery level. Togl raises that level to 100 and
/// later puts the old one back. Returns the level to remember.
pub fn set_saver(on: bool, before: Option<u32>) -> Result<Option<u32>, String> {
    if on {
        let old = before.or_else(threshold).ok_or(REFUSED)?;
        return if set_threshold(100) { Ok(Some(old)) } else { Err(REFUSED.into()) };
    }
    // Without a remembered level Windows switched it on by itself.
    let old = before.ok_or("Turned on by Windows")?;
    if set_threshold(old) {
        Ok(None)
    } else {
        Err(REFUSED.into())
    }
}

/// Must run on a thread that lives as long as the effect should.
pub fn keep_awake(on: bool) {
    unsafe {
        SetThreadExecutionState(if on {
            ES_CONTINUOUS | ES_SYSTEM_REQUIRED | ES_DISPLAY_REQUIRED
        } else {
            ES_CONTINUOUS
        });
    }
}

fn allow_shutdown() -> windows::core::Result<()> {
    unsafe {
        let mut token = HANDLE::default();
        OpenProcessToken(GetCurrentProcess(), TOKEN_ADJUST_PRIVILEGES | TOKEN_QUERY, &mut token)?;
        let token = Owned(token);
        let mut p = TOKEN_PRIVILEGES { PrivilegeCount: 1, ..Default::default() };
        LookupPrivilegeValueW(None, SE_SHUTDOWN_NAME, &mut p.Privileges[0].Luid)?;
        p.Privileges[0].Attributes = SE_PRIVILEGE_ENABLED;
        AdjustTokenPrivileges(token.0, false, Some(&p), 0, None, None)
    }
}

/// Starts Windows' own 60-second notice. Programs with unsaved work are not
/// forced to close.
pub fn shut_down() -> Result<(), String> {
    allow_shutdown()
        .and_then(|_| unsafe {
            InitiateSystemShutdownExW(
                None,
                w!("The shutdown timer in Togl has run out. Open Togl and click the tile to cancel."),
                60,
                false,
                false,
                SHTDN_REASON_MAJOR_OTHER | SHTDN_REASON_MINOR_OTHER | SHTDN_REASON_FLAG_PLANNED,
            )
        })
        .map_err(|_| REFUSED.into())
}

/// Stops a shutdown whose notice is running. False when there is none.
pub fn cancel_shutdown() -> bool {
    // A freshly started Togl does not have the right switched on yet.
    allow_shutdown().is_ok() && unsafe { AbortSystemShutdownW(None).is_ok() }
}
