//! Decisions that need no Windows call.

use crate::tiles::{Kind, State};

/// Folds the state of several screens or devices into one.
pub fn combine(states: &[bool]) -> Option<Kind> {
    let on = states.iter().filter(|s| **s).count();
    match (states.len(), on) {
        (0, _) => None,
        (_, 0) => Some(Kind::Off),
        (n, o) if n == o => Some(Kind::On),
        _ => Some(Kind::Mixed),
    }
}

/// One click on a tile: "On" goes off, everything else goes on.
pub fn next(kind: Kind) -> bool {
    kind != Kind::On
}

/// One screen: its rate now, and the rates it offers at this resolution.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Screen {
    pub now: u32,
    pub rates: Vec<u32>,
}

/// Windows reports whole numbers, so 59.94 Hz shows up as 59 and 119.88 as 119.
fn is_60(hz: u32) -> bool {
    matches!(hz, 59 | 60)
}

fn is_120(hz: u32) -> bool {
    matches!(hz, 119 | 120)
}

fn best(rates: &[u32], wanted: fn(u32) -> bool) -> Option<u32> {
    rates.iter().copied().filter(|r| wanted(*r)).max()
}

impl Screen {
    pub fn can_switch(&self) -> bool {
        best(&self.rates, is_60).is_some() && best(&self.rates, is_120).is_some()
    }

    /// The rate to set, or `None` when the screen stays as it is.
    pub fn target(&self, fast: bool) -> Option<u32> {
        if !self.can_switch() {
            return None;
        }
        let wanted = if fast { is_120 } else { is_60 };
        if wanted(self.now) {
            return None;
        }
        best(&self.rates, wanted)
    }
}

pub fn refresh_state(screens: &[Screen]) -> State {
    let usable: Vec<&Screen> = screens.iter().filter(|s| s.can_switch()).collect();
    if screens.is_empty() {
        return State::unavailable("No screen found");
    }
    if usable.is_empty() {
        return State::unavailable("120 Hz not available");
    }
    if usable.iter().any(|s| s.now != usable[0].now) {
        return State::new(Kind::Mixed, "Mixed");
    }
    let hz = usable[0].now;
    State::new(if is_120(hz) { Kind::On } else { Kind::Off }, format!("{hz} Hz"))
}

/// One wired network adapter, as far as "Wi-Fi off on LAN" cares.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Wired {
    /// A real adapter with a cable socket. Hyper-V, WSL, Docker and VPN
    /// adapters are not.
    pub physical: bool,
    pub up: bool,
    pub gateway: bool,
}

pub fn lan_connected(adapters: &[Wired]) -> bool {
    adapters.iter().any(|a| a.physical && a.up && a.gateway)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WifiAction {
    None,
    TurnOff,
    TurnOn,
}

/// What "Wi-Fi off on LAN" does. It turns Wi-Fi back on only when Togl was the
/// one that turned it off.
pub fn lan_rule(enabled: bool, lan: bool, wifi_on: bool, off_by_togl: bool) -> WifiAction {
    match (enabled && lan, wifi_on, off_by_togl) {
        (true, true, _) => WifiAction::TurnOff,
        (false, false, true) => WifiAction::TurnOn,
        _ => WifiAction::None,
    }
}

/// The countdown on the shutdown tile.
pub fn countdown(seconds: u64) -> String {
    if seconds >= 60 {
        format!("In {} min", seconds.div_ceil(60))
    } else {
        format!("In {seconds} s")
    }
}

/// The value of a slider, 0 to 100, for a pointer at `x`.
pub fn slider_value(x: f32, left: f32, width: f32) -> u32 {
    if width <= 0.0 {
        return 0;
    }
    (((x - left) / width).clamp(0.0, 1.0) * 100.0).round() as u32
}

/// Maps a percentage onto a monitor's own brightness range and back.
pub fn to_range(percent: u32, min: u32, max: u32) -> u32 {
    min + ((max.saturating_sub(min)) as u64 * percent.min(100) as u64 + 50) as u32 / 100
}

pub fn from_range(value: u32, min: u32, max: u32) -> u32 {
    if max <= min {
        return 0;
    }
    let v = value.clamp(min, max) - min;
    ((v as u64 * 100 + (max - min) as u64 / 2) / (max - min) as u64) as u32
}

/// A version as one number that grows with it: "1.0.0-test3" is less than
/// "1.0.0", and that is less than "1.0.1".
pub fn version_number(text: &str) -> usize {
    let (main, test) = text.split_once('-').map_or((text, None), |(m, t)| (m, Some(t)));
    let part = |s: &str| s.trim_start_matches(|c: char| !c.is_ascii_digit()).parse::<usize>().unwrap_or(0);
    let mut parts = main.split('.').map(|p| part(p).min(127));
    let mut next = || parts.next().unwrap_or(0);
    let (a, b, c) = (next(), next(), next());
    a << 22 | b << 15 | c << 8 | test.map_or(255, |t| part(t).min(254))
}

/// What is in the Recycle Bin, of all drives together.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Bin {
    pub items: u64,
    pub bytes: u64,
}

impl Bin {
    /// "Empty", "1 item" or "12 items".
    pub fn count(&self) -> String {
        match self.items {
            0 => "Empty".into(),
            1 => "1 item".into(),
            n => format!("{n} items"),
        }
    }

    pub fn text(&self) -> String {
        if self.items == 0 {
            return self.count();
        }
        format!("{}, {}", self.count(), bytes(self.bytes))
    }

    /// Whether something came in since the user was asked.
    pub fn has_more_than(&self, asked: &Bin) -> bool {
        self.items > asked.items || self.bytes > asked.bytes
    }
}

fn bytes(n: u64) -> String {
    let (mut size, mut unit) = (n as f64, "bytes");
    for next in ["KB", "MB", "GB", "TB"] {
        // Rounded, 1023.6 KB would read as 1024 KB.
        if size < 1023.5 {
            break;
        }
        (size, unit) = (size / 1024.0, next);
    }
    if unit != "bytes" && size < 9.95 {
        format!("{size:.1} {unit}")
    } else {
        format!("{size:.0} {unit}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn screen(now: u32, rates: &[u32]) -> Screen {
        Screen { now, rates: rates.to_vec() }
    }

    #[test]
    fn combining() {
        assert_eq!(combine(&[]), None);
        assert_eq!(combine(&[true, true]), Some(Kind::On));
        assert_eq!(combine(&[false]), Some(Kind::Off));
        assert_eq!(combine(&[true, false]), Some(Kind::Mixed));
        assert!(next(Kind::Mixed) && next(Kind::Off) && !next(Kind::On));
    }

    #[test]
    fn refresh_rates() {
        let ntsc = screen(59, &[59, 119]);
        assert_eq!(ntsc.target(true), Some(119));
        assert_eq!(ntsc.target(false), None);
        let fast = screen(144, &[59, 60, 119, 120, 144]);
        assert_eq!(fast.target(true), Some(120));
        assert_eq!(fast.target(false), Some(60));
        let slow = screen(60, &[60]);
        assert_eq!(slow.target(true), None);

        assert_eq!(refresh_state(std::slice::from_ref(&slow)).text, "120 Hz not available");
        assert_eq!(refresh_state(&[slow, screen(120, &[60, 120])]), State::new(Kind::On, "120 Hz"));
        assert_eq!(refresh_state(&[screen(60, &[60, 120]), screen(120, &[60, 120])]).kind, Kind::Mixed);
        assert_eq!(refresh_state(&[fast]), State::new(Kind::Off, "144 Hz"));
        assert_eq!(refresh_state(&[]).kind, Kind::Unavailable);
    }

    #[test]
    fn virtual_adapters_do_not_count_as_a_cable() {
        let hyper_v = Wired { physical: false, up: true, gateway: true };
        let idle = Wired { physical: true, up: true, gateway: false };
        let cable = Wired { physical: true, up: true, gateway: true };
        assert!(!lan_connected(&[hyper_v, idle]));
        assert!(lan_connected(&[hyper_v, cable]));
    }

    #[test]
    fn wifi_comes_back_only_when_togl_turned_it_off() {
        assert_eq!(lan_rule(true, true, true, false), WifiAction::TurnOff);
        assert_eq!(lan_rule(true, true, false, true), WifiAction::None);
        assert_eq!(lan_rule(true, false, false, true), WifiAction::TurnOn);
        assert_eq!(lan_rule(true, false, false, false), WifiAction::None);
        assert_eq!(lan_rule(false, true, false, true), WifiAction::TurnOn);
        assert_eq!(lan_rule(false, true, true, false), WifiAction::None);
    }

    #[test]
    fn versions_have_an_order() {
        let list = ["", "0.9.9", "1.0.0-test3", "1.0.0-test10", "1.0.0", "1.0.1-test1", "1.0.1", "1.2.0", "2.0.0"];
        assert!(list.map(version_number).is_sorted_by(|a, b| a < b));
        assert_eq!(version_number("999.999.999-test999") >> 31, 0);
    }

    #[test]
    fn the_recycle_bin_in_words() {
        let bin = |items, bytes| Bin { items, bytes };
        assert_eq!(bin(0, 0).text(), "Empty");
        assert_eq!(bin(1, 0).text(), "1 item, 0 bytes");
        assert_eq!(bin(12, 1536).text(), "12 items, 1.5 KB");
        assert_eq!(bin(2, 1024 * 1024 - 1).text(), "2 items, 1.0 MB");
        assert_eq!(bin(2, 340 << 20).text(), "2 items, 340 MB");
        assert_eq!(bin(2, 5 << 40).text(), "2 items, 5.0 TB");
        assert!(bin(3, 5).has_more_than(&bin(2, 9)) && bin(2, 9).has_more_than(&bin(2, 5)));
        assert!(!bin(2, 5).has_more_than(&bin(2, 5)) && !bin(0, 0).has_more_than(&bin(2, 5)));
    }

    #[test]
    fn numbers() {
        assert_eq!(countdown(3600), "In 60 min");
        assert_eq!(countdown(61), "In 2 min");
        assert_eq!(countdown(59), "In 59 s");
        assert_eq!(slider_value(50.0, 0.0, 200.0), 25);
        assert_eq!(slider_value(-5.0, 0.0, 200.0), 0);
        assert_eq!(slider_value(1.0, 0.0, 0.0), 0);
        for (min, max) in [(0, 100), (0, 255), (20, 80)] {
            assert_eq!(to_range(0, min, max), min);
            assert_eq!(to_range(100, min, max), max);
            assert_eq!(from_range(to_range(70, min, max), min, max), 70);
        }
        assert_eq!(from_range(5, 0, 0), 0);
    }
}
