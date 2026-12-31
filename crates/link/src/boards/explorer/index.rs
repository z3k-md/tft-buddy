//! What every question to Explorer starts from, worked out once when the boards load.
//!
//! A board counts as its comp's average placement, plus how it did against that comp's boards at
//! the same level with as many items. So what only late boards reach gets no credit for being late.
//! Asked about some final levels only, a comp's average is that of its boards there ([`Baseline`]).

use std::sync::Arc;

use buddy_set::{Catalog, Role, STAR_COUNTED};

use super::super::numbers::{BoardNo, CompNo, ItemNo, UnitNo};
use super::super::tally::{Finish, Placed};
use super::super::units::Units;
use super::super::{Boards, items, run};
use super::UnitSpecial;
use super::kept::Kept;
use super::levels::Levels;
use super::sets::{Atom, Mask, Set, Starred};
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
}

#[derive(Debug)]
pub(super) struct TraitInfo {
    pub breakpoints: Vec<u8>,
    /// One champion's own: it has no depths to compare.
    pub unique: bool,
    /// Counts its champions' stars, not the champions.
    pub counts_stars: bool,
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
#[derive(Debug, Default)]
pub(super) struct CompInfo {
    /// The trait it's named after.
    pub own: Option<TraitNo>,
    /// The level most of its top fours end at.
    pub level: u8,
    /// The cheap carry most of its top fours have at three stars.
    pub reroll: Option<UnitNo>,
    /// That one, or else who has three items most often, a tank only when nobody else does.
    pub carry: Option<UnitNo>,
}

/// What the boards of some final levels start from.
#[derive(Debug)]
pub(super) struct Baseline {
    /// Of all of them.
    pub average: f64,
    /// By [`Index::group`], its comp's average.
    comps: Vec<f64>,
}

#[derive(Debug, Default)]
pub(in super::super) struct Index {
    pub(super) units: Vec<UnitInfo>,
    pub(super) traits: Vec<TraitInfo>,
    pub(super) comps: Vec<CompInfo>,
    /// Every step of the traits that aren't one champion's own.
    pub(super) steps: Vec<Step>,
    /// By group and final level, how its boards placed.
    placed: Vec<[Placed; LEVELS]>,
    baselines: Kept<Levels, Baseline>,
    // By board.
    /// Its comp, twice over, and one more for the side of it that rerolls.
    group: Vec<u16>,
    /// How it did against its comp's boards alike in level and items.
    own_part: Vec<f32>,
    /// The step its comp's own trait is at; 0 for none.
    pub(super) depth: Vec<u8>,
    /// Where its things end in `things`.
    pub(super) things_end: Vec<u32>,
    /// Everything on it, each once, numbered as [`Index::code`] does.
    pub(super) things: Vec<u16>,
    /// How many champions are on it. Their best stars come after its things, as [`starred`] counts.
    champions: Vec<u8>,
    /// By champion, the boards with it, and those where it holds something.
    pub(super) with: Vec<Mask>,
    pub(super) holding: Vec<Mask>,
    pub(super) sets: Kept<(Levels, Vec<Atom>), Set>,
    pub(super) counts: Kept<CountsOf, Vec<Count>>,
    /// By item number, what each adds on a champion, over all the boards.
    pub(super) item_worth: Kept<Starred, Vec<f64>>,
    /// The artifacts and radiants on a champion, over all the boards.
    pub(super) special: Kept<Starred, UnitSpecial>,
}

/// Three is four too.
pub(super) const STARS: usize = 3;

/// A champion at a star, by one number.
pub(super) fn starred(unit: UnitNo, star: u8) -> usize {
    usize::from(unit.0) * STARS + usize::from(star.clamp(1, 3)) - 1
}

/// Every board's placement, on average, where there are none to ask.
const AVERAGE: f64 = 4.5;
/// Final levels are below this; the few past it count as the last.
const LEVELS: usize = 13;

impl Index {
    pub(super) fn code(&self, thing: Thing) -> Option<u16> {
        let units = self.units.len();
        let at = match thing {
            Thing::Unit(u) => usize::from(u.0),
            Thing::Item(i) => units + usize::from(i.0),
            Thing::Step(step) => {
                units + self.items() + self.steps.iter().position(|s| *s == step)?
            }
        };
        Some(at as u16)
    }

    pub(super) fn thing(&self, code: usize) -> Thing {
        let (units, items) = (self.units.len(), self.items());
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
        self.units.len() + self.items() + self.steps.len()
    }

    /// Item numbers are a byte, so all of them have a code.
    fn items(&self) -> usize {
        usize::from(u8::MAX)
    }

    pub(super) fn trait_info(&self, t: TraitNo) -> &TraitInfo {
        &self.traits[usize::from(t.0)]
    }

    pub(super) fn unit_info(&self, u: UnitNo) -> &UnitInfo {
        &self.units[usize::from(u.0)]
    }

    pub(super) fn things_on(&self, b: BoardNo) -> &[u16] {
        self.things_and_stars_on(b).0
    }

    /// Everything on it, and by [`starred`], its champions' best stars.
    pub(super) fn things_and_stars_on(&self, b: BoardNo) -> (&[u16], &[u16]) {
        let all = &self.things[run(&self.things_end, b)];
        all.split_at(all.len() - usize::from(self.champions[b.0 as usize]))
    }

    pub fn of(boards: &Boards) -> Self {
        let mut index = Self::catalog(boards);
        index.count_things(boards);
        index.place(boards);
        index.sum_up_comps(boards);
        index
    }

    fn catalog(boards: &Boards) -> Self {
        /// Bytes kept of the sets and of what a table counts on them: the last few dozen questions
        /// about most of the boards, or hundreds about fewer.
        const SETS: usize = 64 << 20;
        const COUNTS: usize = 6 << 20;
        let catalog = &boards.catalog;
        let number = |id: &String| TraitNo::of(catalog, id);
        let units: Vec<UnitInfo> = boards
            .columns
            .units
            .iter()
            .map(|id| {
                let known = catalog.unit(id);
                known.map_or_else(UnitInfo::default, |u| UnitInfo {
                    cost: u.cost,
                    tank: u.role == Role::Tank,
                    traits: u.traits.iter().filter_map(number).collect(),
                })
            })
            .collect();
        let traits: Vec<TraitInfo> = (0u8..)
            .zip(&catalog.traits)
            .map(|(at, t)| {
                let with = (0u8..)
                    .zip(&units)
                    .filter(|(_, u)| u.traits.contains(&TraitNo(at)));
                let members: Vec<UnitNo> = with.map(|(u, _)| UnitNo(u)).collect();
                TraitInfo {
                    breakpoints: t.breakpoints.iter().map(|&n| n as u8).collect(),
                    unique: t.unique,
                    counts_stars: t.id == STAR_COUNTED,
                    members: Units::of(&members),
                }
            })
            .collect();
        let steps = (0u8..).zip(&traits).filter(|(_, t)| !t.unique);
        let steps = steps
            .flat_map(|(at, t)| {
                let of = TraitNo(at);
                t.breakpoints.iter().map(move |&count| Step { of, count })
            })
            .collect();
        let comps = boards.comps.iter().map(|comp| {
            let named = (0u8..).zip(&catalog.traits);
            let named = named.filter(|(_, t)| comp.name.name.starts_with(&t.name));
            CompInfo {
                own: named
                    .max_by_key(|(_, t)| t.name.len())
                    .map(|(at, _)| TraitNo(at)),
                ..CompInfo::default()
            }
        });
        Self {
            comps: comps.collect(),
            units,
            traits,
            steps,
            sets: Kept::within(SETS, Set::size),
            counts: Kept::within(COUNTS, |counts| size_of_val(&counts[..])),
            ..Self::default()
        }
    }

    /// What is on each board.
    fn count_things(&mut self, boards: &Boards) {
        let gives: Vec<Option<TraitNo>> = boards
            .columns
            .items
            .iter()
            .map(|id| {
                let gives = boards.catalog.item(id)?.grants_trait.as_ref()?;
                TraitNo::of(&boards.catalog, gives)
            })
            .collect();
        // Where each step's code is, to look up once a board.
        let step_codes: Vec<Vec<(u8, u16)>> = (0u8..)
            .zip(&self.traits)
            .map(|(at, t)| {
                let of = TraitNo(at);
                let coded = t.breakpoints.iter().filter_map(|&count| {
                    Some((count, self.code(Thing::Step(Step { of, count }))?))
                });
                coded.collect()
            })
            .collect();
        let first_item = self.units.len() as u16;
        let mut counts = vec![0u8; self.traits.len()];
        self.things.reserve(boards.columns.unit.len() * 3);
        self.with = vec![Mask::new(boards.len()); self.units.len()];
        self.holding = self.with.clone();
        // By champion, its best star on the board at hand.
        let mut best = [0u8; 256];
        for b in boards.all() {
            counts.fill(0);
            let units = Units::of(boards.units_of(b));
            for copy in boards.copies_of(b) {
                let at = usize::from(copy.unit.0);
                self.with[at].insert(b);
                if !copy.items.is_empty() {
                    self.holding[at].insert(b);
                }
                best[at] = best[at].max(copy.star);
            }
            for unit in units.iter() {
                let at = usize::from(unit.0);
                for t in &self.units[at].traits {
                    counts[usize::from(t.0)] += if self.trait_info(*t).counts_stars {
                        best[at]
                    } else {
                        1
                    };
                }
                if best[at] >= self.units[at].usual_star() {
                    self.things.push(u16::from(unit.0));
                }
            }
            for item in items::distinct(boards.items_of(b)) {
                self.things.push(first_item + u16::from(item.0));
            }
            for item in boards.items_of(b) {
                if let Some(t) = gives[usize::from(item.0)] {
                    counts[usize::from(t.0)] += 1;
                }
            }
            for (codes, &n) in step_codes.iter().zip(&counts) {
                if n > 0
                    && let Some(&(_, code)) = codes.iter().rev().find(|(step, _)| *step <= n)
                {
                    self.things.push(code);
                }
            }
            self.champions.push(units.len() as u8);
            for unit in units.iter() {
                let star = std::mem::take(&mut best[usize::from(unit.0)]);
                self.things.push(starred(unit, star) as u16);
            }
            self.things_end.push(self.things.len() as u32);
            let own = boards
                .comp_of(b)
                .and_then(|c| self.comps[usize::from(c.0)].own);
            let depth = own.map_or(0, |t| self.trait_info(t).reached(counts[usize::from(t.0)]));
            self.depth.push(depth);
        }
    }

    /// What each board counts as. Where a comp doesn't usually reroll, its boards with a cheap
    /// three-star carry are compared among themselves: they stay at level 7 on purpose, and the
    /// comp's others at that level are there because they lost.
    fn place(&mut self, boards: &Boards) {
        const CELLS: usize = super::super::tally::Cell::COUNT;
        let no_comp = boards.comps.len();
        let comp = |b| boards.comp_of(b).map_or(no_comp, |c| usize::from(c.0));
        let rerolls = |b| {
            boards.copies_of(b).any(|c| {
                let cheap = (1..=3).contains(&self.unit_info(c.unit).cost);
                cheap && c.star >= 3 && boards.finished(c.items)
            })
        };
        // Per comp, the boards that don't and those that do.
        let mut sides: Vec<(usize, bool)> = boards.all().map(|b| (comp(b), rerolls(b))).collect();
        let mut many = vec![[0u32; 2]; no_comp + 1];
        for &(comp, side) in &sides {
            many[comp][usize::from(side)] += 1;
        }
        for (comp, side) in &mut sides {
            let [without, with] = many[*comp];
            *side &= with <= without;
        }
        let mut cells = vec![Placed::default(); (no_comp + 1) * 2 * CELLS];
        self.placed = vec![[Placed::default(); LEVELS]; (no_comp + 1) * 2];
        let level = |b| usize::from(boards.level(b)).min(LEVELS - 1);
        for (b, (comp, side)) in boards.all().zip(sides) {
            let group = comp * 2 + usize::from(side);
            self.group.push(group as u16);
            let Finish { cell, place } = boards.finish(b);
            cells[group * CELLS + cell.index()].add(place);
            self.placed[group][level(b)].add(place);
        }
        for (b, &group) in boards.all().zip(&self.group) {
            let Finish { cell, place } = boards.finish(b);
            let alike = cells[usize::from(group) * CELLS + cell.index()].average();
            let own = f64::from(place) - alike.unwrap_or(AVERAGE);
            self.own_part.push(own as f32);
        }
    }

    /// What boards that ended at `levels` start from.
    pub(super) fn baseline(&self, levels: Levels) -> Arc<Baseline> {
        /// Boards of the whole comp's average that a side of it is moved towards that by.
        const SIDE: f64 = 100.0;
        self.baselines.get(levels, |levels| {
            let placed: Vec<Placed> = self
                .placed
                .iter()
                .map(|by_level| {
                    let there = (0u8..).zip(by_level).filter(|(l, _)| levels.has(*l));
                    there.map(|(_, placed)| *placed).sum()
                })
                .collect();
            let average = |placed: Placed| placed.average().unwrap_or(AVERAGE);
            let comps = placed.as_chunks::<2>().0.iter().flat_map(|comp| {
                let (main, side) = (comp[0], comp[1]);
                let all = average(comp.iter().copied().sum());
                let theirs = f64::from(side.places) + SIDE * all;
                [average(main), theirs / (f64::from(side.boards) + SIDE)]
            });
            Baseline {
                average: average(placed.iter().copied().sum()),
                comps: comps.collect(),
            }
        })
    }

    /// A board's two parts: what its comp averages, and how it did against that comp's boards alike.
    pub(super) fn parts(&self, from: &Baseline, b: BoardNo) -> (f64, f64) {
        let at = b.0 as usize;
        let comp = from.comps[usize::from(self.group[at])];
        (comp, self.own_part[at].into())
    }

    fn sum_up_comps(&mut self, boards: &Boards) {
        for (at, comp) in boards.comps.iter().enumerate() {
            let mut levels = [0u32; 256];
            let mut three = vec![0u32; self.units.len()];
            let mut carries = vec![0u32; self.units.len()];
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
            let reroll = (0..self.units.len())
                .filter(|&u| (1..=3).contains(&self.units[u].cost) && share(u) >= 0.6)
                .map(|u| (u, f64::from(carries[u]) * share(u)))
                .filter(|&(_, weight)| weight > 0.0)
                .max_by(|a, b| a.1.total_cmp(&b.1))
                .map(|(u, _)| UnitNo(u as u8));
            let level = (0..=u8::MAX).rev().max_by_key(|&l| levels[usize::from(l)]);
            let usual = (0..self.units.len())
                .filter(|&u| carries[u] > 0)
                .max_by_key(|&u| (!self.units[u].tank, carries[u]));
            let info = &mut self.comps[at];
            info.reroll = reroll;
            info.carry = reroll.or(usual.map(|u| UnitNo(u as u8)));
            info.level = level.unwrap_or_default();
        }
    }

    pub(super) fn comp_info(&self, comp: CompNo) -> &CompInfo {
        &self.comps[usize::from(comp.0)]
    }
}
