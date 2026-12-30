//! The time here and in other cities, in the format the user chose in Windows.

use super::util::text;
use crate::cities::City;
use std::cell::RefCell;
use std::collections::HashMap;
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{ERROR_SUCCESS, SYSTEMTIME};
use windows::Win32::Globalization::{GetDateFormatEx, GetTimeFormatEx, ENUM_DATE_FORMATS_FLAGS, TIME_FORMAT_FLAGS};
use windows::Win32::System::SystemInformation::{GetLocalTime, GetSystemTime};
use windows::Win32::System::Time::{
    EnumDynamicTimeZoneInformation, GetTimeZoneInformationForYear, SystemTimeToTzSpecificLocalTime,
    DYNAMIC_TIME_ZONE_INFORMATION, TIME_ZONE_INFORMATION,
};

thread_local! {
    /// Zones that were looked up before, because Windows reads all of them from
    /// the registry to find one.
    static ZONES: RefCell<HashMap<&'static str, Option<DYNAMIC_TIME_ZONE_INFORMATION>>> = RefCell::new(HashMap::new());
}

fn find(zone: &str) -> Option<DYNAMIC_TIME_ZONE_INFORMATION> {
    for i in 0..1000 {
        let mut info = DYNAMIC_TIME_ZONE_INFORMATION::default();
        if unsafe { EnumDynamicTimeZoneInformation(i, &mut info) } != ERROR_SUCCESS.0 {
            break;
        }
        if text(&info.TimeZoneKeyName) == zone {
            return Some(info);
        }
    }
    None
}

/// What the clocks in `city` show at the moment `utc`.
pub fn local(city: &'static City, utc: &SYSTEMTIME) -> Option<SYSTEMTIME> {
    let zone = ZONES.with(|z| *z.borrow_mut().entry(city.zone).or_insert_with(|| find(city.zone)))?;
    let (mut year, mut out) = (TIME_ZONE_INFORMATION::default(), SYSTEMTIME::default());
    unsafe {
        // The rules for summer time as they are in this year.
        GetTimeZoneInformationForYear(utc.wYear, Some(&zone), &mut year).ok()?;
        SystemTimeToTzSpecificLocalTime(Some(&year), utc, &mut out).ok()?;
    }
    Some(out)
}

fn time(t: &SYSTEMTIME) -> String {
    let mut buf = [0u16; 40];
    unsafe { GetTimeFormatEx(PCWSTR::null(), TIME_FORMAT_FLAGS(0), Some(t), PCWSTR::null(), Some(&mut buf)) };
    text(&buf)
}

fn date(t: &SYSTEMTIME, format: PCWSTR) -> String {
    let mut buf = [0u16; 80];
    unsafe {
        GetDateFormatEx(PCWSTR::null(), ENUM_DATE_FORMATS_FLAGS(0), Some(t), format, Some(&mut buf), PCWSTR::null())
    };
    text(&buf)
}

/// The time and date of this PC.
pub fn here() -> (String, String) {
    let t = unsafe { GetLocalTime() };
    (time(&t), date(&t, w!("ddd, d MMM")))
}

/// The time in a city and its name, with the weekday when it is not today's.
pub fn there(city: &'static City) -> Option<(String, String)> {
    let (today, t) = unsafe { (GetLocalTime(), local(city, &GetSystemTime())?) };
    let place = if t.wDay == today.wDay { city.name.into() } else { format!("{}, {}", city.name, date(&t, w!("ddd"))) };
    Some((time(&t), place))
}
