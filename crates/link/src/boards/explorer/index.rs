//! What every question to Explorer starts from, worked out once when the boards load.

use buddy_set::{Catalog, Role, STAR_COUNTED};

use super::super::numbers::{BoardNo, CompNo, ItemNo, UnitNo};
use super::super::units::Units;
use super::super::{Boards, Comp, items, run};
use super::UnitSpecial;
use super::atom::{Atom, Starred};
use super::gains::Held;
use super::kept::Kept;
use super::levels::Levels;
use super::mask::Mask;
use super::score::Scores;
use super::sets::Set;
use super::table::{Count, CountsOf};

/// A trait's place in the catalog.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(super) struct TraitNo(pub u8);

impl TraitNo {
    pub fn of(catalog: &Catalog, id: &str) -> Option<Self> {
        let at = catalog.traits.iter().position(|t| t.id == id)?;
        Some(Self(at as u8))
    }
}

/// Something a board can have, by one number: a champion at its usual star or better, an item, or a
/// trait at one of its breakpoints.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Thing {
    Unit(UnitNo),
    Item(ItemNo),
    Step(Step),
}

/// A trait at one breakpoint, and no further.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(super) struct Step {
    pub of: TraitNo,
    pub count: u8,
}

#[derive(Debug, Default)]
pub(super) struct UnitInfo {
    /// 0 for one the catalog doesn't have.
    pub cost: u8,
    pub tank: bool,
    pub traits: Vec<TraitNo>,
}

impl UnitInfo {
    /// The star it's mostly played at.
    pub fn usual_star(&self) -> u8 {
        if self.cost >= 5 { 1 } else { 2 }
    }

    /// Cheap enough for a comp to be built on its third star.
    pub fn is_cheap(&self) -> bool {
        (1..=3).contains(&self.cost)
    }
}

#[derive(Debug)]
pub(super) struct TraitInfo {
    pub breakpoints: Vec<u8>,
    /// One champion's own: it has no depths to compare.
    pub unique: bool,
    /// Counts its champions' stars, not the champions.
    counts_stars: bool,
    pub members: Units,
}

impl TraitInfo {
    /// The breakpoint `n` of it reach; 0 for none.
    pub fn reached(&self, n: u8) -> u8 {
        let steps = self.breakpoints.iter().rev();
        steps.copied().find(|&step| step <= n).unwrap_or(0)
    }
}

/// What a comp is known by, from all its boards.
#[derive(Debug)]
pub(super) struct CompInfo {
    /// The trait it's named after.
    pub own: Option<TraitNo>,
    /// The level most of its top fours end at.
    pub level: u8,
    /// The cheap carry most of its top fours have at three stars.
    pub reroll: Option<UnitNo>,
}

impl CompInfo {
    fn of(boards: &Boards, units: &[UnitInfo], comp: &Comp) -> Self {
        let mut levels = [0u32; 256];
        let mut three = vec![0u32; units.len()];
        let mut carries = vec![0u32; units.len()];
        let mut top = 0u32;
        for &b in &comp.boards {
            let top_four = boards.finish(b).place <= 4;
            if top_four {
                top += 1;
                levels[usize::from(boards.level(b))] += 1;
            }
            for copy in boards.copies_of(b) {
                let unit = usize::from(copy.unit.0);
                three[unit] += u32::from(top_four && copy.star >= 3);
                carries[unit] += u32::from(copy.items.len() == items::SLOTS);
            }
        }
        let share = |u: usize| f64::from(three[u]) / f64::from(top.max(1));
        let reroll = (0..units.len())
            .filter(|&u| units[u].is_cheap() && share(u) >= 0.6)
            .map(|u| (u, f64::from(carries[u]) * share(u)))
            .filter(|&(_, weight)| weight > 0.0)
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(u, _)| UnitNo(u as u8));
        let traits = (0u8..).map(TraitNo).zip(&boards.catalog.traits);
        let named = traits.filter(|(_, t)| comp.name.name.starts_with(&t.name));
        Self {
            own: named.max_by_key(|(_, t)| t.name.len()).map(|(t, _)| t),
            level: most(&levels) as u8,
            reroll,
        }
    }
}

/// The place of the first of the largest.
pub(super) fn most(counts: &[u32]) -> usize {
    let places = (0..counts.len()).rev();
    places.max_by_key(|&at| counts[at]).unwrap_or(0)
}

#[derive(Debug, Default)]
pub(in super::super) struct Index {
    pub(super) units: Vec<UnitInfo>,
    traits: Vec<TraitInfo>,
    comps: Vec<CompInfo>,
    /// Every step of the traits that aren't one champion's own.
    pub(super) steps: Vec<Step>,
    /// How many different items there are.
    items: usize,
    pub(super) on: Things,
    pub(super) scores: Scores,

    pub(super) sets: Kept<(Levels, Vec<Atom>), Set>,
    pub(super) counts: Kept<CountsOf, Vec<Count>>,
    /// By item number, what each adds on a champion, over all the boards.
    pub(super) item_worth: Kept<Starred, Vec<f64>>,
    /// The artifacts and radiants on a champion, over all the boards.
    pub(super) special: Kept<Starred, UnitSpecial>,
    /// A champion's builds by what they hold, over all the boards.
    pub(super) held: Kept<Starred, Option<Held>>,
}

/// What is on the boards.
#[derive(Debug, Default)]
pub(super) struct Things {
    /// Everything on each board, each once, numbered as [`Index::code`] does, then its champions'
    /// best stars, as [`starred`] does.
    all: Vec<u16>,
    /// By board, where its run in `all` ends, and how many champions are on it.
    ends: Vec<u32>,
    champions: Vec<u8>,
    /// By board, the step its comp's own trait is at; 0 for none.
    depth: Vec<u8>,
    /// By champion, the boards with it, and those where it holds something.
    pub with: Vec<Mask>,
    pub holding: Vec<Mask>,
}

/// Three is four too.
pub(super) const STARS: u8 = 3;

/// A champion at a star, by one number.
pub(super) fn starred(unit: UnitNo, star: u8) -> usize {
    usize::from(unit.0) * usize::from(STARS) + usize::from(star.clamp(1, STARS)) - 1
}

impl Things {
    pub fn of(&self, b: BoardNo) -> &[u16] {
        self.with_stars(b).0
    }

    /// Everything on it, and its champions' best stars.
    pub fn with_stars(&self, b: BoardNo) -> (&[u16], &[u16]) {
        let all = &self.all[run(&self.ends, b)];
        all.split_at(all.len() - usize::from(self.champions[b.0 as usize]))
    }

    pub fn depth(&self, b: BoardNo) -> u8 {
        self.depth[b.0 as usize]
    }

    fn read(boards: &Boards, index: &Index) -> Self {
        let catalog = &boards.catalog;
        let gives = |id: &String| TraitNo::of(catalog, catalog.item(id)?.grants_trait.as_ref()?);
        let gives: Vec<Option<TraitNo>> = boards.columns.items.iter().map(gives).collect();
        // Where each step's code is, to look up once a board.
        let step_codes = (0u8..).map(TraitNo).zip(&index.traits).map(|(of, t)| {
            let coded = |&count| Some((count, index.code(Thing::Step(Step { of, count }))?));
            t.breakpoints.iter().rev().filter_map(coded).collect()
        });
        let step_codes: Vec<Vec<(u8, u16)>> = step_codes.collect();
        let first_item = index.units.len() as u16;

        let nobody = vec![Mask::new(boards.len()); index.units.len()];
        let mut on = Self {
            all: Vec::with_capacity(boards.columns.unit.len() * 3),
            with: nobody.clone(),
            holding: nobody,
            ..Self::default()
        };
        // Of the board at hand: by champion, its best star, and by trait, how many count for it.
        let mut best = [0u8; 256];
        let mut counts = vec![0u8; index.traits.len()];
        for b in boards.all() {
            for copy in boards.copies_of(b) {
                let at = usize::from(copy.unit.0);
                best[at] = best[at].max(copy.star);
                on.with[at].insert(b);
                if !copy.items.is_empty() {
                    on.holding[at].insert(b);
                }
            }
            let units = Units::of(boards.units_of(b));
            counts.fill(0);
            for unit in units.iter() {
                let (info, star) = (index.unit_info(unit), best[usize::from(unit.0)]);
                for &t in &info.traits {
                    let stars = index.trait_info(t).counts_stars;
                    counts[usize::from(t.0)] += if stars { star } else { 1 };
                }
                if star >= info.usual_star() {
                    on.all.push(unit.0.into());
                }
            }
            for item in boards.items_of(b) {
                if let Some(t) = gives[usize::from(item.0)] {
                    counts[usize::from(t.0)] += 1;
                }
            }
            let items = items::distinct(boards.items_of(b));
            on.all.extend(items.map(|i| first_item + u16::from(i.0)));
            for (codes, &n) in step_codes.iter().zip(&counts).filter(|(_, n)| **n > 0) {
                let reached = codes.iter().find(|(step, _)| *step <= n);
                on.all.extend(reached.map(|(_, code)| code));
            }
            for unit in units.iter() {
                let star = std::mem::take(&mut best[usize::from(unit.0)]);
                on.all.push(starred(unit, star) as u16);
            }
            on.champions.push(units.len() as u8);
            on.ends.push(on.all.len() as u32);
            let own = boards.comp_of(b).and_then(|c| index.comp_info(c).own);
            let depth = own.map(|t| index.trait_info(t).reached(counts[usize::from(t.0)]));
            on.depth.push(depth.unwrap_or(0));
        }
        on
    }
}

impl Index {
    pub fn of(boards: &Boards) -> Self {
        /// Bytes: the last few dozen questions about most of the boards, or hundreds about fewer.
        const SETS: usize = 64 << 20;
        const COUNTS: usize = 6 << 20;
        let catalog = &boards.catalog;
        let unit = |id: &String| {
            catalog.unit(id).map_or_else(UnitInfo::default, |u| {
                let traits = u.traits.iter();
                UnitInfo {
                    cost: u.cost,
                    tank: u.role == Role::Tank,
                    traits: traits.filter_map(|id| TraitNo::of(catalog, id)).collect(),
                }
            })
        };
        let units: Vec<UnitInfo> = boards.columns.units.iter().map(unit).collect();
        let traits: Vec<TraitInfo> = (0u8..)
            .map(TraitNo)
            .zip(&catalog.traits)
            .map(|(at, t)| {
                let numbered = (0u8..).map(UnitNo).zip(&units);
                let members = numbered.filter(|(_, u)| u.traits.contains(&at));
                TraitInfo {
                    breakpoints: t.breakpoints.iter().map(|&n| n as u8).collect(),
                    unique: t.unique,
                    counts_stars: t.id == STAR_COUNTED,
                    members: Units::of(&members.map(|(u, _)| u).collect::<Vec<_>>()),
                }
            })
            .collect();
        let shared = (0u8..).map(TraitNo).zip(&traits).filter(|(_, t)| !t.unique);
        let steps = shared.flat_map(|(of, t)| {
            let counts = t.breakpoints.iter();
            counts.map(move |&count| Step { of, count })
        });
        let comps = boards.comps.iter();
        let mut index = Self {
            comps: comps.map(|c| CompInfo::of(boards, &units, c)).collect(),
            steps: steps.collect(),
            items: boards.columns.items.len(),
            scores: Scores::new(boards, &units),
            sets: Kept::within(SETS, Set::size),
            counts: Kept::within(COUNTS, |counts| size_of_val(&counts[..])),
            units,
            traits,
            ..Self::default()
        };
        index.on = Things::read(boards, &index);
        index
    }

    /// `None` for a step of one champion's own trait.
    pub(super) fn code(&self, thing: Thing) -> Option<u16> {
        let units = self.units.len();
        let at = match thing {
            Thing::Unit(u) => usize::from(u.0),
            Thing::Item(i) => units + usize::from(i.0),
            Thing::Step(step) => units + self.items + self.steps.iter().position(|s| *s == step)?,
        };
        Some(at as u16)
    }

    pub(super) fn thing(&self, code: usize) -> Thing {
        let (units, items) = (self.units.len(), self.items);
        if code < units {
            Thing::Unit(UnitNo(code as u8))
        } else if code < units + items {
            Thing::Item(ItemNo((code - units) as u8))
        } else {
            Thing::Step(self.steps[code - units - items])
        }
    }

    /// How many different things there are.
    pub(super) fn codes(&self) -> usize {
        self.units.len() + self.items + self.steps.len()
    }

    pub(super) fn trait_info(&self, t: TraitNo) -> &TraitInfo {
        &self.traits[usize::from(t.0)]
    }

    pub(super) fn unit_info(&self, u: UnitNo) -> &UnitInfo {
        &self.units[usize::from(u.0)]
    }

    pub(super) fn comp_info(&self, comp: CompNo) -> &CompInfo {
        &self.comps[usize::from(comp.0)]
    }
}
