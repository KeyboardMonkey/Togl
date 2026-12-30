//! Wi-Fi and Bluetooth radios.

use crate::logic;
use crate::tiles::{Kind, State};
use windows::Devices::Radios::{Radio, RadioAccessStatus, RadioKind, RadioState};

fn radios(kind: RadioKind) -> Vec<Radio> {
    let list = Radio::GetRadiosAsync().and_then(|r| r.join());
    list.map(|l| l.into_iter().filter(|r| r.Kind() == Ok(kind)).collect()).unwrap_or_default()
}

pub fn read(kind: RadioKind) -> State {
    let states: Vec<RadioState> = radios(kind).iter().filter_map(|r| r.State().ok()).collect();
    if !states.is_empty() && states.iter().all(|s| *s == RadioState::Disabled) {
        return State::unavailable("Switched off by the PC");
    }
    let on: Vec<bool> = states.iter().map(|s| *s == RadioState::On).collect();
    match logic::combine(&on) {
        None => State::unavailable("No adapter"),
        Some(Kind::Mixed) => State::new(Kind::Mixed, "Mixed"),
        Some(k) => State::on_off(k == Kind::On),
    }
}

pub fn set(kind: RadioKind, on: bool) -> Result<(), String> {
    let allowed = Radio::RequestAccessAsync().and_then(|r| r.join());
    if allowed != Ok(RadioAccessStatus::Allowed) {
        return Err("Blocked in Settings".into());
    }
    let wanted = if on { RadioState::On } else { RadioState::Off };
    for r in radios(kind) {
        if r.State() != Ok(wanted) {
            let answer = r.SetStateAsync(wanted).and_then(|r| r.join());
            if answer != Ok(RadioAccessStatus::Allowed) {
                return Err("Windows refused".into());
            }
        }
    }
    Ok(())
}
