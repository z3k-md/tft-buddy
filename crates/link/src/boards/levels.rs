//! Final levels: which of them are asked about, and how boards placed at each.
//!
//! A final level is where a board ended, not one it chose: the ones that are winning live longer and
//! level more. So boards only compare within a level, or a comp with others at the same ones.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::tally::Placed;
use super::{MIN_BOARDS, rounded};

/// Final levels, from the first to the last.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
pub struct Levels {
    pub from: u8,
    pub to: u8,
}

/// All of them.
impl Default for Levels {
    fn default() -> Self {
        Self {
            from: 0,
            to: u8::MAX,
        }
    }
}

impl Levels {
    /// The ones told apart: up to 7, 8, 9, and from 10.
    pub const EACH: [Self; 4] = [
        Self { from: 0, to: 7 },
        Self { from: 8, to: 8 },
        Self { from: 9, to: 9 },
        Self {
            from: 10,
            to: u8::MAX,
        },
    ];

    pub(super) fn has(self, level: u8) -> bool {
        (self.from..=self.to).contains(&level)
    }
}

/// How boards placed at some final levels.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, TS)]
pub struct LevelCell {
    /// `None` on too few boards.
    pub average: Option<f64>,
    pub boards: u32,
}

impl From<Placed> for LevelCell {
    fn from(placed: Placed) -> Self {
        let average = placed.average().filter(|_| placed.boards >= MIN_BOARDS);
        Self {
            average: average.map(rounded),
            boards: placed.boards,
        }
    }
}
