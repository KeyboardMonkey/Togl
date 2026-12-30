//! Togl: one-click switches for Windows that show their live status.
//!
//! The modules at the top hold the logic that needs no Windows call, so they
//! can be tested on any system. Everything that talks to Windows is in `win`.

pub mod cities;
pub mod currency;
pub mod icons;
pub mod layout;
pub mod logic;
pub mod proto;
pub mod settings;
pub mod svg;
pub mod tiles;

#[cfg(windows)]
pub mod win;
