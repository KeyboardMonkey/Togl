//! The one copy of the settings that all threads share, and the files on disk.

use crate::currency::Rates;
use crate::settings::{read_small, write_atomic, Settings};
use std::path::PathBuf;
use std::sync::Mutex;

static SETTINGS: Mutex<Option<Settings>> = Mutex::new(None);

fn folder() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(|d| PathBuf::from(d).join("Togl")).filter(|p| p.is_absolute())
}

fn with<T>(f: impl FnOnce(&mut Settings) -> T) -> T {
    let mut s = SETTINGS.lock().unwrap_or_else(|e| e.into_inner());
    f(s.get_or_insert_with(|| {
        folder().map(|d| Settings::parse(&read_small(&d.join("settings.ini"), 64 * 1024))).unwrap_or_default()
    }))
}

pub fn get<T>(f: impl FnOnce(&Settings) -> T) -> T {
    with(|s| f(s))
}

/// Changes the settings and saves them when something is different.
pub fn change(f: impl FnOnce(&mut Settings)) {
    with(|s| {
        let before = s.clone();
        f(s);
        if *s != before {
            if let Some(d) = folder() {
                let _ = write_atomic(&d.join("settings.ini"), &s.to_text());
            }
        }
    });
}

pub fn rates() -> (Rates, u64) {
    folder().map(|d| Rates::from_text(&read_small(&d.join("rates.txt"), 64 * 1024))).unwrap_or_default()
}

pub fn save_rates(text: &str) {
    if let Some(d) = folder() {
        let _ = write_atomic(&d.join("rates.txt"), text);
    }
}

/// Waits for a file that is being written, and lets nobody start another one.
pub fn finish() {
    std::mem::forget(SETTINGS.lock());
}
