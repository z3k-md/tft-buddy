//! The ranked boards Explorer runs on, kept on this machine: the files the stats pack names
//! (`GET /api/boards/<name>`), read into memory and queried here ([`Boards::explore`]), so what the
//! player selects never leaves the app and Explorer works offline.
//!
//! The server's `src/analysis/boardFiles.ts` writes the files and describes their layout. A file never
//! changes under its name, so [`BoardStore::sync`] fetches only the ones that are new.

mod comp;
mod explorer;
mod file;
mod lineup;
mod store;
mod tally;

use std::ops::Range;

use serde::Deserialize;

pub use comp::{CompAsk, CompView, EmblemSplit, Swap};
pub use explorer::{Exploration, Holding, Recipe, TooMany};
pub use store::BoardStore;

/// In the comps column: a board on no known comp.
const NO_COMP: u8 = 255;

/// Every listed board, in flat columns. A board's unit copies, and all their items, are runs that
/// follow the last board's. Champions and items go by number, the same across every file.
#[derive(Debug, Default)]
pub struct Boards {
    units: Vec<String>,
    items: Vec<String>,
    comps: Vec<CompName>,
    // Per board.
    place: Vec<u8>,
    level: Vec<u8>,
    comp: Vec<u8>,
    /// Where its copies end in `unit`.
    unit_end: Vec<u32>,
    /// Where its items end in `item`.
    item_end: Vec<u32>,
    // Per unit copy.
    unit: Vec<u8>,
    held: Vec<u8>,
    // Per held item.
    item: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct CompName {
    pub key: String,
    pub name: String,
}

impl Boards {
    pub fn len(&self) -> usize {
        self.place.len()
    }

    pub fn is_empty(&self) -> bool {
        self.place.is_empty()
    }

    fn comps(&self) -> &[CompName] {
        &self.comps
    }

    fn unit_id(&self, unit: u8) -> &str {
        &self.units[usize::from(unit)]
    }

    fn item_id(&self, item: u8) -> &str {
        &self.items[usize::from(item)]
    }

    /// A champion's number; `None` when no board has it.
    fn unit_at(&self, id: &str) -> Option<u8> {
        self.units.iter().position(|u| u == id).map(|at| at as u8)
    }

    /// An item's number; `None` when no board has it.
    fn item_at(&self, id: &str) -> Option<u8> {
        self.items.iter().position(|i| i == id).map(|at| at as u8)
    }

    /// By item number, whether `which` says so of its id.
    fn which_items(&self, which: impl Fn(&str) -> bool) -> Vec<bool> {
        self.items.iter().map(|id| which(id)).collect()
    }

    fn place(&self, b: usize) -> u8 {
        self.place[b]
    }

    fn level(&self, b: usize) -> u8 {
        self.level[b]
    }

    /// Where the board's comp is in [`Boards::comps`]; `None` on no known comp.
    fn comp(&self, b: usize) -> Option<u8> {
        Some(self.comp[b]).filter(|&c| c != NO_COMP)
    }

    /// The board's champions, copies too.
    fn units_of(&self, b: usize) -> &[u8] {
        &self.unit[run(&self.unit_end, b)]
    }

    /// The items on all of them.
    fn items_of(&self, b: usize) -> &[u8] {
        &self.item[run(&self.item_end, b)]
    }

    /// The board's champions, each with its items.
    fn copies_of(&self, b: usize) -> impl Iterator<Item = (u8, &[u8])> {
        let mut at = run(&self.item_end, b).start;
        run(&self.unit_end, b).map(move |u| {
            let start = at;
            at += usize::from(self.held[u]);
            (self.unit[u], &self.item[start..at])
        })
    }
}

/// Board `b`'s run in a column whose runs end at `ends`.
fn run(ends: &[u32], b: usize) -> Range<usize> {
    let start = if b == 0 { 0 } else { ends[b - 1] };
    start as usize..ends[b] as usize
}

#[cfg(test)]
impl Boards {
    /// Adds `n` boards of a comp, placed `places` in turn, fielding units with their items.
    fn add(&mut self, n: usize, comp: &str, level: u8, places: &[u8], units: &[(&str, &[&str])]) {
        let at = self.comps.iter().position(|c| c.key == comp);
        let comp = at.unwrap_or_else(|| {
            let (key, name) = (comp.to_owned(), comp.to_owned());
            self.comps.push(CompName { key, name });
            self.comps.len() - 1
        });
        for &place in places.iter().cycle().take(n) {
            for &(unit, items) in units {
                self.unit
                    .push(file::number(&mut self.units, unit.to_owned()) as u8);
                self.held.push(items.len() as u8);
                for &item in items {
                    self.item
                        .push(file::number(&mut self.items, item.to_owned()) as u8);
                }
            }
            self.unit_end.push(self.unit.len() as u32);
            self.item_end.push(self.item.len() as u32);
            self.comp.push(comp as u8);
            self.level.push(level);
            self.place.push(place);
        }
    }
}
