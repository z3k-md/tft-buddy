//! How the boards with the terms placed at each final level, and at each star of a champion.

use serde::Serialize;
use ts_rs::TS;

use super::super::numbers::UnitNo;
use super::super::{Boards, LevelCell, Levels};
use super::MIN_BOARDS;
use super::atom::{Atom, Starred};
use super::index::STARS;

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

/// The share of the boards a star needs for a row.
const MIN_STAR: f64 = 0.01;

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
