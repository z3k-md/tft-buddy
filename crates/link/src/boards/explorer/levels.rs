//! Final levels: which of them are asked about, and how boards placed at each.
//!
//! A final level is where a board ended, not one it chose: the ones that are winning live longer and
//! level more. So boards only compare within a level, or a comp with others at the same ones.

use serde::{Deserialize, Serialize};

use super::super::Boards;
use super::super::numbers::{BoardNo, UnitNo};
use super::super::tally::Placed;
use super::sets::{Atom, Set, Starred};
use super::{MIN_BOARDS, rounded};

/// Final levels, from the first to the last.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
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
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct LevelGrid {
    /// Whose stars.
    pub unit_id: Option<String>,
    /// All the boards, by [`Levels::EACH`].
    pub all: Vec<LevelCell>,
    /// Three stars first; a star hardly any board has is left out.
    pub stars: Vec<StarRow>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct StarRow {
    /// Three is four too.
    pub star: u8,
    pub cells: Vec<LevelCell>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize)]
pub struct LevelCell {
    /// `None` on too few boards.
    pub average: Option<f64>,
    pub boards: u32,
}

/// The rows, in order.
const STARS: [u8; 3] = [3, 2, 1];
/// The share of the boards a star needs for a row.
const MIN_STAR: f64 = 0.01;

impl LevelGrid {
    fn new(unit_id: Option<String>, all: Vec<LevelCell>, mut stars: Vec<StarRow>) -> Self {
        let sum = |cells: &[LevelCell]| cells.iter().map(|c| c.boards).sum::<u32>();
        let every: u32 = stars.iter().map(|row| sum(&row.cells)).sum();
        let floor = f64::from(MIN_BOARDS).max(MIN_STAR * f64::from(every));
        stars.retain(|row| f64::from(sum(&row.cells)) >= floor);
        Self {
            unit_id,
            all,
            stars,
        }
    }
}

impl From<Placed> for LevelCell {
    fn from(placed: Placed) -> Self {
        let enough = placed.boards >= MIN_BOARDS;
        Self {
            average: rounded(placed.average()).filter(|_| enough),
            boards: placed.boards,
        }
    }
}

impl Boards {
    /// The boards with all of `atoms` at each level, and at each star of `unit`. A cell says what
    /// asking for just its level and star does.
    pub(super) fn level_grid(&self, atoms: &[Atom], unit: Option<UnitNo>) -> LevelGrid {
        let cells = |atoms: &[Atom]| -> Vec<LevelCell> {
            let cell = |levels: &Levels| {
                let set: &Set = &self.set(*levels, atoms);
                LevelCell {
                    average: self.average(set),
                    boards: set.len() as u32,
                }
            };
            Levels::EACH.iter().map(cell).collect()
        };
        let theirs = |atom: &Atom| matches!(atom, Atom::Unit(u) if Some(u.unit) == unit);
        let stars = unit.map(|unit| {
            let others: Vec<Atom> = atoms.iter().filter(|a| !theirs(a)).cloned().collect();
            let row = |star: u8| {
                let exact = true;
                let mut atoms = others.clone();
                atoms.push(Atom::Unit(Starred { unit, star, exact }));
                StarRow {
                    star,
                    cells: cells(&atoms),
                }
            };
            STARS.map(row).to_vec()
        });
        let unit_id = unit.map(|u| self.unit_id(u).to_owned());
        LevelGrid::new(unit_id, cells(atoms), stars.unwrap_or_default())
    }

    /// How a comp's boards placed at each level, and at each star of its carry.
    pub(in super::super) fn comp_levels(
        &self,
        carry: Option<UnitNo>,
        boards: impl Iterator<Item = BoardNo>,
    ) -> LevelGrid {
        let mut all = [Placed::default(); Levels::EACH.len()];
        // By star, from one.
        let mut stars = [all; 3];
        for b in boards {
            let (level, place) = (self.level(b), self.finish(b).place);
            let Some(at) = Levels::EACH.iter().position(|l| l.has(level)) else {
                continue;
            };
            all[at].add(place);
            let star = carry.and_then(|unit| self.best_star(b, unit));
            if let Some(star @ 1..) = star {
                stars[usize::from(star.min(3)) - 1][at].add(place);
            }
        }
        let cells = |placed: [Placed; 4]| placed.map(LevelCell::from).to_vec();
        let rows = STARS.map(|star| StarRow {
            star,
            cells: cells(stars[usize::from(star) - 1]),
        });
        let unit_id = carry.map(|u| self.unit_id(u).to_owned());
        LevelGrid::new(unit_id, cells(all), rows.to_vec())
    }

    /// The star of its best copy there.
    pub(super) fn best_star(&self, b: BoardNo, unit: UnitNo) -> Option<u8> {
        let copies = self.copies_of(b).filter(|c| c.unit == unit);
        copies.map(|c| c.star).max()
    }
}
