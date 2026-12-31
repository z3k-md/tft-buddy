//! Explorer: what the ranked boards with everything the player searched for have in common.
//!
//! The player stacks terms: champions at a star, items, components, a trait at one of its
//! breakpoints, and may ask about some final levels only ([`levels`]). Every number is about the
//! boards that have all of them ([`sets`]), and a delta is always one of these averages less
//! another, both as they are shown.

mod atom;
mod builds;
mod comps;
mod depths;
mod estimate;
mod gains;
mod holders;
mod index;
mod kept;
mod levels;
mod mask;
mod picture;
mod score;
mod sets;
mod special;
mod table;
mod terms;
#[cfg(test)]
mod tests;
mod with;

use serde::{Deserialize, Serialize};
use thiserror::Error;
use ts_rs::TS;

use super::Boards;
use super::numbers::ItemNo;
pub use gains::HolderRow;
pub(super) use index::Index;
pub use levels::{LevelCell, LevelGrid, Levels, StarRow};
pub use table::{
    Choice, Filter, Finishes, HeldRows, MAX_FILTERS, Part, Table, TableRow, TooManyFilters,
};

/// The most terms at once.
const MAX_TERMS: usize = 6;
/// Fewest boards for an average to say anything, and for what goes with the terms.
const MIN_BOARDS: u32 = 8;
const MIN_WITH: usize = 30;

/// One thing the player typed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Term {
    /// At this star or better, or at just this one.
    Unit {
        id: String,
        star: u8,
        #[serde(default)]
        exact: bool,
    },
    /// A finished item or an emblem, on this champion or whoever holds it. Twice for two of it.
    Item {
        id: String,
        #[serde(default)]
        on: Option<String>,
    },
    /// At this breakpoint, and no further.
    Trait { id: String, count: u32 },
    /// All of these together: boards with something they make.
    Component { id: String },
}

/// Averages are placements, so lower is better. Lists are best first unless they say otherwise.
#[derive(Debug, Clone, Default, PartialEq, Serialize, TS)]
pub struct Explored {
    /// The ranked boards with every term.
    pub boards: u32,
    /// `None` on too few boards, here and below.
    pub average: Option<f64>,
    /// The same terms at each final level, whichever were asked about, and at each star of the last
    /// champion typed.
    pub levels: LevelGrid,
    /// By term, the average without it. Components go together.
    pub without: Vec<Option<f64>>,
    pub depths: Vec<Depths>,
    /// What the components make.
    pub slams: Vec<Slam>,
    /// Who holds the items typed, when no champion was. Artifacts and radiants first.
    pub held: Vec<HeldItem>,
    /// Who carries with the traits typed, most often first.
    pub carries: Vec<ItemHolder>,
    /// By champion typed.
    pub builds: Vec<UnitBuilds>,
    /// Of a champion typed with no other.
    pub special: Option<UnitSpecial>,
    pub comps: Vec<CompGroup>,
    pub units: Vec<WithUnit>,
    pub items: Vec<Slam>,
    pub traits: Vec<WithTrait>,
}

/// A trait's breakpoints side by side.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
pub struct Depths {
    pub trait_id: String,
    /// The one typed.
    pub picked: Option<u32>,
    /// The average without the trait among the terms.
    pub without: Option<f64>,
    pub steps: Vec<Depth>,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
pub struct Depth {
    pub count: u32,
    pub average: Option<f64>,
    pub boards: u32,
}

/// An item, and who holds it most.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
pub struct Slam {
    pub item_id: String,
    pub average: Option<f64>,
    pub boards: u32,
    pub holder: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
pub struct HeldItem {
    pub item_id: String,
    /// The boards these are of, and their average. For an artifact or a radiant, boards of every
    /// rank.
    pub boards: u32,
    pub average: Option<f64>,
    /// Most often first, or those an artifact or a radiant does most for, with their `usual`.
    pub holders: Vec<ItemHolder>,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
pub struct ItemHolder {
    pub unit_id: String,
    pub average: Option<f64>,
    /// What all its finished builds average, when that is what to compare with.
    pub usual: Option<f64>,
    pub boards: u32,
    /// Its usual build.
    pub item_ids: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
pub struct UnitBuilds {
    pub unit_id: String,
    /// All its finished builds here: what the ones below compare with.
    pub average: Option<f64>,
    pub builds: Vec<Build>,
    /// What its builds with each item average.
    pub items: Vec<ItemOn>,
}

/// The artifacts and radiants on a champion, on boards of every rank.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
pub struct UnitSpecial {
    pub unit_id: String,
    pub artifacts: ItemsOn,
    /// Whatever items are typed: one is made of an item it holds, so boards that still have the
    /// plain one say nothing of it.
    pub radiants: ItemsOn,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, TS)]
pub struct ItemsOn {
    /// All its finished builds there: what these compare with.
    pub average: Option<f64>,
    pub items: Vec<ItemOn>,
}

/// Thief's Gloves are alone in one.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
pub struct Build {
    pub item_ids: Vec<String>,
    pub average: f64,
    pub boards: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
pub struct ItemOn {
    pub item_id: String,
    pub average: f64,
    pub boards: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
pub struct CompGroup {
    /// The terms left out, by their place.
    pub without: Vec<usize>,
    pub average: Option<f64>,
    pub rows: Vec<CompRow>,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
pub struct CompRow {
    pub key: String,
    pub name: String,
    pub average: f64,
    pub boards: u32,
    /// Where the trait it's named after stands on these boards.
    pub depth: Option<TraitStep>,
    /// Who holds items on its usual board, then who else is on it.
    pub carriers: Vec<CompCarrier>,
    pub unit_ids: Vec<String>,
    /// The level it's played for, and the champion it rerolls.
    pub level: u8,
    pub reroll: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
pub struct TraitStep {
    pub trait_id: String,
    pub count: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
pub struct CompCarrier {
    pub unit_id: String,
    pub item_ids: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
pub struct WithUnit {
    pub unit_id: String,
    pub average: Option<f64>,
    pub boards: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
pub struct WithTrait {
    pub trait_id: String,
    pub count: u32,
    pub average: Option<f64>,
    pub boards: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
#[error("A search takes at most {MAX_TERMS} terms.")]
pub struct TooMany;

/// As shown: a delta is the difference of two of these.
fn rounded(average: f64) -> f64 {
    (average * 100.0).round() / 100.0
}

impl Boards {
    /// Everything about the boards with all of `terms` that ended at `levels`; with no terms, about
    /// every board there.
    pub fn explore(&self, terms: &[Term], levels: Levels) -> Result<Explored, TooMany> {
        /// The most who hold an item: the only one typed, or each of several.
        const HOLD_ONE: usize = 10;
        const HOLD_EACH: usize = 4;
        let atoms = self.atoms(terms)?;
        let set = self.set(levels, &atoms.all);
        let (units, items) = (atoms.units(), atoms.items());
        let without = |&at: &usize| {
            let less = self.set(levels, &atoms.without(&[at]));
            less.average().map(rounded)
        };
        let mut explored = Explored {
            boards: set.sum.n,
            average: set.shown_average(),
            levels: self.level_grid(&atoms.all, units.last().map(|u| u.unit)),
            without: atoms.of.iter().map(without).collect(),
            depths: self.depths(&set, &atoms.all, &units),
            comps: self.comp_groups(&set, &atoms),
            ..Explored::default()
        };
        // They number champions and items their own way.
        let everyone = self.everyone();
        let theirs = everyone.atoms(terms)?.all;
        let top = if items.len() == 1 {
            HOLD_ONE
        } else {
            HOLD_EACH
        };
        if units.is_empty() {
            explored.held = everyone.held_special(levels, &theirs, top);
        } else {
            explored.special = everyone.special_on(levels, &theirs);
        }
        if set.sum.n < MIN_BOARDS {
            return Ok(explored);
        }

        let builds = units.iter();
        let builds = builds.filter_map(|&asked| self.builds_of(&set, asked, &items));
        explored.builds = builds.collect();
        // The builds of a champion typed say who holds what.
        if units.is_empty() {
            let special = |i: &ItemNo| self.about(*i).special();
            let others: Vec<ItemNo> = items.iter().copied().filter(|i| !special(i)).collect();
            explored.held.extend(self.held_by(&set, &others, top));
            if items.is_empty() && !atoms.steps().is_empty() {
                explored.carries = self.carriers(&set);
            }
        }
        explored.slams = self.made_there(&set, atoms.made());
        if set.len() >= MIN_WITH {
            let with = self.goes_with(&set, &explored.depths);
            explored.units = with.units;
            explored.items = with.items;
            explored.traits = with.traits;
        }
        Ok(explored)
    }
}
