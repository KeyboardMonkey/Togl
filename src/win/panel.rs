//! The panel: what is where, how it is drawn, and what a click does.

use super::gfx::{Align, Canvas, Color, Font, Gfx, Palette, Rect};
use super::worker::{Cmd, Event, Workers};
use super::{
    audio::Endpoint,
    brightness::{self, Level},
    clock, helper, language, power, store, system,
};
use crate::currency::{self, Rates};
use crate::icons;
use crate::layout::{Grid, Item, Layout, Placed, FOOTER, GAP, PAD, TOP};
use crate::logic;
use crate::tiles::{Kind, State, Tile};
use std::collections::HashMap;
use windows::Win32::Foundation::HWND;
use windows::Win32::System::SystemInformation::GetTickCount64;

const HEADER: f32 = 48.0;
const BAR_H: f32 = 34.0;
const SUB_H: f32 = 44.0;
/// Heights of the converter and of the question before it.
const MONEY_H: f32 = 104.0;
const ASK_H: f32 = 120.0;
/// Room for the version in the line about Togl, longer for a test version.
const VERSION_W: f32 = if env!("CARGO_PKG_VERSION").len() > 6 { 74.0 } else { 38.0 };
const SITE: &str = "https://ishaqzafar.com";
const HOME: &str = "https://togl.bukhari.dev";
const HOUR: u64 = 60 * 60 * 1000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bar {
    /// All screens together, or one of them.
    Light(Option<usize>),
    /// The main output, or one device.
    Sound(Option<usize>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hit {
    Reset,
    Edit,
    Pin,
    Close,
    Mute(Option<usize>),
    Bar(Bar),
    Expand(Section),
    Tile(usize),
    Handle(usize),
    Unlock,
    CurrencyYes,
    CurrencyNo,
    /// The line about the first start.
    Fine,
    Undo,
    About,
    Author,
    Source,
    Home,
    Amount,
    From,
    Swap,
    To,
    Dot(usize),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Section {
    Light,
    Sound,
}

/// Things that can run a message loop of their own, or send messages to the
/// window. They happen after the panel is done with its own data.
#[derive(Clone, Debug, PartialEq)]
pub enum Effect {
    Hide,
    /// The pin was switched.
    OnTop,
    PickCurrency {
        from: bool,
    },
    Confirm(Tile, String),
    ConfirmReset,
    PickCity(Tile),
    NextLanguage,
    Snip,
    Note,
    Open(&'static str),
    /// Takes back what the first start set.
    UndoFirstStart,
}

#[derive(Clone, Copy, PartialEq)]
enum Drag {
    None,
    Bar(Bar),
    /// Mouse is down on a tile in edit mode.
    Press {
        index: usize,
        x: f32,
        y: f32,
    },
    /// The tile follows the pointer; `dx`, `dy` is where it was grabbed.
    Tile {
        index: usize,
        dx: f32,
        dy: f32,
    },
    Handle {
        index: usize,
        x: f32,
        moved: bool,
    },
}

struct Timer {
    ends: u64,
    /// Windows' own 60-second notice is running.
    final_minute: bool,
}

pub struct Panel {
    pub hwnd: HWND,
    pub workers: Workers,
    /// Real pixels for one unit of the drawing.
    pub scale: f32,
    pub visible: bool,
    /// The window's size at 100 % scaling, and the scaling of its screen.
    size: (f32, f32),
    dpi: f32,
    grid: Grid,
    pub effects: Vec<Effect>,
    gfx: Option<Gfx>,
    colors: Palette,
    states: HashMap<Tile, State>,
    notes: HashMap<Tile, (String, u64)>,
    pending: HashMap<Tile, u64>,
    levels: Vec<Level>,
    sounds: Vec<Endpoint>,
    page: usize,
    edit: bool,
    open: Option<Section>,
    focus: Option<Hit>,
    keyboard: bool,
    hover: Option<Hit>,
    drag: Drag,
    pressed: Option<Hit>,
    pointer: (f32, f32),
    edge_since: Option<u64>,
    bar_used: u64,
    unlocked: bool,
    unlocking: bool,
    asking: bool,
    about: bool,
    rates: Rates,
    rates_note: Option<String>,
    rates_tried: Option<u64>,
    awake: bool,
    tint: bool,
    language: State,
    timer: Option<Timer>,
    hits: Vec<(Hit, Rect)>,
}

fn now() -> u64 {
    unsafe { GetTickCount64() }
}

impl Panel {
    pub fn new(hwnd: HWND) -> windows::core::Result<Panel> {
        let (layout, size) = store::get(|s| (s.layout.clone(), s.size));
        let mut p = Panel {
            hwnd,
            workers: Workers::start(hwnd),
            scale: 1.0,
            visible: false,
            size,
            dpi: 1.0,
            grid: Grid::fit(size.0, size.1, &layout, false),
            effects: Vec::new(),
            gfx: Some(Gfx::new()?),
            colors: Palette::current(),
            states: HashMap::new(),
            notes: HashMap::new(),
            pending: HashMap::new(),
            levels: Vec::new(),
            sounds: Vec::new(),
            page: 0,
            edit: false,
            open: None,
            focus: None,
            keyboard: false,
            hover: None,
            drag: Drag::None,
            pressed: None,
            pointer: (-1.0, -1.0),
            edge_since: None,
            bar_used: 0,
            unlocked: false,
            unlocking: false,
            asking: false,
            about: false,
            rates: Rates::default(),
            rates_note: None,
            rates_tried: None,
            awake: false,
            tint: false,
            language: State::unknown(),
            timer: None,
            hits: Vec::new(),
        };
        p.arrange();
        Ok(p)
    }

    /// The window has a new size, in real pixels.
    pub fn resized(&mut self, w: i32, h: i32, dpi: f32) {
        self.size = (w as f32 / dpi, h as f32 / dpi);
        self.dpi = dpi;
        self.refresh();
    }

    pub fn size(&self) -> (f32, f32) {
        self.size
    }

    /// Whether this place moves the window when it is dragged.
    pub fn is_empty_at(&self, x: f32, y: f32) -> bool {
        self.hit(x, y).is_none()
    }

    /// Whether a running clock is on the page that is shown.
    pub fn shows_time(&self) -> bool {
        self.visible && self.on_page().iter().any(|(p, _)| self.face(p.tile).is_some())
    }

    pub fn over_link(&self) -> bool {
        matches!(self.hover, Some(Hit::Author | Hit::Source | Hit::Home))
    }

    pub fn arranging(&self) -> bool {
        self.edit
    }

    pub fn dark(&self) -> bool {
        self.colors.dark
    }

    // ------------------------------------------------------------ arranging

    fn layout(&self) -> Layout {
        store::get(|s| s.layout.clone())
    }

    /// The converter, or the question before it, needs room.
    fn card(&self) -> bool {
        self.asking || store::get(|s| s.currency)
    }

    fn placed(&self) -> Vec<Placed> {
        self.layout().place(&self.grid, self.card())
    }

    fn pages(&self) -> usize {
        self.placed().last().map_or(1, |p| p.page + 1)
    }

    fn inner(&self) -> f32 {
        self.grid.w - 2.0 * PAD
    }

    fn tile_rect(&self, p: &Placed) -> Rect {
        let g = &self.grid;
        Rect::new(
            PAD + p.col as f32 * (g.col_w + GAP),
            self.grid_top() + p.row as f32 * (g.tile_h + GAP),
            g.col_w * p.span as f32 + GAP * (p.span - 1) as f32,
            g.tile_h,
        )
    }

    /// The tiles on this page. An open list of screens or sound devices takes
    /// the place of the lower ones.
    fn on_page(&self) -> Vec<(Placed, Rect)> {
        let end = self.grid.h - FOOTER + 0.5;
        let here = self.placed().into_iter().filter(|p| p.page == self.page);
        here.map(|p| (p, self.tile_rect(&p))).filter(|(_, r)| r.y + r.h <= end).collect()
    }

    fn grid_top(&self) -> f32 {
        TOP + self.sub_height()
    }

    fn sub_height(&self) -> f32 {
        let n = match self.open {
            Some(Section::Light) => self.levels.len(),
            Some(Section::Sound) => self.sounds.len(),
            None => return 0.0,
        };
        n as f32 * SUB_H + 6.0
    }

    /// Works out where everything is. Must run after every change.
    fn arrange(&mut self) {
        let layout = self.layout();
        self.grid = Grid::fit(self.size.0, self.size.1, &layout, self.card());
        let needed = self.grid_top() + FOOTER;
        if self.open.is_some() && needed > self.grid.h {
            // Too many devices for this window: everything shrinks for now.
            let k = needed / self.grid.h;
            self.grid = Grid { zoom: self.grid.zoom / k, w: self.grid.w * k, h: needed, ..self.grid };
        }
        self.scale = self.dpi * self.grid.zoom;
        let placed = self.placed();
        if self.asking {
            // The question stays with its tile, also when the tile moves on.
            self.page = placed.iter().find(|p| p.tile == Tile::Currency).map_or(0, |p| p.page);
        }
        let pages = placed.last().map_or(1, |p| p.page + 1);
        self.page = self.page.min(pages - 1);
        let (width, inner) = (self.grid.w, self.inner());
        let mut hits: Vec<(Hit, Rect)> = Vec::new();
        let mut x = width - PAD - 26.0;
        for hit in [Hit::Close, Hit::Pin, Hit::Edit, Hit::Reset] {
            if hit != Hit::Reset || self.edit {
                hits.push((hit, Rect::new(x, 11.0, 28.0, 28.0)));
                x -= 32.0;
            }
        }
        hits.reverse();

        let mut y = HEADER;
        for section in [Section::Light, Section::Sound] {
            let (main, count) = match section {
                Section::Light => (Bar::Light(None), self.levels.len()),
                Section::Sound => (Bar::Sound(None), self.sounds.len()),
            };
            if section == Section::Sound && self.volume(Bar::Sound(None)).is_some() {
                hits.push((Hit::Mute(None), Rect::new(PAD - 5.0, y + 3.0, 28.0, 28.0)));
            }
            if self.volume(main).is_some() {
                hits.push((Hit::Bar(main), Rect::new(PAD + 28.0, y, inner - 28.0 - 58.0, BAR_H)));
            }
            if count > 0 {
                hits.push((Hit::Expand(section), Rect::new(width - PAD - 23.0, y + 3.0, 28.0, 28.0)));
            }
            y += BAR_H;
            if self.open == Some(section) {
                y += 6.0;
                for i in 0..count {
                    let bar = match section {
                        Section::Light => Bar::Light(Some(i)),
                        Section::Sound => Bar::Sound(Some(i)),
                    };
                    if section == Section::Sound {
                        hits.push((Hit::Mute(Some(i)), Rect::new(PAD + 9.0, y + 17.0, 26.0, 26.0)));
                    }
                    hits.push((Hit::Bar(bar), Rect::new(PAD + 42.0, y + 17.0, inner - 42.0 - 58.0, 26.0)));
                    y += SUB_H;
                }
            }
        }

        let tiles = self.on_page();
        for (p, r) in &tiles {
            if self.edit {
                // Listed first, so the handle wins over the tile under it.
                hits.push((Hit::Handle(p.index), Rect::new(r.x + r.w - 11.0, r.y + 10.0, 19.0, r.h - 20.0)));
            }
            hits.push((Hit::Tile(p.index), *r));
        }
        let money = tiles.iter().any(|(p, _)| p.tile == Tile::Currency) && self.card() && !self.edit;
        if money && self.open.is_none() {
            let below = tiles.iter().map(|(_, r)| r.y + r.h).fold(0.0, f32::max);
            let r = Rect::new(PAD, below + GAP, self.card_width(), 0.0);
            if self.asking {
                let by = r.y + ASK_H - 38.0;
                hits.push((Hit::CurrencyYes, Rect::new(r.x + r.w - 92.0, by, 80.0, 28.0)));
                hits.push((Hit::CurrencyNo, Rect::new(r.x + r.w - 180.0, by, 80.0, 28.0)));
            } else {
                let cy = r.y + 12.0;
                hits.push((Hit::Amount, Rect::new(r.x + 12.0, cy, 128.0, 30.0)));
                hits.push((Hit::From, Rect::new(r.x + 148.0, cy, 76.0, 30.0)));
                hits.push((Hit::Swap, Rect::new(r.x + 229.0, cy, 30.0, 30.0)));
                hits.push((Hit::To, Rect::new(r.x + 264.0, cy, 84.0, 30.0)));
            }
        }
        self.arrange_footer(&mut hits, pages, tiles.iter().any(|(p, _)| p.tile.needs_admin()));
        self.hits = hits;
    }

    fn card_width(&self) -> f32 {
        self.inner().min(420.0)
    }

    /// The last line: the page dots, or the line about the first start, or who
    /// made Togl.
    fn arrange_footer(&self, hits: &mut Vec<(Hit, Rect)>, pages: usize, admin: bool) {
        let right = self.grid.w - PAD;
        let y = self.grid.h - 39.0;
        if !store::get(|s| s.welcomed) {
            hits.push((Hit::Undo, Rect::new(right - 122.0, y, 58.0, 28.0)));
            hits.push((Hit::Fine, Rect::new(right - 58.0, y, 58.0, 28.0)));
            return;
        }
        hits.push((Hit::About, Rect::new(PAD - 5.0, y, 28.0, 28.0)));
        if self.about {
            let mut x = PAD + 32.0 + VERSION_W;
            for (hit, w) in [(Hit::Author, 84.0), (Hit::Source, 30.0), (Hit::Home, 108.0)] {
                hits.push((hit, Rect::new(x, y, w, 28.0)));
                x += w + 4.0;
            }
            return;
        }
        let half = pages as f32 * 10.0;
        let mut middle = self.grid.w / 2.0;
        if admin && !self.unlocked && !self.edit {
            hits.push((Hit::Unlock, Rect::new(right - 128.0, y, 128.0, 28.0)));
            middle = middle.min(right - 128.0 - 8.0 - half);
        }
        if pages > 1 {
            for i in 0..pages {
                hits.push((Hit::Dot(i), Rect::new(middle - half + i as f32 * 20.0, y + 4.0, 20.0, 20.0)));
            }
        }
    }

    fn refresh(&mut self) {
        self.arrange();
        self.repaint();
    }

    pub fn repaint(&self) {
        if self.visible {
            unsafe {
                let _ = windows::Win32::Graphics::Gdi::InvalidateRect(Some(self.hwnd), None, false);
            }
        }
    }

    fn hit(&self, x: f32, y: f32) -> Option<Hit> {
        self.hits.iter().find(|(_, r)| r.has(x, y)).map(|h| h.0)
    }

    fn rect(&self, hit: Hit) -> Option<Rect> {
        self.hits.iter().find(|h| h.0 == hit).map(|h| h.1)
    }

    fn item(&self, index: usize) -> Option<Item> {
        store::get(|s| s.layout.items.get(index).copied())
    }

    // --------------------------------------------------------------- states

    fn state(&self, tile: Tile) -> State {
        match tile {
            Tile::Awake => State::on_off(self.awake),
            Tile::Tint => State::on_off(self.tint),
            Tile::LanWifi => {
                let (on, owed) = store::get(|s| (s.lan_wifi, s.wifi_owed));
                State::named(on, if owed { "On, Wi-Fi is off" } else { "On" }, "Off")
            }
            Tile::Currency => State::named(store::get(|s| s.currency), "On", "Off, uses internet"),
            Tile::Shutdown => match &self.timer {
                Some(t) => State::new(Kind::On, logic::countdown(t.ends.saturating_sub(now()).div_ceil(1000))),
                None => State::on_off(false),
            },
            Tile::Clock | Tile::Clock2 | Tile::Clock3 => State::new(Kind::Off, "Click to pick a city"),
            Tile::Language => self.language.clone(),
            Tile::Snip => State::new(Kind::Off, "Select an area"),
            Tile::Note => State::new(Kind::Off, "Opens Sticky Notes"),
            t if t.needs_admin() && !self.unlocked => {
                State::unavailable(if self.unlocking { "Waiting for admin" } else { "Needs admin" })
            }
            t => self.states.get(&t).cloned().unwrap_or_else(State::unknown),
        }
    }

    /// What a clock shows: the time, and the city or the date.
    fn face(&self, tile: Tile) -> Option<(String, String)> {
        match tile {
            Tile::Clock => Some(clock::here()),
            Tile::Clock2 => clock::there(store::get(|s| s.city2)?),
            Tile::Clock3 => clock::there(store::get(|s| s.city3)?),
            _ => None,
        }
    }

    /// The second line of a tile.
    fn line(&self, tile: Tile) -> String {
        if self.pending.contains_key(&tile) {
            return "Working\u{2026}".into();
        }
        match self.notes.get(&tile) {
            Some((note, _)) => note.clone(),
            None => self.state(tile).text,
        }
    }

    fn note(&mut self, tile: Tile, text: impl Into<String>) {
        self.notes.insert(tile, (text.into(), now() + 5000));
    }

    fn sound(&self, which: Option<usize>) -> Option<&Endpoint> {
        match which {
            None => self.sounds.iter().find(|s| s.main),
            Some(i) => self.sounds.get(i),
        }
    }

    fn volume(&self, bar: Bar) -> Option<u32> {
        match bar {
            Bar::Light(None) if self.levels.is_empty() => None,
            Bar::Light(None) => {
                let sum: u32 = self.levels.iter().map(|l| l.percent).sum();
                Some((sum as f32 / self.levels.len() as f32).round() as u32)
            }
            Bar::Light(Some(i)) => self.levels.get(i).map(|l| l.percent),
            Bar::Sound(which) => self.sound(which).map(|s| s.volume),
        }
    }

    fn set_bar(&mut self, bar: Bar, percent: u32) {
        let percent = percent.min(100);
        if self.volume(bar) == Some(percent) {
            return;
        }
        self.bar_used = now();
        match bar {
            Bar::Light(which) => {
                let mut list = Vec::new();
                for (i, l) in self.levels.iter_mut().enumerate() {
                    if which.is_none_or(|w| w == i) {
                        l.percent = percent;
                        list.push((l.id.clone(), percent));
                    }
                }
                self.workers.cmd(Cmd::Brightness(list));
            }
            Bar::Sound(which) => {
                let main = which.is_none();
                let Some(s) =
                    self.sounds.iter_mut().enumerate().find(|(i, s)| if main { s.main } else { Some(*i) == which })
                else {
                    return;
                };
                s.1.volume = percent;
                self.workers.cmd(Cmd::Volume(s.1.id.clone(), percent));
            }
        }
        self.repaint();
    }

    fn drag_bar(&mut self, bar: Bar, x: f32) {
        if let Some(r) = self.rect(Hit::Bar(bar)) {
            self.set_bar(bar, logic::slider_value(x, r.x + 8.0, r.w - 16.0));
        }
    }

    pub fn events(&mut self, events: Vec<Event>) {
        for e in events {
            match e {
                Event::State(tile, state) => {
                    self.states.insert(tile, state);
                }
                Event::Done(tile, error) => {
                    self.pending.remove(&tile);
                    if let Some(e) = error {
                        self.note(tile, e);
                    }
                    self.unlocked = helper::unlocked();
                }
                Event::Confirm(tile, text) => self.effects.push(Effect::Confirm(tile, text)),
                // Values that arrive while a bar moves are already old.
                Event::Sound(list) if !self.bar_moving() => self.sounds = list,
                Event::Light(list) if !self.bar_moving() => self.levels = list,
                Event::Sound(_) | Event::Light(_) => {}
                Event::Unlocked(error) => {
                    self.unlocking = false;
                    self.unlocked = error.is_none();
                    if let Some(e) = error {
                        for t in crate::tiles::ALL.into_iter().filter(|t| t.needs_admin()) {
                            self.note(t, e.clone());
                        }
                    }
                }
                Event::Rates(rates, note) => {
                    self.rates = rates;
                    self.rates_note = note;
                }
            }
        }
        if self.open == Some(Section::Light) && self.levels.is_empty()
            || self.open == Some(Section::Sound) && self.sounds.is_empty()
        {
            self.open = None;
        }
        self.refresh();
    }

    fn bar_moving(&self) -> bool {
        matches!(self.drag, Drag::Bar(_)) || now().saturating_sub(self.bar_used) < 1000
    }

    pub fn colors_changed(&mut self) {
        self.colors = Palette::current();
        self.repaint();
    }

    pub fn shown(&mut self) {
        self.visible = true;
        self.colors = Palette::current();
        self.pointer = (-1.0, -1.0);
        self.hover = None;
        brightness::ask_again();
        self.workers.poll(true);
        self.language = language::state();
        self.ask_rates();
        self.refresh();
    }

    pub fn hidden(&mut self) {
        self.visible = false;
        self.edit = false;
        self.asking = false;
        self.about = false;
        self.open = None;
        self.drag = Drag::None;
        self.focus = None;
        self.keyboard = false;
        self.arrange();
    }

    fn ask_rates(&mut self) {
        // After a failed call Togl waits ten minutes before it tries again.
        let due = self.rates_tried.is_none_or(|t| now() - t > 10 * 60 * 1000);
        if due && store::get(|s| s.currency) {
            self.rates_tried = Some(now());
            self.workers.cmd(Cmd::Rates);
        }
    }

    /// Runs every 1.5 seconds while the panel is visible.
    /// Takes the night tint off before Togl ends.
    pub fn stop_tint(&mut self) {
        if std::mem::take(&mut self.tint) {
            let _ = system::set_tint(false);
        }
    }

    pub fn tick(&mut self, count: u32) {
        let t = now();
        self.notes.retain(|_, n| n.1 > t);
        self.pending.retain(|tile, since| tile.needs_admin() || t - *since < 20_000);
        self.workers.poll(count.is_multiple_of(4));
        self.language = language::state();
        // The helper ends by itself after a while without a request.
        self.unlocked = self.unlocked && helper::unlocked();
        self.ask_rates();
        self.repaint();
    }

    // ------------------------------------------------------------- switching

    fn toggle(&mut self, tile: Tile) {
        if self.pending.contains_key(&tile) {
            return;
        }
        self.notes.remove(&tile);
        match tile {
            Tile::Awake => {
                self.awake = !self.awake;
                power::keep_awake(self.awake);
            }
            Tile::Tint => match system::set_tint(!self.tint) {
                Ok(()) => self.tint = !self.tint,
                Err(e) => self.note(tile, e),
            },
            Tile::LanWifi => {
                store::change(|s| s.lan_wifi = !s.lan_wifi);
                self.workers.cmd(Cmd::Lan);
            }
            Tile::Currency => {
                if store::get(|s| s.currency) {
                    store::change(|s| s.currency = false);
                    self.rates_tried = None;
                } else {
                    self.asking = !self.asking;
                }
            }
            Tile::Shutdown => match self.timer.take() {
                Some(t) if t.final_minute => {
                    power::cancel_shutdown();
                }
                Some(_) => {}
                // The notice of an earlier Togl, which ended before the PC did.
                None if power::cancel_shutdown() => self.note(tile, "Shutdown cancelled"),
                None => self.timer = Some(Timer { ends: now() + HOUR, final_minute: false }),
            },
            // Windows' own clock has the alarms and timers.
            Tile::Clock => self.effects.push(Effect::Open("ms-clock:")),
            Tile::Clock2 | Tile::Clock3 => self.effects.push(Effect::PickCity(tile)),
            Tile::Language => self.effects.push(Effect::NextLanguage),
            Tile::Snip => self.effects.push(Effect::Snip),
            Tile::Note => self.effects.push(Effect::Note),
            t if t.needs_admin() && !self.unlocked => self.unlock(),
            t => {
                let kind = self.state(t).kind;
                if !matches!(kind, Kind::Unknown | Kind::Unavailable) {
                    self.pending.insert(t, now());
                    self.workers.cmd(Cmd::Set(t, logic::next(kind)));
                }
            }
        }
        self.refresh();
    }

    fn unlock(&mut self) {
        if !self.unlocking {
            self.unlocking = true;
            self.workers.cmd(Cmd::Unlock);
        }
    }

    pub fn confirmed(&mut self, tile: Tile, yes: bool) {
        if yes {
            self.workers.cmd(Cmd::SetConfirmed(tile, false));
        } else {
            self.pending.remove(&tile);
        }
        self.repaint();
    }

    pub fn timer_running(&self) -> bool {
        self.timer.is_some()
    }

    /// Runs every second while the shutdown timer counts.
    pub fn second(&mut self) {
        let Some(t) = &mut self.timer else { return };
        let left = t.ends as i64 - now() as i64;
        if left < -120_000 {
            // The PC slept through the end. Shutting down now would be a
            // surprise, so the timer is over.
            self.timer = None;
            self.note(Tile::Shutdown, "Ended during sleep");
        } else if left <= 60_000 && !t.final_minute {
            t.final_minute = true;
            t.ends = now() + 60_000;
            if let Err(e) = power::shut_down() {
                self.timer = None;
                self.note(Tile::Shutdown, e);
            }
        }
        self.repaint();
    }

    pub fn stop_timer(&mut self) {
        if self.timer.take().is_some_and(|t| t.final_minute) {
            power::cancel_shutdown();
        }
    }

    pub fn reset_layout(&mut self) {
        store::change(|s| s.layout = Layout::default());
        self.page = 0;
        self.refresh();
    }

    pub fn picked(&mut self, from: bool, code: &str) {
        store::change(|s| if from { s.from = code.into() } else { s.to = code.into() });
        self.repaint();
    }

    pub fn picked_city(&mut self, tile: Tile, city: Option<&'static crate::cities::City>) {
        store::change(|s| *(if tile == Tile::Clock2 { &mut s.city2 } else { &mut s.city3 }) = city);
        self.repaint();
    }

    /// Something outside the panel is done; an error shows on its tile.
    pub fn finished(&mut self, tile: Tile, result: Result<(), String>) {
        if tile == Tile::Language {
            self.language = language::state();
        }
        if let Err(e) = result {
            self.note(tile, e);
        }
        self.repaint();
    }

    fn set_page(&mut self, page: usize) {
        let page = page.min(self.pages() - 1);
        if page != self.page {
            self.page = page;
            self.about = false;
            self.asking = false;
            if matches!(self.focus, Some(Hit::Tile(_) | Hit::Dot(_) | Hit::Handle(_))) {
                self.focus = None;
            }
            self.hover = None;
        }
        self.refresh();
    }

    fn activate(&mut self, hit: Hit) {
        // The line about Togl covers the page dots, so it goes with the next click.
        self.about &= matches!(hit, Hit::About | Hit::Author | Hit::Source | Hit::Home);
        match hit {
            Hit::Edit => {
                self.edit = !self.edit;
                self.asking = false;
            }
            Hit::Reset => self.effects.push(Effect::ConfirmReset),
            Hit::Pin => {
                store::change(|s| s.on_top = !s.on_top);
                self.effects.push(Effect::OnTop);
            }
            Hit::Close => self.effects.push(Effect::Hide),
            Hit::Mute(which) => {
                if let Some(s) = self.sound(which) {
                    let (id, muted) = (s.id.clone(), !s.muted);
                    self.sounds.iter_mut().filter(|s| s.id == id).for_each(|s| s.muted = muted);
                    self.workers.cmd(Cmd::Mute(id, muted));
                }
            }
            Hit::Bar(_) | Hit::Amount => {}
            Hit::Expand(section) => self.open = if self.open == Some(section) { None } else { Some(section) },
            Hit::Tile(index) => {
                if let Some(item) = self.item(index) {
                    if self.edit {
                        // Reached with the keyboard: Enter changes the size.
                        store::change(|s| s.layout.set_wide(index, !item.wide));
                    } else {
                        return self.toggle(item.tile);
                    }
                }
            }
            Hit::Handle(_) => {}
            Hit::Unlock => self.unlock(),
            Hit::CurrencyYes => {
                self.asking = false;
                store::change(|s| s.currency = true);
                self.rates_tried = None;
                self.ask_rates();
            }
            Hit::CurrencyNo => self.asking = false,
            Hit::Fine => store::change(|s| s.welcomed = true),
            Hit::Undo => {
                store::change(|s| s.welcomed = true);
                self.effects.push(Effect::UndoFirstStart);
            }
            Hit::About => self.about = !self.about,
            Hit::Author => self.effects.push(Effect::Open(SITE)),
            Hit::Source => self.effects.push(Effect::Open(env!("CARGO_PKG_REPOSITORY"))),
            Hit::Home => self.effects.push(Effect::Open(HOME)),
            Hit::From => self.effects.push(Effect::PickCurrency { from: true }),
            Hit::To => self.effects.push(Effect::PickCurrency { from: false }),
            Hit::Swap => store::change(|s| std::mem::swap(&mut s.from, &mut s.to)),
            Hit::Dot(i) => return self.set_page(i),
        }
        self.refresh();
    }

    // ---------------------------------------------------------------- mouse

    /// Returns true when the panel wants to follow the mouse outside its edges.
    pub fn mouse_down(&mut self, x: f32, y: f32) -> bool {
        self.pointer = (x, y);
        self.keyboard = false;
        let hit = self.hit(x, y);
        self.pressed = hit;
        self.focus = hit.filter(|h| *h == Hit::Amount);
        match hit {
            Some(Hit::Bar(bar)) => {
                self.drag = Drag::Bar(bar);
                self.drag_bar(bar, x);
            }
            Some(Hit::Handle(index)) => self.drag = Drag::Handle { index, x, moved: false },
            Some(Hit::Tile(index)) if self.edit => self.drag = Drag::Press { index, x, y },
            _ => {}
        }
        self.repaint();
        self.drag != Drag::None
    }

    pub fn mouse_move(&mut self, x: f32, y: f32) {
        self.pointer = (x, y);
        match self.drag {
            Drag::None => {
                let hover = self.hit(x, y);
                if hover != self.hover {
                    self.hover = hover;
                    self.repaint();
                }
            }
            Drag::Bar(bar) => self.drag_bar(bar, x),
            Drag::Press { index, x: x0, y: y0 } => {
                if (x - x0).abs() + (y - y0).abs() > 5.0 {
                    if let Some(r) = self.rect(Hit::Tile(index)) {
                        self.drag = Drag::Tile { index, dx: x0 - r.x, dy: y0 - r.y };
                        self.repaint();
                    }
                }
            }
            Drag::Tile { index, dx, dy } => {
                self.edge_since =
                    if (18.0..self.grid.w - 18.0).contains(&x) { None } else { self.edge_since.or(Some(now())) };
                self.drop_at(index, dx, dy);
                self.repaint();
            }
            Drag::Handle { index, x: x0, .. } => {
                let Some(item) = self.item(index) else { return };
                if (x - x0).abs() > self.grid.col_w * 0.3 && item.wide != (x > x0) {
                    store::change(|s| s.layout.set_wide(index, x > x0));
                    self.drag = Drag::Handle { index, x, moved: true };
                    self.refresh();
                }
            }
        }
    }

    /// Moves the dragged tile to the cell under the pointer. The others make
    /// room at once.
    fn drop_at(&mut self, index: usize, dx: f32, dy: f32) {
        let (x, y) = self.pointer;
        let cell = |v: f32, size: f32, max: usize| ((v.max(0.0) / (size + GAP)) as usize).min(max - 1);
        let row = cell(y - self.grid_top(), self.grid.tile_h, self.grid.rows);
        let col = cell(x - PAD, self.grid.col_w, self.grid.cols);
        let placed = self.placed();
        let own = placed.iter().find(|p| p.index == index);
        if own.is_some_and(|p| p.page == self.page && p.row == row && (p.col..p.col + p.span).contains(&col)) {
            return;
        }
        let to = self.layout().index_at(&placed, self.page, row, col);
        if to != index {
            store::change(|s| s.layout.move_item(index, to));
            self.drag = Drag::Tile { index: to, dx, dy };
            self.refresh();
        }
    }

    /// Runs a few times a second while a tile is dragged: holding it at the
    /// edge turns the page.
    pub fn edge(&mut self) {
        let Drag::Tile { index, dx, dy } = self.drag else { return };
        if self.edge_since.is_some_and(|t| now().saturating_sub(t) > 550) {
            let page = if self.pointer.0 < self.grid.w / 2.0 { self.page.checked_sub(1) } else { Some(self.page + 1) };
            if let Some(page) = page.filter(|p| *p < self.pages()) {
                // The next page takes a little longer, to give time to let go.
                self.edge_since = Some(now() + 450);
                self.set_page(page);
                self.drop_at(index, dx, dy);
            }
        }
    }

    pub fn mouse_up(&mut self, x: f32, y: f32) {
        let pressed = self.pressed.take();
        self.edge_since = None;
        let drag = std::mem::replace(&mut self.drag, Drag::None);
        match drag {
            Drag::None => {
                if let Some(hit) = self.hit(x, y).filter(|h| Some(*h) == pressed) {
                    self.activate(hit);
                }
            }
            Drag::Handle { index, moved: false, .. } => {
                if let Some(item) = self.item(index) {
                    store::change(|s| s.layout.set_wide(index, !item.wide));
                }
            }
            _ => {}
        }
        self.refresh();
    }

    pub fn mouse_left(&mut self) {
        if self.drag == Drag::None {
            self.hover = None;
            self.repaint();
        }
    }

    pub fn drag_lost(&mut self) {
        self.drag = Drag::None;
        self.edge_since = None;
        self.refresh();
    }

    pub fn dragging_tile(&self) -> bool {
        matches!(self.drag, Drag::Press { .. } | Drag::Tile { .. })
    }

    pub fn wheel(&mut self, x: f32, y: f32, up: bool) {
        // The rows count as a whole, so the wheel also works on their icons.
        let bar = self.hits.iter().find(|(h, r)| matches!(h, Hit::Bar(_)) && y >= r.y && y < r.y + r.h).map(|h| h.0);
        match bar {
            Some(Hit::Bar(bar)) if (0.0..self.grid.w).contains(&x) => self.step(bar, if up { 4 } else { -4 }),
            _ if up => self.set_page(self.page.saturating_sub(1)),
            _ => self.set_page(self.page + 1),
        }
    }

    fn step(&mut self, bar: Bar, by: i32) {
        if let Some(v) = self.volume(bar) {
            self.set_bar(bar, (v as i32 + by).clamp(0, 100) as u32);
        }
    }

    // ------------------------------------------------------------- keyboard

    pub fn typed(&mut self, c: char) {
        if self.focus == Some(Hit::Amount) {
            store::change(|s| currency::type_amount(&mut s.amount, c));
            self.repaint();
        }
    }

    pub fn tab(&mut self, back: bool) {
        let order: Vec<Hit> = self.hits.iter().map(|h| h.0).filter(|h| !matches!(h, Hit::Handle(_))).collect();
        let at = self.focus.and_then(|f| order.iter().position(|h| *h == f));
        let n = order.len();
        let next = match (at, back) {
            (None, false) => 0,
            (None, true) => n - 1,
            (Some(i), false) => (i + 1) % n,
            (Some(i), true) => (i + n - 1) % n,
        };
        self.focus = order.get(next).copied();
        self.keyboard = true;
        self.repaint();
    }

    pub fn enter(&mut self) {
        if let Some(hit) = self.focus {
            self.keyboard = true;
            self.activate(hit);
        }
    }

    pub fn arrow(&mut self, right: bool, shift: bool) {
        let by = if right { 1 } else { -1 };
        match self.focus {
            Some(Hit::Bar(bar)) => self.step(bar, 2 * by),
            Some(Hit::Tile(index)) if self.edit && shift => {
                let to = index.saturating_add_signed(by as isize);
                if to != index && self.item(to).is_some() {
                    store::change(|s| s.layout.move_item(index, to));
                    self.focus = Some(Hit::Tile(to));
                    let page = self.placed().iter().find(|p| p.index == to).map_or(0, |p| p.page);
                    self.page = page;
                    self.refresh();
                }
            }
            _ => self.set_page(self.page.saturating_add_signed(by as isize)),
        }
    }

    pub fn escape(&mut self) {
        if self.edit || self.asking || self.about {
            self.edit = false;
            self.asking = false;
            self.about = false;
            self.refresh();
        } else {
            self.effects.push(Effect::Hide);
        }
    }

    // -------------------------------------------------------------- drawing

    pub fn paint(&mut self, width: u32, height: u32) {
        // The drawing code reads the panel, so the canvas is taken out first.
        let Some(mut gfx) = self.gfx.take() else { return };
        gfx.paint(self.hwnd, width, height, self.scale, |c| self.draw(c));
        self.gfx = Some(gfx);
    }

    fn draw(&self, c: &mut Canvas) {
        let k = self.colors;
        c.clear(k.back);
        self.draw_header(c);
        let mut y = HEADER;
        self.draw_bar(c, Bar::Light(None), PAD, y, BAR_H);
        y += BAR_H;
        y = self.draw_sub(c, Section::Light, y);
        self.draw_bar(c, Bar::Sound(None), PAD, y, BAR_H);
        y += BAR_H;
        self.draw_sub(c, Section::Sound, y);
        self.draw_tiles(c);
        self.draw_footer(c);
        if self.edit {
            c.icon(icons::GRIP, self.grid.w - 20.0, self.grid.h - 20.0, 18.0, k.text);
        }
        if self.keyboard {
            if let Some(r) = self.focus.and_then(|f| self.rect(f)) {
                c.outline(r.grow(3.0), 9.0, 2.0, k.text);
            }
        }
        if let Drag::Tile { index, dx, dy } = self.drag {
            if let Some(item) = self.item(index) {
                let w = if item.wide { 2.0 * self.grid.col_w + GAP } else { self.grid.col_w };
                let r = Rect::new(self.pointer.0 - dx, self.pointer.1 - dy, w, self.grid.tile_h);
                for i in 1..5 {
                    let i = i as f32;
                    c.fill(Rect { y: r.y + 3.0, ..r }.grow(i), 8.0 + i, super::gfx::rgba(0, 0.09));
                }
                self.draw_tile(c, item, r, false);
            }
        }
    }

    fn draw_header(&self, c: &mut Canvas) {
        let k = self.colors;
        logo(c, PAD + 1.0, 14.0, 22.0);
        // Small tiles have no text, so their name appears here.
        let named = match self.hover.or(self.focus) {
            Some(Hit::Tile(i)) if self.drag == Drag::None => {
                self.item(i).filter(|t| !t.wide || self.notes.contains_key(&t.tile)).map(|t| t.tile)
            }
            _ => None,
        };
        let title = match named {
            Some(t) => match self.face(t) {
                Some((time, place)) => format!("{place}: {time}"),
                None => format!("{}: {}", t.label(), self.line(t)),
            },
            None => self.hint().unwrap_or(if self.edit { "Drag to move, pull to resize" } else { "Togl" }).into(),
        };
        let left = self.hits.iter().filter(|h| h.1.y < HEADER - 10.0).map(|h| h.1.x).fold(self.grid.w, f32::min);
        let font = if title != "Togl" { Font::Strong } else { Font::Title };
        c.text(&title, font, Align::Left, Rect::new(PAD + 32.0, 11.0, left - PAD - 38.0, 28.0), k.text);
        for (hit, icon) in [
            (Hit::Reset, icons::RESET),
            (Hit::Edit, if self.edit { icons::CHECK } else { icons::PENCIL }),
            (Hit::Pin, icons::PIN),
            (Hit::Close, icons::CLOSE),
        ] {
            let Some(r) = self.rect(hit) else { continue };
            let active = hit == Hit::Pin && store::get(|s| s.on_top) || hit == Hit::Edit && self.edit;
            if active {
                c.fill(r, 6.0, k.on);
            } else if self.hover == Some(hit) {
                c.fill(r, 6.0, k.hover);
            }
            c.icon(icon, r.x + 5.0, r.y + 5.0, 18.0, if active { k.on_text } else { k.soft });
        }
    }

    /// What a button without a text does.
    fn hint(&self) -> Option<&'static str> {
        Some(match self.hover.or(self.focus)? {
            Hit::Edit if self.edit => "Done",
            Hit::Edit => "Arrange the tiles",
            Hit::Reset => "Back to the first order",
            Hit::Pin => "Keep on top",
            Hit::Close => "Close to the clock",
            Hit::About => "About Togl",
            Hit::Source => "Source code on GitHub",
            _ => return None,
        })
    }

    fn draw_bar(&self, c: &mut Canvas, bar: Bar, x: f32, y: f32, h: f32) {
        let k = self.colors;
        let muted = matches!(bar, Bar::Sound(w) if self.sound(w).is_some_and(|s| s.muted));
        let mic = matches!(bar, Bar::Sound(w) if self.sound(w).is_some_and(|s| s.mic));
        let icon = match (bar, mic, muted) {
            (Bar::Light(_), ..) => icons::SUN,
            (_, false, false) => icons::SPEAKER,
            (_, false, true) => icons::SPEAKER_MUTED,
            (_, true, false) => icons::MIC,
            (_, true, true) => icons::MIC_MUTED,
        };
        if let Bar::Sound(w) = bar {
            if self.hover == Some(Hit::Mute(w)) {
                c.fill(Rect::new(x - 5.0, y + h / 2.0 - 14.0, 28.0, 28.0), 6.0, k.hover);
            }
        }
        c.icon(icon, x, y + h / 2.0 - 9.0, 18.0, k.text);
        let Some(value) = self.volume(bar) else {
            let why = if matches!(bar, Bar::Light(_)) {
                "No access. Is DDC/CI on in the screen's menu?"
            } else {
                "No playback device"
            };
            c.text(why, Font::Text, Align::Left, Rect::new(x + 28.0, y, self.inner() - 28.0, h), k.soft);
            return;
        };
        let Some(r) = self.rect(Hit::Bar(bar)) else { return };
        let mid = y + h / 2.0;
        let track = Rect::new(r.x, mid - 4.0, r.w, 8.0);
        let knob = track.x + 8.0 + (track.w - 16.0) * value as f32 / 100.0;
        c.fill(track, 4.0, k.track);
        let strong = if muted { k.track } else { k.on };
        c.fill(Rect { w: knob - track.x, ..track }, 4.0, strong);
        c.dot(knob, mid + 1.0, 9.0, super::gfx::rgba(0, 0.18));
        c.dot(knob, mid, 8.0, k.knob);
        c.dot(knob, mid, 5.0, if muted { k.soft } else { k.on });
        c.text(&value.to_string(), Font::Text, Align::Right, Rect::new(r.x + r.w + 4.0, y, 28.0, h), k.text);
        let section = match bar {
            Bar::Light(None) => Section::Light,
            Bar::Sound(None) => Section::Sound,
            _ => return,
        };
        if let Some(r) = self.rect(Hit::Expand(section)) {
            if self.hover == Some(Hit::Expand(section)) {
                c.fill(r, 6.0, k.hover);
            }
            let arrow = if self.open == Some(section) { icons::UP } else { icons::DOWN };
            c.icon(arrow, r.x + 5.0, r.y + 5.0, 18.0, k.text);
        }
    }

    fn draw_sub(&self, c: &mut Canvas, section: Section, top: f32) -> f32 {
        if self.open != Some(section) {
            return top;
        }
        let k = self.colors;
        let names: Vec<String> = match section {
            Section::Light => self.levels.iter().map(|l| l.name.clone()).collect(),
            Section::Sound => {
                self.sounds.iter().map(|s| if s.main { format!("{}, main", s.name) } else { s.name.clone() }).collect()
            }
        };
        let mut y = top + 6.0;
        c.fill(Rect::new(PAD, y, 2.0, names.len() as f32 * SUB_H), 1.0, k.on);
        for (i, name) in names.iter().enumerate() {
            c.text(name, Font::Text, Align::Left, Rect::new(PAD + 14.0, y, self.inner() - 20.0, 17.0), k.soft);
            let bar = if section == Section::Light { Bar::Light(Some(i)) } else { Bar::Sound(Some(i)) };
            self.draw_bar(c, bar, PAD + 14.0, y + 17.0, 26.0);
            y += SUB_H;
        }
        y
    }

    fn draw_tiles(&self, c: &mut Canvas) {
        let k = self.colors;
        let layout = self.layout();
        let dragged = if let Drag::Tile { index, .. } = self.drag { Some(index) } else { None };
        for (p, r) in self.on_page() {
            if dragged == Some(p.index) {
                c.dashed(r, 8.0, k.soft);
                continue;
            }
            self.draw_tile(c, layout.items[p.index], r, self.hover == Some(Hit::Tile(p.index)));
            if self.edit {
                let h = Rect::new(r.x + r.w - 5.0, r.y + r.h / 2.0 - 10.0, 9.0, 20.0);
                c.fill(h, 4.5, k.knob);
                c.fill(h.grow(-1.5), 3.0, k.button);
            }
        }
        self.draw_currency(c);
    }

    fn draw_footer(&self, c: &mut Canvas) {
        let k = self.colors;
        if let Some(b) = self.rect(Hit::Undo) {
            let text = if !store::get(|s| s.set_up) {
                "Put Togl in a folder on this PC, and it will start with Windows."
            } else if !super::shell::starts_with_windows() {
                "Togl does not start with Windows. Right-click its icon to change that."
            } else if store::get(|s| s.icon_kept) == Some(false) {
                "Togl starts with Windows."
            } else if super::util::build() >= 22000 {
                "Togl starts with Windows, and its icon stays visible next to the clock."
            } else {
                "Togl starts with Windows. Drag its icon out from behind the small arrow to keep it visible."
            };
            c.text(text, Font::Para, Align::Left, Rect::new(PAD, b.y - 4.0, b.x - PAD - 10.0, 36.0), k.text);
            self.button(c, Hit::Undo, "Undo", false);
            self.button(c, Hit::Fine, "OK", true);
        }
        if let Some(r) = self.rect(Hit::About) {
            if self.about || self.hover == Some(Hit::About) {
                c.fill(r, 6.0, k.hover);
            }
            c.icon(icons::INFO, r.x + 6.0, r.y + 6.0, 16.0, k.soft);
        }
        if let Some(r) = self.rect(Hit::Author) {
            let place = Rect::new(PAD + 30.0, r.y, VERSION_W - 2.0, r.h);
            c.text(env!("CARGO_PKG_VERSION"), Font::Text, Align::Left, place, k.soft);
        }
        for (hit, text) in [(Hit::Author, "Syed Bokhari"), (Hit::Home, "togl.bukhari.dev")] {
            let Some(r) = self.rect(hit) else { continue };
            let strong = self.hover == Some(hit);
            c.text(text, Font::Text, Align::Center, r, if strong { k.text } else { k.soft });
            let line = Rect::new(r.x + 6.0, r.y + 22.0, r.w - 12.0, 1.0);
            c.fill(line, 0.0, if strong { k.on } else { k.line });
        }
        if let Some(r) = self.rect(Hit::Source) {
            let ink = if self.hover == Some(Hit::Source) { k.text } else { k.soft };
            c.icon(icons::COPYLEFT, r.x + 7.0, r.y + 6.0, 16.0, ink);
        }
        self.button(c, Hit::Unlock, "Unlock with admin", true);
        for (hit, r) in &self.hits {
            if let Hit::Dot(i) = hit {
                let active = *i == self.page;
                let w = if active { 16.0 } else { 7.0 };
                let dot = Rect::new(r.x + r.w / 2.0 - w / 2.0, r.y + 6.5, w, 7.0);
                c.fill(dot, 3.5, if active { k.text } else { k.track });
            }
        }
    }

    fn button(&self, c: &mut Canvas, hit: Hit, label: &str, main: bool) {
        let k = self.colors;
        let Some(r) = self.rect(hit) else { return };
        if main {
            c.fill(r, 6.0, k.button);
        } else {
            c.fill(r, 6.0, if self.hover == Some(hit) { k.hover } else { k.tile });
            c.outline(r, 6.0, 1.0, k.line);
        }
        c.text(label, Font::Strong, Align::Center, r, if main { k.button_text } else { k.text });
    }

    fn draw_currency(&self, c: &mut Canvas) {
        let k = self.colors;
        if let Some(b) = self.rect(Hit::CurrencyYes) {
            let r = Rect::new(PAD, b.y + 38.0 - ASK_H, self.card_width(), ASK_H);
            c.outline(r, 8.0, 1.0, k.line);
            let text = "Turning this on connects to the internet: Togl gets the rates from api.frankfurter.dev, \
                        one download a day, and Windows may check that site's certificate online. \
                        While it is off, Togl connects to nothing.";
            c.text(text, Font::Para, Align::Left, Rect::new(r.x + 12.0, r.y + 5.0, r.w - 24.0, 74.0), k.text);
            self.button(c, Hit::CurrencyYes, "Turn on", true);
            self.button(c, Hit::CurrencyNo, "Cancel", false);
        }
        let Some(a) = self.rect(Hit::Amount) else { return };
        let r = Rect::new(PAD, a.y - 12.0, self.card_width(), MONEY_H);
        c.outline(r, 8.0, 1.0, k.line);
        let (amount, from, to) = store::get(|s| (s.amount.clone(), s.from.clone(), s.to.clone()));
        let typing = self.focus == Some(Hit::Amount);
        c.fill(a, 6.0, k.tile);
        c.outline(a, 6.0, if typing { 2.0 } else { 1.0 }, if typing { k.on } else { k.line });
        let shown = if typing { format!("{amount}|") } else { amount.clone() };
        c.text(&shown, Font::Strong, Align::Left, Rect::new(a.x + 10.0, a.y, a.w - 14.0, a.h), k.text);
        for (hit, code) in [(Hit::From, &from), (Hit::To, &to)] {
            self.button(c, hit, "", false);
            if let Some(b) = self.rect(hit) {
                c.text(code, Font::Strong, Align::Left, Rect::new(b.x + 12.0, b.y, b.w - 32.0, b.h), k.text);
                c.icon(icons::DOWN, b.x + b.w - 24.0, b.y + 7.0, 16.0, k.soft);
            }
        }
        self.button(c, Hit::Swap, "", false);
        if let Some(b) = self.rect(Hit::Swap) {
            c.icon(icons::SWAP, b.x + 6.0, b.y + 6.0, 18.0, k.text);
        }
        let value = currency::parse_amount(&amount).and_then(|v| self.rates.convert(v, &from, &to));
        let (big, small) = match (value, &self.rates_note) {
            (Some((v, date)), note) => {
                let day = format!("Rate of {}", currency::format_date(&date));
                (
                    format!("{} {to}", currency::format_amount(v)),
                    if note.is_some() { format!("{day}, saved earlier. No connection now") } else { day },
                )
            }
            (None, Some(note)) => (note.clone(), "Togl tries again in ten minutes".into()),
            (None, None) if self.rates.list.is_empty() => ("\u{2026}".into(), "Getting the rates".into()),
            (None, None) => ("\u{2026}".into(), "Type an amount".into()),
        };
        c.text(&big, Font::Large, Align::Left, Rect::new(r.x + 12.0, r.y + 47.0, r.w - 24.0, 26.0), k.text);
        c.text(&small, Font::Text, Align::Left, Rect::new(r.x + 12.0, r.y + 75.0, r.w - 24.0, 18.0), k.soft);
    }

    fn draw_tile(&self, c: &mut Canvas, item: Item, r: Rect, hover: bool) {
        let k = self.colors;
        let state = self.state(item.tile);
        let on = state.kind == Kind::On;
        let usable = !matches!(state.kind, Kind::Unavailable);
        let (back, text, soft): (Color, Color, Color) = match (on, hover && usable && !self.edit) {
            (true, _) => (k.on, k.on_text, k.on_text),
            (_, true) => (k.hover, k.text, k.soft),
            _ => (k.tile, k.text, k.soft),
        };
        c.alpha = if usable || self.edit { 1.0 } else { k.faded };
        c.fill(r, 8.0, back);
        match state.kind {
            Kind::On => {}
            Kind::Mixed => c.outline(r, 8.0, 2.0, k.on),
            _ => c.outline(r, 8.0, 1.0, k.line),
        }
        let icon = match item.tile {
            Tile::MuteMic if !on => icons::MIC,
            t => icons::tile(t),
        };
        // Taller tiles have larger icons.
        let size = 21.0 + (r.h - 56.0) * 0.35;
        let (top, mid) = (r.y + (r.h - size) / 2.0, r.y + r.h / 2.0);
        if item.wide {
            c.icon(icon, r.x + 12.0, top, size, text);
            let left = r.x + 23.0 + size;
            let w = r.x + r.w - 8.0 - left;
            if let Some((time, place)) = self.face(item.tile) {
                c.text(&time, Font::Large, Align::Left, Rect::new(left, mid - 22.0, w, 23.0), text);
                c.text(&place, Font::Text, Align::Left, Rect::new(left, mid + 1.0, w, 17.0), soft);
            } else {
                c.text(item.tile.label(), Font::Strong, Align::Left, Rect::new(left, mid - 18.0, w, 18.0), text);
                c.text(&self.line(item.tile), Font::Text, Align::Left, Rect::new(left, mid, w, 17.0), soft);
            }
        } else if let Some((time, place)) = self.face(item.tile) {
            let inside = r.grow(-3.0);
            // With AM and PM the time is longer.
            let font = if time.len() > 8 { Font::Strong } else { Font::Title };
            c.text(&time, font, Align::Center, Rect { y: mid - 19.0, h: 20.0, ..inside }, text);
            c.text(&place, Font::Text, Align::Center, Rect { y: mid + 1.0, h: 17.0, ..inside }, soft);
        } else if let Some(caption) = item.tile.caption() {
            // The Recycle Bin says how much is in it: "12 items".
            let count = state.text.split(',').next().filter(|_| item.tile == Tile::RecycleBin && usable);
            let caption = count.unwrap_or(caption);
            c.icon(icon, r.x + (r.w - size) / 2.0, top - 8.0, size, text);
            c.text(caption, Font::Text, Align::Center, Rect { y: mid + 7.0, h: 17.0, ..r.grow(-2.0) }, soft);
        } else {
            c.icon(icon, r.x + (r.w - size) / 2.0, top, size, text);
        }
        c.alpha = 1.0;
    }
}

// sig:U3llZCBJc2hhcSBCLiB8IGlzaGFxemFmYXIuY29t

/// The app icon, drawn from its shapes so it is sharp at every scale.
fn logo(c: &Canvas, x: f32, y: f32, size: f32) {
    use super::gfx::rgba;
    let k = size / 240.0;
    let part = |px: f32, py: f32, w: f32, h: f32| Rect::new(x + (px - 8.0) * k, y + (py - 8.0) * k, w * k, h * k);
    c.fill(part(8.0, 8.0, 240.0, 240.0), 56.0 * k, rgba(0x173C47, 1.0));
    c.fill(part(100.0, 104.0, 56.0, 112.0), 28.0 * k, rgba(0xF4F1E8, 1.0));
    c.fill(part(36.0, 44.0, 184.0, 88.0), 44.0 * k, rgba(0xF4F1E8, 1.0));
    c.dot(x + 168.0 * k, y + 80.0 * k, 33.0 * k, rgba(0xF2A21B, 1.0));
}
