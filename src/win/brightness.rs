//! Monitor brightness: DDC/CI for screens on a cable, WMI for laptop panels.

use super::util::{text, wide};
use crate::logic::{from_range, to_range};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};
use windows::core::{w, BOOL, BSTR, PCWSTR};
use windows::Win32::Devices::Display::*;
use windows::Win32::Foundation::{ERROR_SUCCESS, LPARAM, RECT};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Rpc::{RPC_C_AUTHN_WINNT, RPC_C_AUTHZ_NONE};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::System::Wmi::*;

#[derive(Clone, Debug, PartialEq)]
pub struct Level {
    /// `\\.\DISPLAY1#0` for a cable screen, `wmi:` and a path for a laptop panel.
    pub id: String,
    pub name: String,
    pub percent: u32,
}

unsafe extern "system" fn collect(monitor: HMONITOR, _: HDC, _: *mut RECT, list: LPARAM) -> BOOL {
    unsafe { (*(list.0 as *mut Vec<HMONITOR>)).push(monitor) };
    true.into()
}

/// Calls `f` with the id, GDI name and handle of every physical monitor.
fn each_monitor(mut f: impl FnMut(String, String, &PHYSICAL_MONITOR)) {
    let mut list: Vec<HMONITOR> = Vec::new();
    unsafe {
        let _ = EnumDisplayMonitors(None, None, Some(collect), LPARAM(&mut list as *mut _ as isize));
        for m in list {
            let mut info = MONITORINFOEXW::default();
            info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
            let mut n = 0;
            if !GetMonitorInfoW(m, &mut info as *mut _ as *mut MONITORINFO).as_bool()
                || GetNumberOfPhysicalMonitorsFromHMONITOR(m, &mut n).is_err()
                || n == 0
            {
                continue;
            }
            let mut physical = vec![PHYSICAL_MONITOR::default(); n as usize];
            if GetPhysicalMonitorsFromHMONITOR(m, &mut physical).is_ok() {
                let gdi = text(&info.szDevice);
                for (i, p) in physical.iter().enumerate() {
                    f(format!("{gdi}#{i}"), gdi.clone(), p);
                }
                let _ = DestroyPhysicalMonitors(&physical);
            }
        }
    }
}

/// The name on the monitor's own label, for example "DELL U2723QE".
fn screen_name(gdi: &str) -> Option<String> {
    unsafe {
        let (mut np, mut nm) = (0u32, 0u32);
        if GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut np, &mut nm) != ERROR_SUCCESS {
            return None;
        }
        let mut paths = vec![DISPLAYCONFIG_PATH_INFO::default(); np as usize];
        let mut modes = vec![DISPLAYCONFIG_MODE_INFO::default(); nm as usize];
        if QueryDisplayConfig(QDC_ONLY_ACTIVE_PATHS, &mut np, paths.as_mut_ptr(), &mut nm, modes.as_mut_ptr(), None)
            != ERROR_SUCCESS
        {
            return None;
        }
        for p in &paths[..np as usize] {
            let mut source = DISPLAYCONFIG_SOURCE_DEVICE_NAME::default();
            source.header.r#type = DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME;
            source.header.size = size_of_val(&source) as u32;
            source.header.adapterId = p.sourceInfo.adapterId;
            source.header.id = p.sourceInfo.id;
            if DisplayConfigGetDeviceInfo(&mut source.header) != 0 || text(&source.viewGdiDeviceName) != gdi {
                continue;
            }
            let mut target = DISPLAYCONFIG_TARGET_DEVICE_NAME::default();
            target.header.r#type = DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME;
            target.header.size = size_of_val(&target) as u32;
            target.header.adapterId = p.targetInfo.adapterId;
            target.header.id = p.targetInfo.id;
            if DisplayConfigGetDeviceInfo(&mut target.header) == 0 {
                let name = text(&target.monitorFriendlyDeviceName);
                if !name.is_empty() {
                    return Some(name);
                }
            }
        }
    }
    None
}

/// The number of the brightness control in the MCCS standard.
const LUMINANCE: u8 = 0x10;

/// Lowest, current and highest brightness, and whether the screen answers only
/// to the plain DDC/CI command. Some screens describe their abilities wrongly;
/// Windows then refuses the usual way although the command works.
fn range(m: &PHYSICAL_MONITOR) -> Option<(u32, u32, u32, bool)> {
    let (mut min, mut now, mut max) = (0, 0, 0);
    let handle = m.hPhysicalMonitor;
    unsafe {
        if GetMonitorBrightness(handle, &mut min, &mut now, &mut max) != 0 && max > min {
            return Some((min, now, max, false));
        }
        let ok = GetVCPFeatureAndVCPFeatureReply(handle, LUMINANCE, None, &mut now, Some(&mut max)) != 0;
        (ok && max > 0).then_some((0, now.min(max), max, true))
    }
}

/// Asks up to three times: answers over the cable get lost at times.
fn patient_range(m: &PHYSICAL_MONITOR) -> Option<(u32, u32, u32, bool)> {
    (0..3).find_map(|n| {
        if n > 0 {
            std::thread::sleep(Duration::from_millis(60));
        }
        range(m)
    })
}

/// Screens that did not answer, and when they were asked. Each question to a
/// silent screen takes a moment, so it is left alone for a minute.
static SILENT: Mutex<Vec<(String, Instant)>> = Mutex::new(Vec::new());

fn silent() -> MutexGuard<'static, Vec<(String, Instant)>> {
    SILENT.lock().unwrap_or_else(|e| e.into_inner())
}

/// Asks every screen again, for example after the user changed its menu.
pub fn ask_again() {
    silent().clear();
}

pub fn levels() -> Vec<Level> {
    let mut out = laptop().unwrap_or_default();
    silent().retain(|(_, since)| since.elapsed() < Duration::from_secs(60));
    each_monitor(|id, gdi, m| {
        if silent().iter().any(|(s, _)| *s == id) {
            return;
        }
        let Some((min, now, max, _)) = patient_range(m) else {
            silent().push((id, Instant::now()));
            return;
        };
        let name = screen_name(&gdi).unwrap_or_else(|| gdi.trim_start_matches(r"\\.\").to_string());
        out.push(Level { id, name, percent: from_range(now, min, max) });
    });
    out
}

/// Sets some screens. DDC/CI is slow, so all of them go through one pass.
pub fn set(changes: &[(String, u32)]) {
    let wanted = |id: &str| changes.iter().find(|(i, _)| i == id).map(|(_, p)| *p);
    if changes.iter().any(|(id, _)| !id.starts_with("wmi:")) {
        each_monitor(|id, _, m| {
            let Some(percent) = wanted(&id) else { return };
            if let Some((min, _, max, plain)) = patient_range(m) {
                let (handle, value) = (m.hPhysicalMonitor, to_range(percent, min, max));
                unsafe {
                    if plain {
                        SetVCPFeature(handle, LUMINANCE, value);
                    } else {
                        SetMonitorBrightness(handle, value);
                    }
                }
            }
        });
    }
    for (id, percent) in changes {
        if let Some(path) = id.strip_prefix("wmi:") {
            let _ = set_laptop(path, *percent);
        }
    }
}

fn wmi() -> windows::core::Result<IWbemServices> {
    unsafe {
        let locator: IWbemLocator = CoCreateInstance(&WbemLocator, None, CLSCTX_INPROC_SERVER)?;
        let none = BSTR::new();
        let s = locator.ConnectServer(
            &BSTR::from(r"ROOT\WMI"),
            &none,
            &none,
            &none,
            WBEM_FLAG_CONNECT_USE_MAX_WAIT.0,
            &none,
            None,
        )?;
        CoSetProxyBlanket(
            &s,
            RPC_C_AUTHN_WINNT,
            RPC_C_AUTHZ_NONE,
            None,
            RPC_C_AUTHN_LEVEL_CALL,
            RPC_C_IMP_LEVEL_IMPERSONATE,
            None,
            EOAC_NONE,
        )?;
        Ok(s)
    }
}

fn get(o: &IWbemClassObject, name: PCWSTR) -> windows::core::Result<VARIANT> {
    let mut v = VARIANT::default();
    unsafe { o.Get(name, 0, &mut v, None, None)? };
    Ok(v)
}

fn query(s: &IWbemServices, wql: &str) -> windows::core::Result<Vec<IWbemClassObject>> {
    let mut out = Vec::new();
    unsafe {
        let flags = WBEM_FLAG_FORWARD_ONLY | WBEM_FLAG_RETURN_IMMEDIATELY;
        let rows = s.ExecQuery(&BSTR::from("WQL"), &BSTR::from(wql), flags, None)?;
        loop {
            let mut row = [None];
            let mut n = 0;
            rows.Next(3000, &mut row, &mut n).ok()?;
            match row[0].take() {
                Some(o) if n == 1 => out.push(o),
                _ => break,
            }
        }
    }
    Ok(out)
}

fn laptop() -> windows::core::Result<Vec<Level>> {
    let s = wmi()?;
    let now = query(&s, "SELECT InstanceName, CurrentBrightness FROM WmiMonitorBrightness WHERE Active=TRUE")?;
    let methods = query(&s, "SELECT * FROM WmiMonitorBrightnessMethods WHERE Active=TRUE")?;
    let mut out = Vec::new();
    for row in now {
        let instance = get(&row, w!("InstanceName"))?.to_string();
        let percent = u32::try_from(&get(&row, w!("CurrentBrightness"))?)?;
        for m in &methods {
            if get(m, w!("InstanceName"))?.to_string() == instance {
                let path = get(m, w!("__RELPATH"))?.to_string();
                out.push(Level {
                    id: format!("wmi:{path}"),
                    name: "Built-in screen".into(),
                    percent: percent.min(100),
                });
            }
        }
    }
    Ok(out)
}

fn set_laptop(path: &str, percent: u32) -> windows::core::Result<()> {
    let s = wmi()?;
    unsafe {
        let (mut class, mut signature) = (None, None);
        s.GetObject(
            &BSTR::from("WmiMonitorBrightnessMethods"),
            WBEM_FLAG_RETURN_WBEM_COMPLETE,
            None,
            Some(&mut class),
            None,
        )?;
        let class: IWbemClassObject = class.ok_or(windows::Win32::Foundation::E_POINTER)?;
        let method = wide("WmiSetBrightness");
        class.GetMethod(PCWSTR(method.as_ptr()), 0, &mut signature, std::ptr::null_mut())?;
        let input = signature.ok_or(windows::Win32::Foundation::E_POINTER)?.SpawnInstance(0)?;
        // Seconds the driver may take to fade.
        input.Put(w!("Timeout"), 0, &VARIANT::from(0i32), 0)?;
        input.Put(w!("Brightness"), 0, &VARIANT::from(percent.min(100) as u8), 0)?;
        let name = BSTR::from("WmiSetBrightness");
        s.ExecMethod(&BSTR::from(path), &name, WBEM_FLAG_RETURN_WBEM_COMPLETE, None, &input, None, None)
    }
}
