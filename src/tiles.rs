//! The tiles: what they are called and what they can show.

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[repr(u8)]
pub enum Tile {
    Hdr = 1,
    Refresh,
    Contrast,
    Dark,
    MuteMic,
    Bluetooth,
    Awake,
    Performance,
    Taskbar,
    Hidden,
    Camera,
    MicDevice,
    SpeakerDevice,
    Currency,
    Wifi,
    Extensions,
    DesktopIcons,
    MouseAccel,
    Animations,
    Shutdown,
    LanWifi,
    Ethernet,
    Tint,
    Metered,
    EnergySaver,
    Dnd,
    Clock,
    Clock2,
    Clock3,
    Language,
    Snip,
    Note,
    RecycleBin,
}

use Tile::*;

/// Every tile, in the order of a fresh start: what most people use most often
/// comes first.
pub const ALL: [Tile; 33] = [
    Hdr,
    Refresh,
    Contrast,
    Dark,
    MuteMic,
    Bluetooth,
    Awake,
    Performance,
    Taskbar,
    Hidden,
    Clock,
    Language,
    Clock2,
    Clock3,
    Snip,
    Note,
    Wifi,
    Dnd,
    Tint,
    Currency,
    Shutdown,
    RecycleBin,
    EnergySaver,
    Camera,
    MicDevice,
    SpeakerDevice,
    Extensions,
    DesktopIcons,
    LanWifi,
    Metered,
    Ethernet,
    MouseAccel,
    Animations,
];

impl Tile {
    /// The name used in the settings file.
    pub fn key(self) -> &'static str {
        match self {
            Hdr => "hdr",
            Refresh => "refresh",
            Contrast => "contrast",
            Dark => "dark",
            MuteMic => "mutemic",
            Bluetooth => "bluetooth",
            Awake => "awake",
            Performance => "performance",
            Taskbar => "taskbar",
            Hidden => "hidden",
            Camera => "camera",
            MicDevice => "micdevice",
            SpeakerDevice => "speakerdevice",
            Currency => "currency",
            Wifi => "wifi",
            Extensions => "extensions",
            DesktopIcons => "desktopicons",
            MouseAccel => "mouseaccel",
            Animations => "animations",
            Shutdown => "shutdown",
            LanWifi => "lanwifi",
            Ethernet => "ethernet",
            Tint => "tint",
            Metered => "metered",
            EnergySaver => "energysaver",
            Dnd => "dnd",
            Clock => "clock",
            Clock2 => "clock2",
            Clock3 => "clock3",
            Language => "language",
            Snip => "snip",
            Note => "note",
            RecycleBin => "recyclebin",
        }
    }

    pub fn from_key(key: &str) -> Option<Tile> {
        ALL.into_iter().find(|t| t.key() == key)
    }

    pub fn from_code(code: u8) -> Option<Tile> {
        ALL.into_iter().find(|t| *t as u8 == code)
    }

    pub fn label(self) -> &'static str {
        match self {
            Hdr => "HDR",
            Refresh => "Refresh rate",
            Contrast => "Contrast theme",
            Dark => "Dark mode",
            MuteMic => "Mute mic",
            Bluetooth => "Bluetooth",
            Awake => "Keep awake",
            Performance => "Best performance",
            Taskbar => "Auto-hide taskbar",
            Hidden => "Hidden files",
            Camera => "Camera",
            MicDevice => "Mic device",
            SpeakerDevice => "Speaker device",
            Currency => "Currency",
            Wifi => "Wi-Fi",
            Extensions => "File extensions",
            DesktopIcons => "Desktop icons",
            MouseAccel => "Mouse accel.",
            Animations => "Animations",
            Shutdown => "Shutdown timer",
            LanWifi => "Wi-Fi off on LAN",
            Ethernet => "Ethernet",
            Tint => "Night tint",
            Metered => "Metered Wi-Fi",
            EnergySaver => "Energy saver",
            Dnd => "Do not disturb",
            Clock => "Clock",
            Clock2 => "Second clock",
            Clock3 => "Third clock",
            Language => "Language",
            Snip => "Screenshot",
            Note => "Quick note",
            RecycleBin => "Recycle Bin",
        }
    }

    /// The words under the icon of a small tile, for tiles that start small.
    pub fn caption(self) -> Option<&'static str> {
        match self {
            Clock2 | Clock3 => Some("Add city"),
            Snip => Some("Screenshot"),
            Note => Some("Note"),
            RecycleBin => Some("Bin"),
            EnergySaver => Some("Saver"),
            _ => None,
        }
    }

    /// Small on a fresh start.
    pub fn starts_small(self) -> bool {
        matches!(self, Clock2 | Clock3 | Snip | Note | RecycleBin | EnergySaver)
    }

    /// The four switches that only the admin helper can carry out.
    pub fn needs_admin(self) -> bool {
        matches!(self, Camera | MicDevice | SpeakerDevice | Ethernet)
    }
}

/// What a tile shows right now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Not read yet.
    Unknown,
    On,
    Off,
    /// Several screens or devices that differ.
    Mixed,
    /// This PC cannot use the tile; the text says why.
    Unavailable,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct State {
    pub kind: Kind,
    pub text: String,
}

impl State {
    pub fn new(kind: Kind, text: impl Into<String>) -> State {
        State { kind, text: text.into() }
    }

    pub fn unknown() -> State {
        State::new(Kind::Unknown, "Checking")
    }

    pub fn unavailable(text: impl Into<String>) -> State {
        State::new(Kind::Unavailable, text)
    }

    pub fn on_off(on: bool) -> State {
        State::named(on, "On", "Off")
    }

    pub fn named(on: bool, yes: &str, no: &str) -> State {
        State::new(if on { Kind::On } else { Kind::Off }, if on { yes } else { no })
    }

    pub fn is_on(&self) -> bool {
        self.kind == Kind::On
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_and_codes_are_unique_and_round_trip() {
        for t in ALL {
            assert_eq!(Tile::from_key(t.key()), Some(t));
            assert_eq!(Tile::from_code(t as u8), Some(t));
            assert_eq!(ALL.iter().filter(|o| o.key() == t.key()).count(), 1);
        }
        assert_eq!(Tile::from_key("nope"), None);
        assert_eq!(Tile::from_code(0), None);
        assert_eq!(Tile::from_code(34), None);
    }

    #[test]
    fn exactly_four_tiles_need_admin() {
        assert_eq!(ALL.iter().filter(|t| t.needs_admin()).count(), 4);
    }
}
