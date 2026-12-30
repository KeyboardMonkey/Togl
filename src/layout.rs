//! The order and size of the tiles, and how they flow over the pages.
//!
//! As in Android's quick settings, the tiles form one list. They fill rows of
//! four columns, five rows to a page. A wide tile takes two columns, a small
//! one takes one.

use crate::tiles::{Tile, ALL};

pub const COLS: usize = 4;
pub const ROWS: usize = 5;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Item {
    pub tile: Tile,
    pub wide: bool,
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
        Layout { items: ALL.iter().map(|&tile| Item { tile, wide: true }).collect() }
    }
}

impl Layout {
    pub fn place(&self) -> Vec<Placed> {
        let (mut page, mut row, mut col) = (0, 0, 0);
        let mut out = Vec::with_capacity(self.items.len());
        for (index, item) in self.items.iter().enumerate() {
            let span = if item.wide { 2 } else { 1 };
            if col + span > COLS {
                col = 0;
                row += 1;
            }
            if row == ROWS {
                row = 0;
                page += 1;
            }
            out.push(Placed { index, tile: item.tile, page, row, col, span });
            col += span;
        }
        out
    }

    pub fn pages(&self) -> usize {
        self.place().last().map_or(1, |p| p.page + 1)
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
    pub fn index_at(&self, page: usize, row: usize, col: usize) -> usize {
        let placed = self.place();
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
    /// that are missing are added at the end, so every tile always exists once.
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
        for tile in ALL {
            if !items.iter().any(|i| i.tile == tile) {
                items.push(Item { tile, wide: true });
            }
        }
        Layout { items }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_is_three_pages_of_two_by_five() {
        let l = Layout::default();
        assert_eq!(l.pages(), 3);
        let p = l.place();
        assert_eq!((p[9].page, p[9].row, p[9].col), (0, 4, 2));
        assert_eq!((p[10].page, p[10].row, p[10].col), (1, 0, 0));
        assert_eq!(p[25].page, 2);
    }

    #[test]
    fn placed_tiles_never_overlap_or_leave_the_grid() {
        let mut l = Layout::default();
        for i in (0..26).step_by(3) {
            l.set_wide(i, false);
        }
        let mut used = std::collections::HashSet::new();
        for p in l.place() {
            assert!(p.col + p.span <= COLS && p.row < ROWS);
            for c in p.col..p.col + p.span {
                assert!(used.insert((p.page, p.row, c)));
            }
        }
    }

    #[test]
    fn moving_keeps_every_tile() {
        let mut l = Layout::default();
        l.move_item(0, 25);
        assert_eq!(l.items[25].tile, Tile::Hdr);
        l.move_item(25, 3);
        assert_eq!(l.items[3].tile, Tile::Hdr);
        l.move_item(99, 0);
        l.move_item(0, 99);
        assert_eq!(l.items.len(), 26);
    }

    #[test]
    fn text_round_trips_and_repairs_damage() {
        let mut l = Layout::default();
        l.move_item(2, 20);
        l.set_wide(4, false);
        assert_eq!(Layout::from_text(&l.to_text()), l);
        let fixed = Layout::from_text("wifi:s,bogus:w,wifi:w,,hdr");
        assert_eq!(fixed.items.len(), 26);
        assert_eq!(fixed.items[0], Item { tile: Tile::Wifi, wide: false });
        assert_eq!(fixed.items[1], Item { tile: Tile::Hdr, wide: true });
        assert_eq!(Layout::from_text(""), Layout::default());
    }

    #[test]
    fn dropping_finds_the_cell_or_the_end() {
        let l = Layout::default();
        assert_eq!(l.index_at(0, 0, 3), 1);
        assert_eq!(l.index_at(1, 0, 0), 10);
        assert_eq!(l.index_at(2, 4, 3), 25);
    }
}
