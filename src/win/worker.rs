//! Reading and switching happens here, away from the window.
//!
//! Each group of switches has its own thread, so a slow monitor or a hanging
//! Explorer holds up nothing else. Results travel back through a queue.

use super::util::Com;
use super::{audio, brightness, devices, display, helper, net, power, radio, rates, shell, store, system};
use crate::currency::Rates;
use crate::logic::{self, WifiAction};
use crate::proto::Request;
use crate::tiles::{Kind, State, Tile};
use std::cell::Cell;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicIsize, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Mutex;
use windows::Devices::Radios::RadioKind;
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_APP};

pub const WM_EVENTS: u32 = WM_APP + 1;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Group {
    Screen,
    Shell,
    Radio,
    Sound,
    Light,
    Device,
    Dnd,
    Bin,
    Web,
}

use Group::*;

const GROUPS: [Group; 9] = [Screen, Shell, Radio, Sound, Light, Device, Dnd, Bin, Web];

#[derive(Clone, PartialEq)]
pub enum Cmd {
    Poll,
    Set(Tile, bool),
    /// The user has read the question and said yes.
    SetConfirmed(Tile, bool),
    Volume(String, u32),
    Mute(String, bool),
    Brightness(Vec<(String, u32)>),
    Lan,
    Unlock,
    Rates,
}

pub enum Event {
    State(Tile, State),
    /// A switch is finished; the text says why it failed.
    Done(Tile, Option<String>),
    Confirm(Tile, String),
    Sound(Vec<audio::Endpoint>),
    Light(Vec<brightness::Level>),
    Unlocked(Option<String>),
    Rates(Rates, Option<String>),
}

static QUEUE: Mutex<VecDeque<Event>> = Mutex::new(VecDeque::new());
static WINDOW: AtomicIsize = AtomicIsize::new(0);

fn tell(e: Event) {
    if let Ok(mut q) = QUEUE.lock() {
        q.push_back(e);
    }
    let hwnd = HWND(WINDOW.load(Ordering::Relaxed) as _);
    unsafe {
        let _ = PostMessageW(Some(hwnd), WM_EVENTS, WPARAM(0), LPARAM(0));
    }
}

pub fn events() -> Vec<Event> {
    QUEUE.lock().map(|mut q| q.drain(..).collect()).unwrap_or_default()
}

pub struct Workers {
    to: Vec<Sender<Cmd>>,
}

impl Workers {
    pub fn start(hwnd: HWND) -> Workers {
        WINDOW.store(hwnd.0 as isize, Ordering::Relaxed);
        let to = GROUPS
            .into_iter()
            .map(|group| {
                let (tx, rx) = channel();
                std::thread::spawn(move || run(group, rx));
                tx
            })
            .collect();
        Workers { to }
    }

    fn send(&self, group: Group, cmd: Cmd) {
        let _ = self.to[group as usize].send(cmd);
    }

    pub fn cmd(&self, cmd: Cmd) {
        let group = match &cmd {
            Cmd::Set(tile, _) | Cmd::SetConfirmed(tile, _) => match group_of(*tile) {
                Some(g) => g,
                None => return,
            },
            Cmd::Volume(..) | Cmd::Mute(..) => Sound,
            Cmd::Brightness(_) => Light,
            Cmd::Lan => Radio,
            Cmd::Unlock => Device,
            Cmd::Rates => Web,
            Cmd::Poll => return,
        };
        self.send(group, cmd);
    }

    /// Asks for fresh states. The slow groups are asked less often.
    pub fn poll(&self, all: bool) {
        for g in GROUPS {
            if g != Web && (all || !matches!(g, Light | Device | Dnd | Bin)) {
                self.send(g, Cmd::Poll);
            }
        }
    }
}

fn group_of(tile: Tile) -> Option<Group> {
    use Tile::*;
    Some(match tile {
        Hdr | Refresh | Contrast | Dark | MouseAccel | Animations | Performance | EnergySaver => Screen,
        Taskbar | Hidden | Extensions | DesktopIcons => Shell,
        Bluetooth | Wifi | Metered => Radio,
        MuteMic => Sound,
        Camera | MicDevice | SpeakerDevice | Ethernet => Device,
        Tile::Dnd => Group::Dnd,
        RecycleBin => Bin,
        // These live in the window's own thread.
        Awake | Shutdown | Tint | LanWifi | Currency => return None,
        Clock | Clock2 | Clock3 | Language | Snip | Tile::Note => return None,
    })
}

fn run(group: Group, rx: Receiver<Cmd>) {
    let _com = Com::new();
    while let Ok(first) = rx.recv() {
        let mut todo = vec![first];
        todo.extend(rx.try_iter());
        let mut read = false;
        for cmd in squeeze(todo) {
            read |= !matches!(cmd, Cmd::Rates | Cmd::Volume(..) | Cmd::Brightness(_));
            act(cmd);
        }
        if read {
            poll(group);
        }
    }
}

/// Drops commands that a later one makes pointless. While a bar is dragged,
/// only its last position counts.
fn squeeze(todo: Vec<Cmd>) -> Vec<Cmd> {
    let same = |a: &Cmd, b: &Cmd| match (a, b) {
        (Cmd::Volume(x, _), Cmd::Volume(y, _)) => x == y,
        (Cmd::Brightness(x), Cmd::Brightness(y)) => x.iter().map(|p| &p.0).eq(y.iter().map(|p| &p.0)),
        (Cmd::Poll, Cmd::Poll) | (Cmd::Lan, Cmd::Lan) | (Cmd::Rates, Cmd::Rates) => true,
        _ => false,
    };
    (0..todo.len()).filter(|&i| !todo[i + 1..].iter().any(|b| same(&todo[i], b))).map(|i| todo[i].clone()).collect()
}

fn read(tile: Tile) -> State {
    match tile {
        Tile::Hdr => display::hdr(),
        Tile::Refresh => display::refresh(),
        Tile::Contrast => system::contrast(),
        Tile::Dark => system::dark(),
        Tile::MouseAccel => system::mouse(),
        Tile::Animations => system::animations(),
        Tile::Performance => power::performance(),
        Tile::EnergySaver => power::saver(),
        Tile::Taskbar => shell::taskbar(),
        Tile::Hidden => shell::hidden(),
        Tile::Extensions => shell::extensions(),
        Tile::DesktopIcons => shell::icons(),
        Tile::Bluetooth => radio::read(RadioKind::Bluetooth),
        Tile::Wifi => radio::read(RadioKind::WiFi),
        Tile::Metered => net::metered(),
        Tile::MuteMic => audio::mics(),
        Tile::Camera | Tile::MicDevice | Tile::SpeakerDevice | Tile::Ethernet => devices::state(tile),
        Tile::Dnd => system::dnd(),
        Tile::RecycleBin => match shell::bin() {
            Some(bin) => State::new(Kind::Off, bin.text()),
            None => State::unavailable("Not available"),
        },
        _ => State::unknown(),
    }
}

fn poll(group: Group) {
    for tile in crate::tiles::ALL.into_iter().filter(|t| group_of(*t) == Some(group)) {
        tell(Event::State(tile, read(tile)));
    }
    match group {
        Sound => tell(Event::Sound(audio::endpoints())),
        Light => tell(Event::Light(brightness::levels())),
        _ => {}
    }
}

fn act(cmd: Cmd) {
    match cmd {
        Cmd::Poll => {}
        Cmd::Set(Tile::RecycleBin, _) => ask_bin(),
        Cmd::SetConfirmed(Tile::RecycleBin, _) => empty_bin(),
        Cmd::Set(tile, on) => {
            if let Some(warning) = warning(tile, on) {
                return tell(Event::Confirm(tile, warning));
            }
            tell(Event::Done(tile, set(tile, on).err()));
        }
        Cmd::SetConfirmed(tile, on) => tell(Event::Done(tile, set(tile, on).err())),
        Cmd::Volume(id, v) => audio::set_volume(&id, v),
        Cmd::Mute(id, m) => audio::set_mute(&id, m),
        Cmd::Brightness(list) => brightness::set(&list),
        Cmd::Lan => lan(),
        Cmd::Unlock => tell(Event::Unlocked(helper::unlock().err())),
        Cmd::Rates => load_rates(),
    }
}

fn set(tile: Tile, on: bool) -> Result<(), String> {
    match tile {
        Tile::Hdr => display::set_hdr(on),
        Tile::Refresh => display::set_refresh(on),
        Tile::Contrast => system::set_contrast(on),
        Tile::Dark => system::set_dark(on),
        Tile::MouseAccel => system::set_mouse(on),
        Tile::Animations => system::set_animations(on),
        Tile::Performance => {
            let keep = power::set_performance(on, store::get(|s| s.mode_before))?;
            store::change(|s| s.mode_before = keep);
            Ok(())
        }
        Tile::EnergySaver => {
            let keep = power::set_saver(on, store::get(|s| s.saver_before))?;
            store::change(|s| s.saver_before = keep);
            Ok(())
        }
        Tile::Taskbar => shell::set_taskbar(on),
        Tile::Hidden => shell::set_hidden(on),
        Tile::Extensions => shell::set_extensions(on),
        Tile::DesktopIcons => shell::set_icons(on),
        Tile::Bluetooth => radio::set(RadioKind::Bluetooth, on),
        Tile::Wifi => {
            // From here on the state of Wi-Fi is the user's own choice.
            store::change(|s| s.wifi_owed = false);
            radio::set(RadioKind::WiFi, on)
        }
        Tile::Metered => net::set_metered(on),
        Tile::MuteMic => audio::set_mics(on),
        Tile::Camera | Tile::MicDevice | Tile::SpeakerDevice | Tile::Ethernet => {
            helper::send(Request { tile, on })?.message().map_or(Ok(()), |m| Err(m.into()))
        }
        Tile::Dnd => system::set_dnd(on),
        _ => Ok(()),
    }
}

thread_local! {
    /// What the question about the Recycle Bin named. Without it, nothing is
    /// ever emptied.
    static ASKED: Cell<Option<logic::Bin>> = const { Cell::new(None) };
}

fn ask_bin() {
    ASKED.set(None);
    match shell::bin() {
        None => tell(Event::Done(Tile::RecycleBin, Some("Not available".into()))),
        Some(bin) if bin.items == 0 => tell(Event::Done(Tile::RecycleBin, Some("Already empty".into()))),
        Some(bin) => {
            ASKED.set(Some(bin));
            let text = format!(
                "Empty the Recycle Bin?\n\n{}, on all drives together. They will be gone for good.",
                bin.text()
            );
            tell(Event::Confirm(Tile::RecycleBin, text));
        }
    }
}

fn empty_bin() {
    let Some(asked) = ASKED.take() else { return ask_bin() };
    // Something came in while the question was open: the answer was not about it.
    if shell::bin().is_none_or(|now| now.has_more_than(&asked)) {
        return ask_bin();
    }
    tell(Event::Done(Tile::RecycleBin, shell::empty_bin().err()));
}

/// Text to show before a device goes off that is more than its tile says.
fn warning(tile: Tile, on: bool) -> Option<String> {
    if on || !tile.needs_admin() {
        return None;
    }
    let shared: Vec<String> = devices::devices(tile)
        .into_iter()
        .filter_map(|d| d.also.filter(|_| d.on).map(|also| format!("\"{}\" also runs {also}.", d.name)))
        .collect();
    if shared.is_empty() {
        return None;
    }
    Some(format!("{}\n\nSwitch it off anyway? The same tile switches it back on.", shared.join("\n")))
}

/// Applies "Wi-Fi off on LAN" to the network as it is now.
fn lan() {
    let wifi = radio::read(RadioKind::WiFi);
    if !matches!(wifi.kind, Kind::On | Kind::Off | Kind::Mixed) {
        return;
    }
    let wifi_on = wifi.kind != Kind::Off;
    let cable = logic::lan_connected(&net::wired());
    let (enabled, owed) = store::get(|s| (s.lan_wifi, s.wifi_owed));
    match logic::lan_rule(enabled, cable, wifi_on, owed) {
        WifiAction::TurnOff => {
            // Written first, so a crash cannot leave Wi-Fi off for good.
            store::change(|s| s.wifi_owed = true);
            if let Err(e) = radio::set(RadioKind::WiFi, false) {
                store::change(|s| s.wifi_owed = owed);
                tell(Event::Done(Tile::LanWifi, Some(e)));
            }
        }
        WifiAction::TurnOn => {
            if radio::set(RadioKind::WiFi, true).is_ok() {
                store::change(|s| s.wifi_owed = false);
            }
        }
        WifiAction::None if wifi_on && owed => store::change(|s| s.wifi_owed = false),
        WifiAction::None => {}
    }
}

/// Turns Wi-Fi back on when Togl closes and still owes it.
pub fn give_wifi_back() {
    if !store::get(|s| s.wifi_owed) {
        return;
    }
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        let _com = Com::new();
        if radio::set(RadioKind::WiFi, true).is_ok() {
            store::change(|s| s.wifi_owed = false);
        }
        let _ = tx.send(());
    });
    let _ = rx.recv_timeout(std::time::Duration::from_secs(4));
}

fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

const DAY: u64 = 24 * 60 * 60;

fn load_rates() {
    // The tile may have been switched off since the command was sent.
    if !store::get(|s| s.currency) {
        return;
    }
    let (saved, fetched) = store::rates();
    let age = now().checked_sub(fetched);
    if !saved.list.is_empty() && age.is_some_and(|a| a < DAY) {
        return tell(Event::Rates(saved, None));
    }
    match rates::fetch() {
        Ok(fresh) => {
            store::save_rates(&fresh.to_text(now()));
            tell(Event::Rates(fresh, None));
        }
        Err(_) => tell(Event::Rates(saved, Some("No connection".into()))),
    }
}
