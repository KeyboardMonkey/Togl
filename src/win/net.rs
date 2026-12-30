//! Wired adapters and the metered setting of the connected Wi-Fi network.

use super::util::system_fn;
use crate::logic::Wired;
use crate::tiles::State;
use std::ffi::c_void;
use windows::core::{s, GUID, HSTRING, PCWSTR};
use windows::Networking::Connectivity::{
    ConnectionProfile, NetworkConnectivityLevel, NetworkCostType, NetworkInformation,
};
use windows::Win32::Foundation::{ERROR_ACCESS_DENIED, ERROR_SUCCESS};
use windows::Win32::NetworkManagement::IpHelper::*;
use windows::Win32::NetworkManagement::Ndis::{IfOperStatusUp, NdisPhysicalMedium802_3};
use windows::Win32::NetworkManagement::WindowsConnectionManager::*;
use windows::Win32::Networking::WinSock::AF_UNSPEC;

pub fn wired() -> Vec<Wired> {
    let mut size = 32 * 1024u32;
    let mut out = Vec::new();
    // The size can grow between two calls.
    for _ in 0..3 {
        // Eight-byte units keep the structures aligned.
        let mut buf = vec![0u64; (size as usize).div_ceil(8)];
        let first = buf.as_mut_ptr() as *mut IP_ADAPTER_ADDRESSES_LH;
        unsafe {
            let r = GetAdaptersAddresses(AF_UNSPEC.0 as u32, GAA_FLAG_INCLUDE_GATEWAYS, None, Some(first), &mut size);
            if r == 111 {
                continue;
            }
            if r != 0 {
                break;
            }
            let mut p = first;
            while !p.is_null() {
                let a = &*p;
                if a.IfType == IF_TYPE_ETHERNET_CSMACD {
                    let mut row = MIB_IF_ROW2 { InterfaceLuid: a.Luid, ..Default::default() };
                    let known = GetIfEntry2(&mut row) == ERROR_SUCCESS;
                    // Bit 0: real hardware.
                    let hardware = row.InterfaceAndOperStatusFlags._bitfield & 1 != 0;
                    out.push(Wired {
                        physical: known && hardware && row.PhysicalMediumType == NdisPhysicalMedium802_3,
                        up: a.OperStatus == IfOperStatusUp,
                        gateway: !a.FirstGatewayAddress.is_null(),
                    });
                }
                p = a.Next;
            }
            break;
        }
    }
    out
}

/// The connected Wi-Fi network, without asking for its details, because those
/// would bring up Windows' location prompt.
fn wifi() -> Option<ConnectionProfile> {
    NetworkInformation::GetConnectionProfiles().ok()?.into_iter().find(|p| {
        p.IsWlanConnectionProfile().unwrap_or(false)
            && p.GetNetworkConnectivityLevel().is_ok_and(|l| l != NetworkConnectivityLevel::None)
    })
}

pub fn metered() -> State {
    let cost = wifi().map(|p| p.GetConnectionCost().and_then(|c| c.NetworkCostType()));
    match cost {
        None => State::unavailable("No Wi-Fi network"),
        Some(Ok(NetworkCostType::Unrestricted)) => State::on_off(false),
        Some(Ok(NetworkCostType::Fixed | NetworkCostType::Variable)) => State::on_off(true),
        Some(_) => State::unavailable("Not available"),
    }
}

pub fn set_metered(on: bool) -> Result<(), String> {
    let profile = wifi().ok_or("No Wi-Fi network")?;
    let read = || -> windows::core::Result<(HSTRING, GUID)> {
        Ok((profile.ProfileName()?, profile.NetworkAdapter()?.NetworkAdapterId()?))
    };
    let (name, adapter) = read().map_err(|_| "Not available")?;
    let cost = if on { WCM_CONNECTION_COST_FIXED } else { WCM_CONNECTION_COST_UNRESTRICTED };
    let data = WCM_CONNECTION_COST_DATA { ConnectionCost: cost.0 as u32, CostSource: WCM_CONNECTION_COST_SOURCE_USER };
    // Looked up when needed: some editions of Windows come without this DLL.
    type Set = unsafe extern "system" fn(*const GUID, PCWSTR, i32, *const c_void, u32, *const c_void) -> u32;
    let set = system_fn("wcmapi.dll", s!("WcmSetProperty")).ok_or("Not available")?;
    let r = unsafe {
        let set: Set = std::mem::transmute(set);
        let property = wcm_intf_property_connection_cost.0;
        let size = size_of_val(&data) as u32;
        set(&adapter, PCWSTR(name.as_ptr()), property, std::ptr::null(), size, &data as *const _ as _)
    };
    match r {
        0 => Ok(()),
        r if r == ERROR_ACCESS_DENIED.0 => Err("Needs admin on this PC".into()),
        _ => Err("Windows refused".into()),
    }
}
