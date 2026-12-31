//! Final levels: which of them are asked about, and how boards placed at each.
//!
//! A final level is where a board ended, not one it chose: the ones that are winning live longer and
//! level more. So boards only compare within a level, or a comp with others at the same ones.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::super::Boards;
use super::super::numbers::UnitNo;
use super::super::tally::Placed;
use super::atom::{Atom, Starred};
use super::index::STARS;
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

    pub(in super::super) fn has(self, level: u8) -> bool {
        (self.from..=self.to).contains(&level)
    }
}

/// How boards placed by final level, and by a champion's star.
#[derive(Debug, Clone, Default, PartialEq, Serialize, TS)]
pub struct LevelGrid {
    /// Whose stars.
    pub unit_id: Option<String>,
    /// All the boards, by [`Levels::EACH`].
    pub all: Vec<LevelCell>,
    /// Three stars first; a star hardly any board has is left out.
    pub stars: Vec<StarRow>,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
pub struct StarRow {
    /// Three is four too.
    pub star: u8,
    pub cells: Vec<LevelCell>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, TS)]
pub struct LevelCell {
    /// `None` on too few boards.
    pub average: Option<f64>,
    pub boards: u32,
}

/// The share of the boards a star needs for a row.
const MIN_STAR: f64 = 0.01;

impl From<Placed> for LevelCell {
    fn from(placed: Placed) -> Self {
        let average = placed.average().filter(|_| placed.boards >= MIN_BOARDS);
        Self {
            average: average.map(rounded),
            boards: placed.boards,
        }
    }
}

impl Boards {
    /// The boards with all of `atoms` at each level, and at each star of `unit`. A cell says what
    /// asking for just its level and star does.
    pub(super) fn level_grid(&self, atoms: &[Atom], unit: Option<UnitNo>) -> LevelGrid {
        let cells = |atoms: &[Atom]| -> Vec<LevelCell> {
            let cell = |&levels: &Levels| {
                let set = self.set(levels, atoms);
                LevelCell {
                    average: set.shown_average(),
                    boards: set.sum.n,
                }
            };
            Levels::EACH.iter().map(cell).collect()
        };
        let row = |unit, star| {
            let theirs = |atom: &&Atom| atom.unit().is_some_and(|u| u.unit == unit);
            let others = atoms.iter().filter(|a| !theirs(a)).cloned();
            let exactly = Atom::Unit(Starred::exactly(unit, star));
            StarRow {
                star,
                cells: cells(&others.chain([exactly]).collect::<Vec<_>>()),
            }
        };
        let stars = unit.into_iter();
        let stars = stars.flat_map(|unit| (1..=STARS).rev().map(move |star| (unit, star)));
        let mut stars: Vec<StarRow> = stars.map(|(unit, star)| row(unit, star)).collect();
        let boards = |row: &StarRow| f64::from(row.cells.iter().map(|c| c.boards).sum::<u32>());
        let floor = MIN_STAR * stars.iter().map(boards).sum::<f64>();
        stars.retain(|row| boards(row) >= floor.max(MIN_BOARDS.into()));
        LevelGrid {
            unit_id: unit.map(|u| self.unit_id(u).to_owned()),
            all: cells(atoms),
            stars,
        }
    }
}
