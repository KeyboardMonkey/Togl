//! The settings file: `%APPDATA%\Togl\settings.ini`, plain `name=value` lines.

use crate::cities::{self, City};
use crate::layout::{Layout, FIRST_SIZE, SMALLEST};
use std::path::Path;

#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub layout: Layout,
    /// The currency tile may connect to the internet. Off until the user says so.
    pub currency: bool,
    pub amount: String,
    pub from: String,
    pub to: String,
    pub lan_wifi: bool,
    /// Togl turned Wi-Fi off and owes it back.
    pub wifi_owed: bool,
    /// Battery threshold of Energy saver before Togl changed it.
    pub saver_before: Option<u32>,
    /// Power modes before "Best performance", as mains and battery index.
    pub mode_before: Option<(u8, u8)>,
    /// Where the window was: left and top in real pixels.
    pub at: Option<(i32, i32)>,
    /// Its size at 100 % scaling.
    pub size: (f32, f32),
    pub on_top: bool,
    /// The first start is over: "Start with Windows" is set, and from then on
    /// only the user changes it.
    pub set_up: bool,
    /// The user has read what the first start did.
    pub welcomed: bool,
    /// Whether Togl keeps its icon visible: yes once it has told Windows so, no
    /// once the user took that back.
    pub icon_kept: Option<bool>,
    /// The cities of the second and third clock.
    pub city2: Option<&'static City>,
    pub city3: Option<&'static City>,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            layout: Layout::default(),
            currency: false,
            amount: "100".into(),
            from: "EUR".into(),
            to: "USD".into(),
            lan_wifi: false,
            wifi_owed: false,
            saver_before: None,
            mode_before: None,
            at: None,
            size: FIRST_SIZE,
            on_top: false,
            set_up: false,
            welcomed: false,
            icon_kept: None,
            city2: None,
            city3: None,
        }
    }
}

fn pair<T: std::str::FromStr>(v: &str) -> Option<(T, T)> {
    let (a, b) = v.split_once(',')?;
    Some((a.trim().parse().ok()?, b.trim().parse().ok()?))
}

impl Settings {
    /// Reads what it can. A line that makes no sense keeps its default.
    pub fn parse(text: &str) -> Settings {
        let mut s = Settings::default();
        for line in text.lines() {
            let Some((k, v)) = line.split_once('=') else { continue };
            let v = v.trim();
            match k.trim() {
                "layout" => s.layout = Layout::from_text(v),
                "currency" => s.currency = v == "1",
                "amount" if crate::currency::parse_amount(v).is_some() => s.amount = v.into(),
                "from" if crate::currency::known(v) => s.from = v.into(),
                "to" if crate::currency::known(v) => s.to = v.into(),
                "lan_wifi" => s.lan_wifi = v == "1",
                "wifi_owed" => s.wifi_owed = v == "1",
                "saver_before" => s.saver_before = v.parse().ok().filter(|p| *p <= 100),
                "mode_before" => s.mode_before = pair(v).filter(|(a, b): &(u8, u8)| *a < 3 && *b < 3),
                "at" => s.at = pair(v),
                "size" => {
                    let ok =
                        |(w, h): &(f32, f32)| (SMALLEST.0..20_000.0).contains(w) && (SMALLEST.1..20_000.0).contains(h);
                    s.size = pair(v).filter(ok).unwrap_or(FIRST_SIZE);
                }
                "on_top" => s.on_top = v == "1",
                "set_up" => s.set_up = v == "1",
                "welcomed" => s.welcomed = v == "1",
                "city2" => s.city2 = cities::find(v),
                "city3" => s.city3 = cities::find(v),
                "icon_kept" => s.icon_kept = Some(v == "1"),
                _ => {}
            }
        }
        s
    }

    pub fn to_text(&self) -> String {
        let mut t = format!(
            "layout={}\r\ncurrency={}\r\namount={}\r\nfrom={}\r\nto={}\r\nlan_wifi={}\r\nwifi_owed={}\r\n",
            self.layout.to_text(),
            self.currency as u8,
            self.amount,
            self.from,
            self.to,
            self.lan_wifi as u8,
            self.wifi_owed as u8,
        );
        if let Some(v) = self.saver_before {
            t += &format!("saver_before={v}\r\n");
        }
        if let Some((a, b)) = self.mode_before {
            t += &format!("mode_before={a},{b}\r\n");
        }
        if let Some((x, y)) = self.at {
            t += &format!("at={x},{y}\r\n");
        }
        t += &format!(
            "size={:.1},{:.1}\r\non_top={}\r\nset_up={}\r\nwelcomed={}\r\n",
            self.size.0, self.size.1, self.on_top as u8, self.set_up as u8, self.welcomed as u8,
        );
        if let Some(v) = self.icon_kept {
            t += &format!("icon_kept={}\r\n", v as u8);
        }
        for (key, city) in [("city2", self.city2), ("city3", self.city3)] {
            if let Some(c) = city {
                t += &format!("{key}={}\r\n", c.name);
            }
        }
        t
    }
}

/// Writes a file so that a crash leaves either the old or the new content.
pub fn write_atomic(path: &Path, text: &str) -> std::io::Result<()> {
    use std::io::Write;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("tmp");
    let mut f = std::fs::File::create(&tmp)?;
    f.write_all(text.as_bytes())?;
    f.sync_all()?;
    drop(f);
    std::fs::rename(&tmp, path)
}

/// Reads a small text file. A huge or unreadable one counts as empty.
pub fn read_small(path: &Path, limit: u64) -> String {
    match std::fs::metadata(path) {
        Ok(m) if m.is_file() && m.len() <= limit => std::fs::read_to_string(path).unwrap_or_default(),
        _ => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn starts_offline() {
        assert!(!Settings::parse("").currency);
    }

    #[test]
    fn round_trips() {
        let mut s = Settings { currency: true, amount: "12.5".into(), to: "PKR".into(), ..Settings::default() };
        s.layout.move_item(3, 9);
        s.saver_before = Some(20);
        s.mode_before = Some((1, 0));
        s.at = Some((-300, 40));
        s.size = (700.5, 612.0);
        s.on_top = true;
        s.set_up = true;
        s.welcomed = true;
        s.wifi_owed = true;
        s.city2 = cities::find("New York");
        s.city3 = cities::find("Tokyo");
        for kept in [None, Some(true), Some(false)] {
            s.icon_kept = kept;
            assert_eq!(Settings::parse(&s.to_text()), s);
        }
    }

    #[test]
    fn damage_falls_back_to_defaults() {
        let s = Settings::parse(
            "\u{0}\nlayout\namount=abc\nfrom=XXX\nsaver_before=900\nmode_before=7,1\nat=1\nsize=NaN,3\ncity2=Atlantis",
        );
        assert_eq!(s, Settings::default());
        for size in ["5,900", "900,5", "inf,900", "900", "1e9,900"] {
            assert_eq!(Settings::parse(&format!("size={size}")).size, FIRST_SIZE);
        }
    }

    #[test]
    fn atomic_write_replaces() {
        let dir = std::env::temp_dir().join(format!("togl-test-{}", std::process::id()));
        let file = dir.join("settings.ini");
        write_atomic(&file, "a").unwrap();
        write_atomic(&file, "b").unwrap();
        assert_eq!(read_small(&file, 10), "b");
        assert_eq!(read_small(&file, 0), "");
        std::fs::remove_file(&file).unwrap();
        std::fs::remove_dir(&dir).unwrap();
    }
}
