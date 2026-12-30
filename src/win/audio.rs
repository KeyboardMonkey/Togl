//! Volume of every playback and recording device, and the "Mute mic" tile.

use crate::logic;
use crate::tiles::{Kind, State};
use windows::core::{HSTRING, PWSTR};
use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::{CoCreateInstance, CoTaskMemFree, CLSCTX_ALL, STGM_READ};

#[derive(Clone, Debug, PartialEq)]
pub struct Endpoint {
    pub id: String,
    pub name: String,
    pub mic: bool,
    pub main: bool,
    pub volume: u32,
    pub muted: bool,
}

fn enumerator() -> windows::core::Result<IMMDeviceEnumerator> {
    unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }
}

fn take(p: PWSTR) -> String {
    unsafe {
        let s = if p.is_null() { String::new() } else { p.to_string().unwrap_or_default() };
        CoTaskMemFree(Some(p.0 as _));
        s
    }
}

fn id(device: &IMMDevice) -> String {
    unsafe { device.GetId().map(take).unwrap_or_default() }
}

fn control(device: &IMMDevice) -> windows::core::Result<IAudioEndpointVolume> {
    unsafe { device.Activate(CLSCTX_ALL, None) }
}

fn active(flow: EDataFlow) -> Vec<IMMDevice> {
    let list = enumerator().and_then(|e| unsafe { e.EnumAudioEndpoints(flow, DEVICE_STATE_ACTIVE) });
    let Ok(list) = list else { return Vec::new() };
    unsafe { (0..list.GetCount().unwrap_or(0)).filter_map(|i| list.Item(i).ok()).collect() }
}

/// The id of the main output, which is what the volume bar controls.
pub fn main_output() -> Option<String> {
    unsafe { enumerator().ok()?.GetDefaultAudioEndpoint(eRender, eConsole).ok().map(|d| id(&d)) }
}

/// All connected devices, the main output first.
pub fn endpoints() -> Vec<Endpoint> {
    let main = main_output();
    let mut out = Vec::new();
    for (flow, mic) in [(eRender, false), (eCapture, true)] {
        for d in active(flow) {
            let Ok(c) = control(&d) else { continue };
            unsafe {
                let name = d
                    .OpenPropertyStore(STGM_READ)
                    .and_then(|s| s.GetValue(&PKEY_Device_FriendlyName))
                    .map(|v| v.to_string())
                    .unwrap_or_default();
                let id = id(&d);
                out.push(Endpoint {
                    main: main.as_ref() == Some(&id),
                    id,
                    name,
                    mic,
                    volume: (c.GetMasterVolumeLevelScalar().unwrap_or(0.0) * 100.0).round() as u32,
                    muted: c.GetMute().is_ok_and(|m| m.as_bool()),
                });
            }
        }
    }
    out.sort_by_key(|e| (!e.main, e.mic));
    out
}

fn by_id(id: &str) -> windows::core::Result<IAudioEndpointVolume> {
    unsafe { control(&enumerator()?.GetDevice(&HSTRING::from(id))?) }
}

pub fn set_volume(id: &str, percent: u32) {
    if let Ok(c) = by_id(id) {
        unsafe {
            let _ = c.SetMasterVolumeLevelScalar(percent.min(100) as f32 / 100.0, std::ptr::null());
        }
    }
}

pub fn set_mute(id: &str, muted: bool) {
    if let Ok(c) = by_id(id) {
        unsafe {
            let _ = c.SetMute(muted, std::ptr::null());
        }
    }
}

pub fn mics() -> State {
    let muted: Vec<bool> = active(eCapture)
        .iter()
        .filter_map(|d| control(d).and_then(|c| unsafe { c.GetMute() }).ok())
        .map(|m| m.as_bool())
        .collect();
    match logic::combine(&muted) {
        None => State::unavailable("No microphone"),
        // One open microphone is enough to be heard.
        Some(Kind::Mixed) => State::new(Kind::Mixed, "Partly muted"),
        Some(k) => State::named(k == Kind::On, "Muted", "Live"),
    }
}

pub fn set_mics(muted: bool) -> Result<(), String> {
    let mut ok = true;
    for d in active(eCapture) {
        ok &= control(&d).and_then(|c| unsafe { c.SetMute(muted, std::ptr::null()) }).is_ok();
    }
    if ok {
        Ok(())
    } else {
        Err("Windows refused".into())
    }
}
