//! The messages between the panel and its admin helper.
//!
//! Both directions use eight bytes. A request names one of four switches and
//! the wanted state, and nothing else: no device, no path, no text.

use crate::tiles::Tile;

pub const LEN: usize = 8;
const MAGIC: [u8; 4] = *b"TGL1";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Request {
    pub tile: Tile,
    pub on: bool,
}

impl Request {
    pub fn encode(self) -> [u8; LEN] {
        let m = MAGIC;
        [m[0], m[1], m[2], m[3], self.tile as u8, self.on as u8, 0, 0]
    }

    pub fn decode(b: &[u8]) -> Option<Request> {
        if b.len() != LEN || b[..4] != MAGIC || b[5] > 1 || b[6..] != [0, 0] {
            return None;
        }
        let tile = Tile::from_code(b[4]).filter(|t| t.needs_admin())?;
        Some(Request { tile, on: b[5] == 1 })
    }
}

/// Ordered from best to worst, so several devices can report as one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[repr(u8)]
pub enum Outcome {
    Done = 0,
    Nothing = 1,
    NeedsRestart = 2,
    InUse = 3,
    Failed = 4,
    Refused = 5,
}

impl Outcome {
    pub fn encode(self) -> [u8; LEN] {
        let m = MAGIC;
        [m[0], m[1], m[2], m[3], self as u8, 0, 0, 0]
    }

    pub fn decode(b: &[u8]) -> Option<Outcome> {
        if b.len() != LEN || b[..4] != MAGIC || b[5..] != [0, 0, 0] {
            return None;
        }
        use Outcome::*;
        [Done, Nothing, NeedsRestart, InUse, Failed, Refused].into_iter().find(|o| *o as u8 == b[4])
    }

    /// What the tile says, or `None` when its new state says it all.
    pub fn message(self) -> Option<&'static str> {
        match self {
            Outcome::Done => None,
            Outcome::Nothing => Some("Nothing to switch"),
            Outcome::InUse => Some("Device is in use"),
            Outcome::NeedsRestart => Some("Restart the PC"),
            Outcome::Failed => Some("Windows refused"),
            Outcome::Refused => Some("Not allowed"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tiles::ALL;

    #[test]
    fn requests_round_trip_for_the_four_switches_only() {
        for tile in ALL {
            for on in [false, true] {
                let r = Request { tile, on };
                assert_eq!(Request::decode(&r.encode()), tile.needs_admin().then_some(r));
            }
        }
    }

    #[test]
    fn damaged_messages_are_refused() {
        let good = Request { tile: Tile::Camera, on: true }.encode();
        assert!(Request::decode(&good[..7]).is_none());
        for i in 0..LEN {
            let mut bad = good;
            bad[i] = 0xEE;
            assert!(Request::decode(&bad).is_none(), "byte {i}");
        }
        assert!(Outcome::decode(&good).is_none());
        assert_eq!(Outcome::decode(&Outcome::InUse.encode()), Some(Outcome::InUse));
        assert!(Outcome::decode(&[0; 8]).is_none());
    }
}
