//! The keyboard language: which one is active, and the switch to the next one.

use super::util::{reg_keys, reg_string, text, wide};
use crate::tiles::{Kind, State};
use windows::core::{Interface, GUID, PCWSTR};
use windows::Win32::Globalization::{GetLocaleInfoEx, LCIDToLocaleName, LOCALE_SENGLISHLANGUAGENAME};
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER};
use windows::Win32::System::Registry::HKEY_LOCAL_MACHINE;
use windows::Win32::UI::Shell::SHLoadIndirectString;
use windows::Win32::UI::TextServices::*;

fn manager() -> windows::core::Result<ITfInputProcessorProfileMgr> {
    unsafe { CoCreateInstance(&CLSID_TF_InputProcessorProfiles, None, CLSCTX_INPROC_SERVER) }
}

/// The keyboards and input methods the user has added in Windows.
fn profiles(m: &ITfInputProcessorProfileMgr) -> Vec<TF_INPUTPROCESSORPROFILE> {
    let mut out: Vec<TF_INPUTPROCESSORPROFILE> = Vec::new();
    let Ok(list) = (unsafe { m.EnumProfiles(0) }) else { return out };
    loop {
        let mut next = [TF_INPUTPROCESSORPROFILE::default()];
        let mut n = 0;
        if unsafe { list.Next(&mut next, &mut n) }.is_err() || n == 0 {
            return out;
        }
        let p = next[0];
        let keyboard = p.dwProfileType == TF_PROFILETYPE_KEYBOARDLAYOUT || p.catid == GUID_TFCAT_TIP_KEYBOARD;
        let usable = p.dwFlags & TF_IPP_FLAG_ENABLED != 0 && p.dwFlags & TF_IPP_FLAG_SUBSTITUTEDBYINPUTPROCESSOR == 0;
        if keyboard && usable {
            out.push(p);
        }
    }
}

fn same(a: &TF_INPUTPROCESSORPROFILE, b: &TF_INPUTPROCESSORPROFILE) -> bool {
    a.dwProfileType == b.dwProfileType
        && a.langid == b.langid
        && a.hkl == b.hkl
        && a.clsid == b.clsid
        && a.guidProfile == b.guidProfile
}

fn active(m: &ITfInputProcessorProfileMgr) -> Option<TF_INPUTPROCESSORPROFILE> {
    let mut p = TF_INPUTPROCESSORPROFILE::default();
    unsafe { m.GetActiveProfile(&GUID_TFCAT_TIP_KEYBOARD, &mut p).ok()? };
    Some(p)
}

fn language_name(id: u16) -> String {
    let (mut locale, mut name) = ([0u16; 85], [0u16; 120]);
    unsafe {
        LCIDToLocaleName(id as u32, Some(&mut locale), 0);
        GetLocaleInfoEx(PCWSTR(locale.as_ptr()), LOCALE_SENGLISHLANGUAGENAME, Some(&mut name));
    }
    text(&name)
}

/// The name of a keyboard, for example "United States-International".
fn keyboard_name(m: &ITfInputProcessorProfileMgr, p: &TF_INPUTPROCESSORPROFILE) -> Option<String> {
    if p.dwProfileType == TF_PROFILETYPE_INPUTPROCESSOR {
        let all: ITfInputProcessorProfiles = m.cast().ok()?;
        return unsafe { all.GetLanguageProfileDescription(&p.clsid, p.langid, &p.guidProfile) }
            .ok()
            .map(|s| s.to_string());
    }
    const LAYOUTS: &str = r"SYSTEM\CurrentControlSet\Control\Keyboard Layouts";
    // The upper half of the handle is the keyboard: its number, or after an F
    // the number under which the registry lists it as "Layout Id".
    let device = (p.hkl.0 as usize >> 16) as u32 & 0xFFFF;
    let key = if device & 0xF000 == 0xF000 {
        let id = device & 0xFFF;
        reg_keys(HKEY_LOCAL_MACHINE, LAYOUTS).into_iter().find(|k| {
            reg_string(HKEY_LOCAL_MACHINE, &format!(r"{LAYOUTS}\{k}"), "Layout Id")
                .is_some_and(|v| u32::from_str_radix(&v, 16) == Ok(id))
        })?
    } else {
        format!("{device:08x}")
    };
    let path = format!(r"{LAYOUTS}\{key}");
    let shown = reg_string(HKEY_LOCAL_MACHINE, &path, "Layout Display Name").and_then(|s| {
        let mut buf = [0u16; 200];
        unsafe { SHLoadIndirectString(PCWSTR(wide(&s).as_ptr()), &mut buf, None).ok()? };
        Some(text(&buf))
    });
    shown.or_else(|| reg_string(HKEY_LOCAL_MACHINE, &path, "Layout Text"))
}

fn name(m: &ITfInputProcessorProfileMgr, p: &TF_INPUTPROCESSORPROFILE, all: &[TF_INPUTPROCESSORPROFILE]) -> String {
    let language = language_name(p.langid);
    if all.iter().filter(|o| o.langid == p.langid).count() < 2 {
        return language;
    }
    // Two keyboards for one language: only the keyboard tells them apart.
    keyboard_name(m, p).unwrap_or(language)
}

pub fn state() -> State {
    let Ok(m) = manager() else { return State::unavailable("Not available") };
    let all = profiles(&m);
    match active(&m) {
        _ if all.len() < 2 => State::unavailable("Only one installed"),
        Some(p) => State::new(Kind::Off, name(&m, &p, &all)),
        None => State::new(Kind::Off, "Click for the next one"),
    }
}

/// Switches to the next keyboard in Windows' own order, for all programs.
pub fn next() -> Result<(), String> {
    let refused = |_| "Windows refused".to_string();
    let m = manager().map_err(refused)?;
    let all = profiles(&m);
    if all.len() < 2 {
        return Ok(());
    }
    let at = active(&m).and_then(|a| all.iter().position(|p| same(p, &a)));
    let p = all[at.map_or(0, |i| (i + 1) % all.len())];
    let flags = TF_IPPMF_FORSESSION | TF_IPPMF_DONTCARECURRENTINPUTLANGUAGE;
    let none = GUID::zeroed();
    unsafe {
        if p.dwProfileType == TF_PROFILETYPE_KEYBOARDLAYOUT {
            m.ActivateProfile(p.dwProfileType, p.langid, &none, &none, p.hkl, flags)
        } else {
            m.ActivateProfile(p.dwProfileType, p.langid, &p.clsid, &p.guidProfile, Default::default(), flags)
        }
    }
    .map_err(refused)
}
