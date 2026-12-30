//! The order and size of the tiles, and how they flow over the pages.
//!
//! As in Android's quick settings, the tiles form one list. They fill rows from
//! left to right. A wide tile takes two columns, a small one takes one. How many
//! columns and rows a page has depends on the size of the window.

use crate::tiles::{Tile, ALL};

/// The narrowest panel at normal size. A narrower window shrinks everything.
pub const MIN_W: f32 = 392.0;
pub const PAD: f32 = 16.0;
pub const GAP: f32 = 8.0;
/// Title and the two bars.
pub const TOP: f32 = 48.0 + 2.0 * 34.0 + 10.0;
/// The line with the page dots.
pub const FOOTER: f32 = 48.0;
/// Fewest rows on a page: the converter takes two and its tile the third.
pub const MIN_ROWS: usize = 3;
pub const CARD_ROWS: usize = 2;
const TILE_MIN: f32 = 56.0;
const TILE_MAX: f32 = 84.0;
/// Room a wide tile needs for its text.
const WIDE_MIN: f32 = 168.0;
const MIN_H: f32 = TOP + FOOTER + MIN_ROWS as f32 * (TILE_MIN + GAP) - GAP;
/// The size of a fresh start: two by five wide tiles.
pub const FIRST_SIZE: (f32, f32) = (MIN_W, TOP + FOOTER + 5.0 * (TILE_MIN + GAP) - GAP);
/// Everything stays readable down to this size.
pub const SMALLEST: (f32, f32) = (MIN_W * 0.7, MIN_H * 0.7);

/// The page as the window's size makes it. Sizes are in units that `zoom`
/// turns into the window's own.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Grid {
    pub zoom: f32,
    pub w: f32,
    pub h: f32,
    pub cols: usize,
    pub rows: usize,
    pub col_w: f32,
    pub tile_h: f32,
}

impl Grid {
    /// Fits the tiles to a window. More room first gives more columns and rows.
    /// Once every tile is on one page, everything grows.
    pub fn fit(w: f32, h: f32, layout: &Layout, card: bool) -> Grid {
        let shrink = (w / MIN_W).min(h / MIN_H);
        if shrink >= 1.0 {
            let larger = (1..=20).rev().map(|i| 1.0 + i as f32 * 0.05).filter(|z| *z <= shrink);
            for zoom in larger {
                let g = Grid::at(w, h, zoom);
                if layout.pages(&g, card) == 1 {
                    return g.stretched(layout, card);
                }
            }
        }
        Grid::at(w, h, shrink.min(1.0)).stretched(layout, card)
    }

    fn at(w: f32, h: f32, zoom: f32) -> Grid {
        // A rounding error must not cost a column or a row.
        let (w, h) = (w / zoom + 0.01, h / zoom + 0.01);
        let inner = w - 2.0 * PAD;
        let wide = (((inner + GAP) / (WIDE_MIN + GAP)) as usize).max(2);
        let cols = 2 * wide;
        let rows = (((h - TOP - FOOTER + GAP) / (TILE_MIN + GAP)) as usize).max(MIN_ROWS);
        let col_w = (inner - (cols - 1) as f32 * GAP) / cols as f32;
        Grid { zoom, w, h, cols, rows, col_w, tile_h: TILE_MIN }
    }

    /// Lets the tiles use up the height that is left.
    fn stretched(mut self, layout: &Layout, card: bool) -> Grid {
        let placed = layout.place(&self, card);
        if placed.last().is_some_and(|p| p.page == 0) {
            let used = placed.last().map_or(0, |p| p.row + 1) + if card { CARD_ROWS } else { 0 };
            self.rows = used.max(MIN_ROWS);
        }
        self.tile_h = ((self.h - TOP - FOOTER + GAP) / self.rows as f32 - GAP).clamp(TILE_MIN, TILE_MAX);
        self
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Item {
    pub tile: Tile,
    pub wide: bool,
}

impl Item {
    fn fresh(tile: Tile) -> Item {
        Item { tile, wide: !tile.starts_small() }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Placed {
    /// Position in the list.
    pub index: usize,
    pub tile: Tile,
    pub page: usize,
    pub row: usize,
    pub col: usize,
    pub span: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Layout {
    pub items: Vec<Item>,
}

impl Default for Layout {
    fn default() -> Self {
        Layout { items: ALL.iter().map(|&tile| Item::fresh(tile)).collect() }
    }
}

impl Layout {
    /// Fills one page from the tile at `first` on.
    fn fill(&self, first: usize, page: usize, cols: usize, rows: usize) -> Vec<Placed> {
        let (mut row, mut col) = (0, 0);
        let mut out = Vec::new();
        for (index, item) in self.items.iter().enumerate().skip(first) {
            let span = if item.wide { 2 } else { 1 };
            if col + span > cols {
                col = 0;
                row += 1;
            }
            if row == rows {
                break;
            }
            out.push(Placed { index, tile: item.tile, page, row, col, span });
            col += span;
        }
        out
    }

    /// Where every tile goes. With `card`, the page of the currency tile keeps
    /// two rows free for the converter.
    pub fn place(&self, grid: &Grid, card: bool) -> Vec<Placed> {
        let money = |p: &Placed| p.tile == Tile::Currency;
        let mut out: Vec<Placed> = Vec::with_capacity(self.items.len());
        let mut page = 0;
        while out.len() < self.items.len() {
            let mut next = self.fill(out.len(), page, grid.cols, grid.rows);
            if let Some(at) = next.iter().position(money).filter(|_| card) {
                let short = self.fill(out.len(), page, grid.cols, grid.rows - CARD_ROWS);
                if short.iter().any(money) {
                    next = short;
                } else {
                    // The tile and its converter begin the next page.
                    next.truncate(at);
                }
            }
            out.append(&mut next);
            page += 1;
        }
        out
    }

    pub fn pages(&self, grid: &Grid, card: bool) -> usize {
        self.place(grid, card).last().map_or(1, |p| p.page + 1)
    }

    /// Moves the tile at `from` so that it ends up at position `to`.
    pub fn move_item(&mut self, from: usize, to: usize) {
        if from < self.items.len() {
            let item = self.items.remove(from);
            self.items.insert(to.min(self.items.len()), item);
        }
    }

    pub fn set_wide(&mut self, index: usize, wide: bool) {
        if let Some(item) = self.items.get_mut(index) {
            item.wide = wide;
        }
    }

    /// The list position a tile dropped on this cell of a page should take.
    pub fn index_at(&self, placed: &[Placed], page: usize, row: usize, col: usize) -> usize {
        placed
            .iter()
            .find(|p| p.page == page && p.row == row && (p.col..p.col + p.span).contains(&col))
            .or_else(|| placed.iter().find(|p| (p.page, p.row, p.col) > (page, row, col)))
            .map_or(self.items.len().saturating_sub(1), |p| p.index)
    }

    pub fn to_text(&self) -> String {
        let parts: Vec<String> =
            self.items.iter().map(|i| format!("{}:{}", i.tile.key(), if i.wide { 'w' } else { 's' })).collect();
        parts.join(",")
    }

    /// Reads a saved layout. Unknown and repeated names are dropped, and tiles
    /// that are missing are added, so every tile always exists once.
    pub fn from_text(text: &str) -> Layout {
        let mut items: Vec<Item> = Vec::new();
        for part in text.split(',') {
            let (key, size) = part.trim().split_once(':').unwrap_or((part.trim(), "w"));
            if let Some(tile) = Tile::from_key(key) {
                if !items.iter().any(|i| i.tile == tile) {
                    items.push(Item { tile, wide: size != "s" });
                }
            }
        }
        if is_untouched(&items) {
            return Layout::default();
        }
        // A tile that is new, or was lost, joins the one it follows on a fresh
        // start.
        for (n, tile) in ALL.into_iter().enumerate() {
            if !items.iter().any(|i| i.tile == tile) {
                let before = n.checked_sub(1).and_then(|b| items.iter().position(|i| i.tile == ALL[b]));
                items.insert(before.map_or(0, |b| b + 1), Item::fresh(tile));
            }
        }
        Layout { items }
    }
}

/// The orders of the test versions, which saved them even when nobody
/// had changed anything.
fn is_untouched(items: &[Item]) -> bool {
    use Tile::*;
    const SECOND: [Tile; 26] = [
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
        Wifi,
        Dnd,
        Tint,
        EnergySaver,
        Shutdown,
        Currency,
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
    let first = items.windows(2).all(|w| (w[0].tile as u8) < w[1].tile as u8);
    let second = items.iter().map(|i| i.tile).eq(SECOND);
    // The third had no Recycle Bin, and a wide energy saver.
    let small = |t: Tile| t.starts_small() && t != EnergySaver;
    let third = ALL.into_iter().filter(|t| *t != RecycleBin).map(|tile| Item { tile, wide: !small(tile) });
    if items.iter().copied().eq(third) {
        return true;
    }
    items.len() == SECOND.len() && items.iter().all(|i| i.wide) && (first || second)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn first(l: &Layout) -> Grid {
        Grid::fit(FIRST_SIZE.0, FIRST_SIZE.1, l, false)
    }

    #[test]
    fn a_fresh_start_has_three_pages_of_two_by_five() {
        let l = Layout::default();
        let g = first(&l);
        assert_eq!((g.zoom, g.cols, g.rows, g.tile_h.round()), (1.0, 4, 5, 56.0));
        assert_eq!(l.pages(&g, false), 3);
        let p = l.place(&g, false);
        assert_eq!((p[9].page, p[9].row, p[9].col), (0, 4, 2));
        assert_eq!((p[10].page, p[10].row, p[10].col), (1, 0, 0));
        assert_eq!((p[32].page, p[32].row, p[32].col), (2, 4, 2));
    }

    /// Every window from tiny to a whole 4K screen, with several arrangements.
    #[test]
    fn tiles_fit_in_every_window() {
        let mut some_small = Layout::default();
        for i in (0..ALL.len()).step_by(3) {
            some_small.set_wide(i, false);
        }
        let mut money_last = Layout::default();
        let at = money_last.items.iter().position(|i| i.tile == Tile::Currency).unwrap();
        money_last.move_item(at, 32);
        let mut all_small = Layout::default();
        (0..ALL.len()).for_each(|i| all_small.set_wide(i, false));
        for l in [Layout::default(), some_small, money_last, all_small] {
            for w in (275..3840).step_by(97) {
                for h in (254..2160).step_by(61) {
                    for card in [false, true] {
                        let g = Grid::fit(w as f32, h as f32, &l, card);
                        assert!((0.69..=2.01).contains(&g.zoom), "{w} {h} {g:?}");
                        assert!(g.w * g.zoom <= w as f32 + 1.0 && g.h * g.zoom <= h as f32 + 1.0);
                        let right = PAD + g.cols as f32 * (g.col_w + GAP) - GAP;
                        assert!(right <= g.w - PAD + 0.1, "{w} {h} {g:?}");
                        let bottom = TOP + g.rows as f32 * (g.tile_h + GAP) - GAP;
                        assert!(bottom <= g.h - FOOTER + 0.1, "{w} {h} {g:?}");
                        let placed = l.place(&g, card);
                        assert_eq!(placed.len(), ALL.len());
                        let mut used = std::collections::HashSet::new();
                        for (i, p) in placed.iter().enumerate() {
                            assert_eq!(p.index, i);
                            assert!(p.col + p.span <= g.cols && p.row < g.rows);
                            for c in p.col..p.col + p.span {
                                assert!(used.insert((p.page, p.row, c)));
                            }
                        }
                        if card {
                            let money = placed.iter().find(|p| p.tile == Tile::Currency).unwrap().page;
                            let last = placed.iter().filter(|p| p.page == money).map(|p| p.row).max().unwrap();
                            assert!(last + CARD_ROWS < g.rows, "{w} {h} {g:?}");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn more_room_means_fewer_pages_and_then_larger_tiles() {
        let l = Layout::default();
        let pages = |w, h| l.pages(&Grid::fit(w, h, &l, false), false);
        assert_eq!(pages(FIRST_SIZE.0, 700.0), 2);
        assert_eq!(pages(580.0, FIRST_SIZE.1), 2);
        assert_eq!(pages(760.0, 690.0), 1);
        assert_eq!(Grid::fit(760.0, 690.0, &l, false).zoom, 1.0);
        assert!(Grid::fit(1500.0, 1200.0, &l, false).zoom > 1.5);
        assert!(Grid::fit(300.0, 480.0, &l, false).zoom < 0.8);
    }

    #[test]
    fn moving_keeps_every_tile() {
        let mut l = Layout::default();
        l.move_item(0, 31);
        assert_eq!(l.items[31].tile, Tile::Hdr);
        l.move_item(31, 3);
        assert_eq!(l.items[3].tile, Tile::Hdr);
        l.move_item(99, 0);
        l.move_item(0, 99);
        assert_eq!(l.items.len(), ALL.len());
    }

    /// Drops every tile on every cell, in windows of several sizes.
    #[test]
    fn a_dropped_tile_lands_where_it_was_dropped() {
        for (w, h) in [FIRST_SIZE, (580.0, 480.0), (900.0, 700.0), (300.0, 300.0)] {
            for from in 0..ALL.len() {
                // With tiles of one size, a tile lands exactly where it is dropped.
                let mut start = Layout::default();
                (0..ALL.len()).for_each(|i| start.set_wide(i, true));
                let g = Grid::fit(w, h, &start, false);
                for target in start.place(&g, false) {
                    let mut l = start.clone();
                    let to = l.index_at(&l.place(&g, false), target.page, target.row, target.col);
                    let tile = l.items[from].tile;
                    l.move_item(from, to);
                    let now = l.place(&g, false).into_iter().find(|p| p.tile == tile).unwrap();
                    assert_eq!((now.page, now.row, now.col), (target.page, target.row, target.col));
                }
            }
        }
    }

    #[test]
    fn text_round_trips_and_repairs_damage() {
        let mut l = Layout::default();
        l.move_item(2, 20);
        l.set_wide(4, false);
        assert_eq!(Layout::from_text(&l.to_text()), l);
        let fixed = Layout::from_text("wifi:s,bogus:w,wifi:w,,hdr");
        assert_eq!(fixed.items.len(), ALL.len());
        assert_eq!(fixed.items[0], Item { tile: Tile::Wifi, wide: false });
        assert!(ALL.into_iter().all(|t| fixed.items.iter().filter(|i| i.tile == t).count() == 1));
        assert_eq!(Layout::from_text(""), Layout::default());
    }

    #[test]
    fn an_untouched_old_order_becomes_the_new_one() {
        let mut codes: Vec<Tile> = ALL.into_iter().filter(|t| *t as u8 <= 26).collect();
        codes.sort_by_key(|t| *t as u8);
        let mut old = Layout { items: codes.into_iter().map(|tile| Item { tile, wide: true }).collect() };
        assert_eq!(Layout::from_text(&old.to_text()), Layout::default());
        let second =
            "hdr:w,refresh:w,contrast:w,dark:w,mutemic:w,bluetooth:w,awake:w,performance:w,taskbar:w,hidden:w,\
                      wifi:w,dnd:w,tint:w,energysaver:w,shutdown:w,currency:w,camera:w,micdevice:w,speakerdevice:w,\
                      extensions:w,desktopicons:w,lanwifi:w,metered:w,ethernet:w,mouseaccel:w,animations:w";
        assert_eq!(Layout::from_text(second), Layout::default());
        let mut third = Layout::default();
        third.items.retain(|i| i.tile != Tile::RecycleBin);
        let saver = third.items.iter().position(|i| i.tile == Tile::EnergySaver).unwrap();
        third.set_wide(saver, true);
        assert_eq!(Layout::from_text(&third.to_text()), Layout::default());
        third.set_wide(0, false);
        assert_eq!(Layout::from_text(&third.to_text()).items.iter().filter(|i| !i.wide).count(), 6);
        // Somebody's own order stays, and the new tiles join it as a group.
        old.set_wide(3, false);
        old.move_item(9, 0);
        let read = Layout::from_text(&old.to_text());
        let kept: Vec<Item> = read.items.iter().copied().filter(|i| i.tile as u8 <= 26).collect();
        assert_eq!(kept, old.items);
        use Tile::*;
        let group: Vec<Tile> = read.items[..7].iter().map(|i| i.tile).collect();
        assert_eq!(group, [Hidden, Clock, Language, Clock2, Clock3, Snip, Note]);
    }

    #[test]
    fn dropping_finds_the_cell_or_the_end() {
        let l = Layout::default();
        let p = l.place(&first(&l), false);
        assert_eq!(l.index_at(&p, 0, 0, 3), 1);
        assert_eq!(l.index_at(&p, 1, 0, 0), 10);
        assert_eq!(l.index_at(&p, 2, 4, 3), 32);
    }
}
