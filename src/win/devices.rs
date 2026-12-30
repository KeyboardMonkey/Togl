//! Finding, disabling and enabling the camera, microphone, speaker and wired
//! network devices. Reading works for everybody; only the admin helper calls
//! `switch`.

use super::audio;
use super::util::{multi, reg_delete, reg_dword, reg_set_string, reg_string, text, wide};
use crate::logic;
use crate::proto::Outcome;
use crate::tiles::{Kind, State, Tile};
use windows::core::{GUID, PCWSTR};
use windows::Win32::Devices::DeviceAndDriverInstallation::*;
use windows::Win32::Devices::Properties::*;
use windows::Win32::Foundation::DEVPROPKEY;
use windows::Win32::System::Registry::HKEY_LOCAL_MACHINE;

const VIDEO_CAMERA: GUID = GUID::from_u128(0xE5323777_F976_4F5B_9B55_B94699C46E44);
/// Infrared cameras for Windows Hello. Togl leaves them on.
const SENSOR_CAMERA: GUID = GUID::from_u128(0x24E552D7_6523_47F7_A647_D3465BF1F5CA);
const ENDPOINT_CLASS: &str = "{c166523c-fe0c-4a94-a586-f1a80cfbbf3e}";
const NET_CLASS: &str = "{4d36e972-e325-11ce-bfc1-08002be10318}";
/// Only administrators can write here, so the panel cannot slip a device in.
const KEY: &str = r"SOFTWARE\Togl";

#[derive(Clone, Debug, PartialEq)]
pub struct Device {
    pub id: String,
    pub name: String,
    pub on: bool,
    /// What else goes off with this device.
    pub also: Option<&'static str>,
}

fn locate(id: &str, flags: CM_LOCATE_DEVNODE_FLAGS) -> Option<u32> {
    let id = wide(id);
    let mut inst = 0;
    unsafe { (CM_Locate_DevNodeW(&mut inst, PCWSTR(id.as_ptr()), flags) == CR_SUCCESS).then_some(inst) }
}

/// A device that is plugged in, switched on or not.
fn present(id: &str) -> Option<u32> {
    locate(id, CM_LOCATE_DEVNODE_NORMAL)
}

fn property(inst: u32, key: &DEVPROPKEY) -> Option<Vec<u8>> {
    let mut kind = DEVPROPTYPE::default();
    let mut buf = vec![0u8; 4096];
    let mut len = buf.len() as u32;
    let r = unsafe { CM_Get_DevNode_PropertyW(inst, key, &mut kind, Some(buf.as_mut_ptr()), &mut len, 0) };
    (r == CR_SUCCESS).then(|| {
        buf.truncate(len as usize);
        buf
    })
}

fn string(bytes: &[u8]) -> String {
    text(&bytes.chunks_exact(2).map(|b| u16::from_le_bytes([b[0], b[1]])).collect::<Vec<_>>())
}

fn property_text(inst: u32, key: &DEVPROPKEY) -> Option<String> {
    property(inst, key).map(|b| string(&b)).filter(|s| !s.is_empty())
}

fn class(inst: u32) -> Option<GUID> {
    let b = property(inst, &DEVPKEY_Device_ClassGuid)?;
    let b: &[u8; 16] = b.as_slice().try_into().ok()?;
    let word = |i: usize| u16::from_le_bytes([b[i], b[i + 1]]);
    let first = u32::from_le_bytes([b[0], b[1], b[2], b[3]]);
    Some(GUID::from_values(first, word(4), word(6), [b[8], b[9], b[10], b[11], b[12], b[13], b[14], b[15]]))
}

fn name(inst: u32) -> String {
    property_text(inst, &DEVPKEY_Device_FriendlyName)
        .or_else(|| property_text(inst, &DEVPKEY_Device_DeviceDesc))
        .unwrap_or_else(|| "Unnamed device".into())
}

fn is_on(inst: u32) -> bool {
    let (mut status, mut problem) = (CM_DEVNODE_STATUS_FLAGS(0), CM_PROB(0));
    let r = unsafe { CM_Get_DevNode_Status(&mut status, &mut problem, inst, 0) };
    !(r == CR_SUCCESS && status.0 & DN_HAS_PROBLEM.0 != 0 && problem == CM_PROB_DISABLED)
}

/// Device ids that offer an interface, switched on or not.
fn with_interface(kind: &GUID) -> Vec<String> {
    let flags = CM_GET_DEVICE_INTERFACE_LIST_ALL_DEVICES;
    let mut len = 0;
    unsafe {
        if CM_Get_Device_Interface_List_SizeW(&mut len, kind, None, flags) != CR_SUCCESS || len == 0 {
            return Vec::new();
        }
        let mut buf = vec![0u16; len as usize];
        if CM_Get_Device_Interface_ListW(kind, None, &mut buf, flags) != CR_SUCCESS {
            return Vec::new();
        }
        let mut ids: Vec<String> = multi(&buf).iter().filter_map(|i| interface_device(i)).collect();
        ids.sort();
        ids.dedup();
        ids
    }
}

fn interface_device(interface: &str) -> Option<String> {
    let i = wide(interface);
    let mut kind = DEVPROPTYPE::default();
    let mut buf = [0u8; 1024];
    let mut len = buf.len() as u32;
    let r = unsafe {
        CM_Get_Device_Interface_PropertyW(
            PCWSTR(i.as_ptr()),
            &DEVPKEY_Device_InstanceId,
            &mut kind,
            Some(buf.as_mut_ptr()),
            &mut len,
            0,
        )
    };
    (r == CR_SUCCESS).then(|| string(&buf[..len as usize]))
}

fn of_class(class: &str) -> Vec<String> {
    let class = wide(class);
    let filter = PCWSTR(class.as_ptr());
    let mut len = 0;
    unsafe {
        if CM_Get_Device_ID_List_SizeW(&mut len, filter, CM_GETIDLIST_FILTER_CLASS) != CR_SUCCESS || len == 0 {
            return Vec::new();
        }
        let mut buf = vec![0u16; len as usize];
        if CM_Get_Device_ID_ListW(filter, &mut buf, CM_GETIDLIST_FILTER_CLASS) != CR_SUCCESS {
            return Vec::new();
        }
        multi(&buf)
    }
}

/// The class a device must have before Togl touches it.
fn right_class(tile: Tile, inst: u32) -> bool {
    let c = class(inst);
    match tile {
        Tile::Camera => c == Some(GUID_DEVCLASS_CAMERA) || c == Some(GUID_DEVCLASS_IMAGE),
        Tile::MicDevice | Tile::SpeakerDevice => c == Some(GUID_DEVCLASS_MEDIA),
        Tile::Ethernet => c == Some(GUID_DEVCLASS_NET) && is_cable_adapter(inst),
        _ => false,
    }
}

fn is_cable_adapter(inst: u32) -> bool {
    let Some(driver) = property_text(inst, &DEVPKEY_Device_Driver) else { return false };
    let path = format!(r"SYSTEM\CurrentControlSet\Control\Class\{driver}");
    let value = |name| reg_dword(HKEY_LOCAL_MACHINE, &path, name);
    // Type 6 is Ethernet, characteristic 4 is a physical adapter, and medium 14
    // is a cable. Virtual switches, VPNs and Bluetooth fail one of the three.
    value("*IfType") == Some(6)
        && value("Characteristics").is_some_and(|c| c & 4 != 0)
        && value("*PhysicalMediaType") == Some(14)
}

const CAPTURE: &str = r"SWD\MMDEVAPI\{0.0.1.";
const RENDER: &str = r"SWD\MMDEVAPI\{0.0.0.";

/// Every sound device behind an endpoint of this kind. The endpoints of a
/// switched-off device are only known as absent ones.
fn sound_devices(prefix: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for endpoint in of_class(ENDPOINT_CLASS) {
        if !starts_with(&endpoint, prefix) {
            continue;
        }
        let Some(inst) = locate(&endpoint, CM_LOCATE_DEVNODE_PHANTOM) else { continue };
        let Some(parent) = property_text(inst, &DEVPKEY_Device_Parent) else { continue };
        let Some(device) = present(&parent) else { continue };
        let live = present(&endpoint).is_some();
        if (live || !is_on(device)) && !out.iter().any(|p| p.eq_ignore_ascii_case(&parent)) {
            out.push(parent);
        }
    }
    out
}

fn starts_with(s: &str, prefix: &str) -> bool {
    s.get(..prefix.len()).is_some_and(|p| p.eq_ignore_ascii_case(prefix))
}

fn contains(list: &[String], id: &str) -> bool {
    list.iter().any(|i| i.eq_ignore_ascii_case(id))
}

fn main_speaker() -> Option<String> {
    let endpoint = present(&format!(r"SWD\MMDEVAPI\{}", audio::main_output()?))?;
    property_text(endpoint, &DEVPKEY_Device_Parent)
}

/// Devices Togl switched off and has not switched on again.
fn remembered(tile: Tile) -> Vec<String> {
    reg_string(HKEY_LOCAL_MACHINE, KEY, tile.key())
        .map(|s| s.split('|').filter(|p| !p.is_empty()).map(String::from).collect())
        .unwrap_or_default()
}

fn remember(tile: Tile, ids: &[String]) -> bool {
    if ids.is_empty() {
        reg_delete(HKEY_LOCAL_MACHINE, KEY, tile.key());
        return true;
    }
    reg_set_string(HKEY_LOCAL_MACHINE, KEY, tile.key(), &ids.join("|"))
}

/// The devices one tile stands for.
pub fn devices(tile: Tile) -> Vec<Device> {
    let mut ids = match tile {
        Tile::Camera => with_interface(&VIDEO_CAMERA),
        Tile::MicDevice => sound_devices(CAPTURE),
        Tile::SpeakerDevice => main_speaker().into_iter().collect(),
        Tile::Ethernet => of_class(NET_CLASS),
        _ => Vec::new(),
    };
    let off = remembered(tile);
    if tile == Tile::SpeakerDevice && off.iter().any(|i| present(i).is_some_and(|d| !is_on(d))) {
        // Windows has moved on to another output, but the tile still stands for
        // the one that is off.
        ids = off;
    }
    let shared = match tile {
        Tile::Camera => with_interface(&SENSOR_CAMERA),
        Tile::MicDevice => sound_devices(RENDER),
        Tile::SpeakerDevice => sound_devices(CAPTURE),
        _ => Vec::new(),
    };
    let also = match tile {
        Tile::Camera => "the infrared camera for Windows Hello",
        Tile::MicDevice => "its speakers",
        _ => "its microphone",
    };
    ids.into_iter()
        .filter_map(|id| {
            let inst = present(&id).filter(|i| right_class(tile, *i))?;
            Some(Device { name: name(inst), on: is_on(inst), also: contains(&shared, &id).then_some(also), id })
        })
        .collect()
}

pub fn state(tile: Tile) -> State {
    let found = devices(tile);
    match logic::combine(&found.iter().map(|d| d.on).collect::<Vec<_>>()) {
        None => State::unavailable(match tile {
            Tile::Camera => "No camera",
            Tile::MicDevice => "No microphone",
            Tile::SpeakerDevice => "No speaker",
            _ => "No cable adapter",
        }),
        Some(Kind::Mixed) => State::new(Kind::Mixed, "Partly on"),
        Some(Kind::Off) => {
            let ours = remembered(tile);
            let by_togl = found.iter().any(|d| contains(&ours, &d.id));
            State::new(Kind::Off, if by_togl { "Off" } else { "Off in Windows" })
        }
        Some(_) => State::on_off(true),
    }
}

/// Drops every device that somebody has switched on again outside Togl. Without
/// this, Togl could later switch on a device that the user switched off in
/// Windows on purpose. Returns what is left.
fn forget_switched_on(tile: Tile) -> Vec<String> {
    let before = remembered(tile);
    let mut ours = before.clone();
    // A device that waits for a restart still counts as on, but it is Togl's.
    ours.retain(|i| !present(i).is_some_and(|d| is_on(d) && !needs_restart(d)));
    if ours.len() != before.len() {
        remember(tile, &ours);
    }
    ours
}

/// Runs once when the admin helper starts.
pub fn tidy() {
    for tile in [Tile::Camera, Tile::MicDevice, Tile::SpeakerDevice, Tile::Ethernet] {
        forget_switched_on(tile);
    }
}

/// Runs in the admin helper. Looks the devices up afresh and checks the class
/// of each one directly before the call.
pub fn switch(tile: Tile, on: bool) -> Outcome {
    let mut ours = forget_switched_on(tile);
    let targets: Vec<String> = if on {
        ours.iter().filter(|i| present(i).is_some_and(|d| !is_on(d))).cloned().collect()
    } else {
        devices(tile).into_iter().filter(|d| d.on).map(|d| d.id).collect()
    };
    if targets.is_empty() {
        return Outcome::Nothing;
    }
    let mut worst = Outcome::Done;
    for id in targets {
        let Some(inst) = present(&id).filter(|i| right_class(tile, *i)) else {
            worst = worst.max(Outcome::Failed);
            continue;
        };
        // Written first: if anything goes wrong in between, Togl still knows
        // which device to switch back on.
        if !on && !contains(&ours, &id) {
            ours.push(id.clone());
            if !remember(tile, &ours) {
                return Outcome::Failed;
            }
        }
        let code = unsafe {
            if on {
                CM_Enable_DevNode(inst, 0)
            } else {
                CM_Disable_DevNode(inst, CM_DISABLE_UI_NOT_OK | CM_DISABLE_PERSIST)
            }
        };
        let result = match code {
            CR_SUCCESS if needs_restart(inst) => Outcome::NeedsRestart,
            CR_SUCCESS => Outcome::Done,
            CR_NEED_RESTART => Outcome::NeedsRestart,
            CR_REMOVE_VETOED => Outcome::InUse,
            _ => Outcome::Failed,
        };
        let is_off_now = !is_on(inst);
        if (on && !is_off_now) || (!on && !is_off_now && result != Outcome::NeedsRestart) {
            ours.retain(|i| !i.eq_ignore_ascii_case(&id));
            remember(tile, &ours);
        }
        worst = worst.max(result);
    }
    worst
}

fn needs_restart(inst: u32) -> bool {
    let (mut status, mut problem) = (CM_DEVNODE_STATUS_FLAGS(0), CM_PROB(0));
    let r = unsafe { CM_Get_DevNode_Status(&mut status, &mut problem, inst, 0) };
    r == CR_SUCCESS && status.0 & DN_NEED_RESTART.0 != 0
}
