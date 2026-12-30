//! Line icons on a 24 by 24 grid, drawn as strokes.

use crate::tiles::Tile;

pub const SPEAKER: &str = "M4 9.5v5h3.5L12 18.5v-13L7.5 9.5zM15.5 9a4 4 0 0 1 0 6M18 6.5a8 8 0 0 1 0 11";
pub const SPEAKER_MUTED: &str = "M4 9.5v5h3.5L12 18.5v-13L7.5 9.5zM16 9.5l5 5M21 9.5l-5 5";
pub const MIC: &str = "M12 3a3 3 0 0 1 3 3v5a3 3 0 0 1-6 0V6a3 3 0 0 1 3-3M5.5 11.5a6.5 6.5 0 0 0 13 0M12 18v3";
pub const MIC_MUTED: &str =
    "M12 3a3 3 0 0 1 3 3v5a3 3 0 0 1-6 0V6a3 3 0 0 1 3-3M5.5 11.5a6.5 6.5 0 0 0 13 0M12 18v3M4 4l16 16";
pub const SUN: &str = "M16 12a4 4 0 1 1-8 0a4 4 0 0 1 8 0M12 3v2M12 19v2M3 12h2M19 12h2M5.6 5.6l1.4 1.4M17 17l1.4 1.4M5.6 18.4L7 17M17 7l1.4-1.4";
pub const PIN: &str = "M9 3h6l-1 7 3 3H7l3-3zM12 13v8";
pub const PENCIL: &str = "M4 20l1-4L16 5l3 3L8 19zM14 7l3 3";
pub const CHECK: &str = "M5 12.5l4.5 4.5L19 7.5";
pub const DOWN: &str = "M7 10l5 5 5-5";
pub const UP: &str = "M7 14l5-5 5 5";
pub const SWAP: &str = "M7 4v14M4 15l3 3 3-3M17 20V6M14 9l3-3 3 3";
pub const CLOSE: &str = "M6 6l12 12M18 6L6 18";
pub const RESET: &str = "M5 12a7 7 0 1 0 2.5-5.4M5 4v4h4";
pub const INFO: &str = "M20.5 12a8.5 8.5 0 1 1-17 0a8.5 8.5 0 0 1 17 0M12 11v5M12 8v0.1";
pub const COPYLEFT: &str = "M20.5 12a8.5 8.5 0 1 1-17 0a8.5 8.5 0 0 1 17 0M9.3 9.2a4 4 0 1 1 0 5.6";

/// The corner to pull while tiles are arranged.
pub const GRIP: &str = "M21 9L9 21M21 14l-7 7M21 19l-2 2";

pub const OTHERS: [&str; 16] = [
    SPEAKER,
    SPEAKER_MUTED,
    MIC,
    MIC_MUTED,
    SUN,
    PIN,
    PENCIL,
    CHECK,
    DOWN,
    UP,
    SWAP,
    CLOSE,
    RESET,
    INFO,
    COPYLEFT,
    GRIP,
];

pub fn tile(t: Tile) -> &'static str {
    match t {
        Tile::Hdr => SUN,
        Tile::Refresh => "M20 11a8 8 0 0 0-14.5-3.5M4 13a8 8 0 0 0 14.5 3.5M5 3v5h5M19 21v-5h-5",
        Tile::Contrast => "M20.5 12a8.5 8.5 0 1 1-17 0a8.5 8.5 0 0 1 17 0M12 3.5v17M15 4.5v15M18 6.5v11",
        Tile::Dark => "M19.5 14.5A8 8 0 0 1 9.5 4.5a8 8 0 1 0 10 10z",
        Tile::MuteMic => MIC_MUTED,
        Tile::Bluetooth => "M7 7.5l10 9-5 4.5V3l5 4.5-10 9",
        Tile::Awake => "M5 9h12v5a5 5 0 0 1-5 5h-2a5 5 0 0 1-5-5zM17 10h1.5a2.5 2.5 0 0 1 0 5H17M9 3v3M13 3v3",
        Tile::Performance => "M4 17a8.5 8.5 0 1 1 16 0M12 15l4-5",
        Tile::Taskbar => "M5 4.5h14a2 2 0 0 1 2 2v11a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-11a2 2 0 0 1 2-2M3 15.5h18M12 7v5M10 10l2 2 2-2",
        Tile::Hidden => "M2.5 12C5 7.5 8.3 5.5 12 5.5C15.7 5.5 19 7.5 21.5 12C19 16.5 15.7 18.5 12 18.5C8.3 18.5 5 16.5 2.5 12zM14.8 12a2.8 2.8 0 1 1-5.6 0a2.8 2.8 0 0 1 5.6 0",
        Tile::Camera => "M5 6.5h8.5a2 2 0 0 1 2 2v7a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-7a2 2 0 0 1 2-2M15.5 10.5l5.5-3v9l-5.5-3",
        Tile::MicDevice => MIC,
        Tile::SpeakerDevice => SPEAKER,
        Tile::Currency => "M20.5 12a8.5 8.5 0 1 1-17 0a8.5 8.5 0 0 1 17 0M15.5 9a4.2 4.2 0 1 0 0 6M7 11h6M7 13.3h5",
        Tile::Wifi => "M3.5 9.5a12.5 12.5 0 0 1 17 0M6.5 13a8 8 0 0 1 11 0M9.5 16.3a3.7 3.7 0 0 1 5 0M12 19.2v0.1",
        Tile::Extensions => "M7 3h7l4 4v14H7zM14 3v4h4M10 16.5h5",
        Tile::DesktopIcons => "M5 4h14a2 2 0 0 1 2 2v9a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2M9 20.5h6M7 8h2M7 12h2M12 8h2",
        Tile::MouseAccel => "M12 3a5 5 0 0 1 5 5v8a5 5 0 0 1-10 0V8a5 5 0 0 1 5-5M12 7v3",
        Tile::Animations => "M20.5 12a5.5 5.5 0 1 1-11 0a5.5 5.5 0 0 1 11 0M3 8h5M2.5 12H7M3 16h5",
        Tile::Shutdown => "M19.5 13a7.5 7.5 0 1 1-15 0a7.5 7.5 0 0 1 15 0M12 9v4l2.5 2M9.5 2.5h5",
        Tile::LanWifi => "M3.5 7.5a12.5 12.5 0 0 1 17 0M7 11a7.5 7.5 0 0 1 10 0M12 14v3M7 21v-4h10v4",
        Tile::Ethernet => "M5 5h14v10h-3v3h-2v2h-4v-2H8v-3H5zM9 5v4M12 5v4M15 5v4",
        Tile::Tint => "M16 14.5a4 4 0 1 0-8 0M12 4v3M4.5 14.5h1M18.5 14.5h1M6.5 8l1.2 1.2M17.5 8l-1.2 1.2M3 18.5h18",
        Tile::Metered => "M4 18V8M9.3 18v-6M14.7 18v-9M20 18V5",
        Tile::EnergySaver => "M4 8h13v9H4zM17 11h3v3h-3M7 14.5c0-3 2-4 6-4c0 3-2 4.5-4.5 4.5",
        Tile::Clock | Tile::Clock2 | Tile::Clock3 => "M20.5 12a8.5 8.5 0 1 1-17 0a8.5 8.5 0 0 1 17 0M12 7v5l3.5 2",
        Tile::Language => "M20.5 12a8.5 8.5 0 1 1-17 0a8.5 8.5 0 0 1 17 0M3.5 12h17M12 3.5C9.3 6 8.3 9 8.3 12C8.3 15 9.3 18 12 20.5C14.7 18 15.7 15 15.7 12C15.7 9 14.7 6 12 3.5",
        Tile::Snip => "M4 8V6a2 2 0 0 1 2-2h2M16 4h2a2 2 0 0 1 2 2v2M20 16v2a2 2 0 0 1-2 2h-2M8 20H6a2 2 0 0 1-2-2v-2M12 9v6M9 12h6",
        Tile::RecycleBin => "M4.5 7h15M9.5 7V4.5h5V7M6.5 7l1 12.5h9l1-12.5M10.3 10.5v5.5M13.7 10.5v5.5",
        Tile::Note => "M6 4h12a2 2 0 0 1 2 2v8l-6 6H6a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2M20 14h-4a2 2 0 0 0-2 2v4M8 9h8M8 13h4",
        Tile::Dnd => "M20.5 12a8.5 8.5 0 1 1-17 0a8.5 8.5 0 0 1 17 0M8 12h8",
    }
}
