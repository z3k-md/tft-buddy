//! Explorer's table: everything on the ranked boards some filters leave, each with how its boards
//! really placed beside the estimate every search shows.
//!
//! Unlike a search ([`super`]) it leaves nothing out for being rare or common, so the player sorts
//! it. `average`, `top4` and `win` are plain counts. `adjusted` is what [`super::sets`] makes of
//! them, so what only late boards reach gets no credit there for being late.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

use serde::{Deserialize, Serialize};
use thiserror::Error;

use super::super::Boards;
use super::super::items::distinct;
use super::super::numbers::{ItemNo, UnitNo};
use super::index::{STARS, starred};
use super::levels::{LevelCell, Levels};
use super::sets::{Atom, Set, Starred, Sum};
use super::{MIN_BOARDS, Term, rounded};

/// The most filters at once, and the most terms in one: all that a search's components can make.
const MAX_FILTERS: usize = 16;
const MAX_ANY: usize = 16;
/// Tallies kept to answer the next question faster.
const KEPT: usize = 200;
/// Item numbers are a byte.
const ITEMS: usize = 255;

/// Boards with any of these terms, or for `without`, with none of them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Filter {
    pub any: Vec<Term>,
    #[serde(default)]
    pub without: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
#[error("Explorer takes at most {MAX_FILTERS} filters, of {MAX_ANY} each.")]
pub struct TooManyFilters;

/// The boards every filter leaves, and what is on them. The rows are in no order, and one on fewer
/// than [`MIN_BOARDS`] is left out.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Table {
    pub total: Finishes,
    /// How every board there is placed, whatever is asked: what an average is good or bad beside.
    pub overall: Option<f64>,
    /// Really placed, at each of [`Levels::EACH`], whichever were asked about.
    pub levels: Vec<LevelCell>,
    /// Champions at two stars or better, as a filter starts, and at each star.
    pub units: Vec<TableRow>,
    pub stars: Vec<TableRow>,
    /// Items on anyone.
    pub items: Vec<TableRow>,
    /// Items on each champion a filter asks for.
    pub held: Vec<HeldRows>,
    /// Traits at a breakpoint, and no further.
    pub traits: Vec<TableRow>,
    /// By the comp's key; an empty one for the boards of no comp.
    pub comps: Vec<TableRow>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct HeldRows {
    pub unit_id: String,
    pub rows: Vec<TableRow>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TableRow {
    pub id: String,
    /// A champion's star, or a trait's breakpoint.
    pub at: Option<u8>,
    /// Who holds the item most.
    pub holder: Option<String>,
    #[serde(flatten)]
    pub finishes: Finishes,
}

/// How some boards placed.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize)]
pub struct Finishes {
    pub boards: u32,
    /// These are `None` on too few boards.
    pub average: Option<f64>,
    pub adjusted: Option<f64>,
    /// Shares of the boards.
    pub top4: f64,
    pub win: f64,
}

/// Boards counted both ways.
#[derive(Debug, Clone, Copy, Default)]
struct Count {
    sum: Sum,
    places: u32,
    top4: u32,
    wins: u32,
}

impl Count {
    fn add(&mut self, place: u8, (comp, own): (f64, f64)) {
        self.sum.add(comp, own);
        self.places += u32::from(place);
        self.top4 += u32::from(place <= 4);
        self.wins += u32::from(place == 1);
    }

    fn finishes(&self, adjusted: Option<f64>) -> Finishes {
        let boards = self.sum.n;
        let share = |n: u32| f64::from(n) / f64::from(boards.max(1));
        let enough = boards >= MIN_BOARDS;
        Finishes {
            boards,
            average: rounded(enough.then(|| share(self.places))),
            adjusted: rounded(adjusted).filter(|_| enough),
            top4: share(self.top4),
            win: share(self.wins),
        }
    }
}

type Counts = Arc<Vec<Count>>;
/// By the set's levels and terms, and whose items for what one champion holds.
type Key = (Levels, Vec<Atom>, Option<UnitNo>);

/// Counted before, and when each was last asked for.
#[derive(Debug, Default)]
pub(super) struct KeptCounts(Mutex<Kept>);

#[derive(Debug, Default)]
struct Kept {
    counts: HashMap<Key, (Counts, u64)>,
    asks: u64,
}

impl KeptCounts {
    fn get(&self, key: Key, count: impl FnOnce() -> Vec<Count>) -> Counts {
        let lock = || self.0.lock().unwrap_or_else(PoisonError::into_inner);
        {
            let mut kept = lock();
            kept.asks += 1;
            let now = kept.asks;
            if let Some((counts, last)) = kept.counts.get_mut(&key) {
                *last = now;
                return counts.clone();
            }
        }
        let counts = Arc::new(count());
        let mut kept = lock();
        let now = kept.asks;
        let kept = &mut kept.counts;
        // The one not asked for the longest makes room.
        while kept.len() >= KEPT
            && let Some((oldest, _)) = kept.iter().min_by_key(|(_, (_, last))| *last)
        {
            let oldest = oldest.clone();
            kept.remove(&oldest);
        }
        kept.insert(key, (counts.clone(), now));
        counts
    }
}

/// Where each thing's count is: champions at two stars or better, each star, items, then trait
/// steps.
struct Places {
    units: usize,
    steps: usize,
}

impl Places {
    fn star(&self, unit: UnitNo, star: u8) -> usize {
        self.units + starred(unit, star)
    }

    fn item(&self, item: ItemNo) -> usize {
        self.units * (1 + STARS) + usize::from(item.0)
    }

    fn step(&self, at: usize) -> usize {
        self.units * (1 + STARS) + ITEMS + at
    }

    fn all(&self) -> usize {
        self.step(self.steps)
    }
}

/// The boards the filters leave, and what counting something more of them starts from.
struct Asked<'a> {
    set: &'a Set,
    /// By [`Places`], of the set, of every board there, and of each of its terms alone.
    here: Counts,
    every: Counts,
    each: Vec<Counts>,
}

/// `atoms` in order, each once, less any that is `needless` beside another.
fn without_needless(mut atoms: Vec<Atom>, needless: impl Fn(&Atom, &Atom) -> bool) -> Vec<Atom> {
    atoms.sort_unstable();
    atoms.dedup();
    let mut at = 0;
    while at < atoms.len() {
        let mut others = atoms.iter().enumerate().filter(|(other, _)| *other != at);
        if others.any(|(_, other)| needless(&atoms[at], other)) {
            atoms.remove(at);
        } else {
            at += 1;
        }
    }
    atoms
}

/// Any of `atoms`: one of them alone when it takes in the rest.
fn any_of(atoms: Vec<Atom>) -> Atom {
    let mut any = without_needless(atoms, Atom::implies);
    if any.len() == 1 {
        any.remove(0)
    } else {
        Atom::Any(any)
    }
}

impl Boards {
    /// The boards that every one of `filters` leaves and that ended at `levels`.
    pub fn table(&self, filters: &[Filter], levels: Levels) -> Result<Table, TooManyFilters> {
        let _span = buddy_perf::span("boards.table");
        let atoms = self.filter_atoms(filters)?;
        let set = self.set(levels, &atoms);
        let mut whole = Count::default();
        for &b in &set.boards {
            whole.add(self.finish(b).place, self.explorer.parts(&set.from, b));
        }
        let mut table = Table {
            total: whole.finishes(set.average),
            overall: rounded(self.every(Levels::default()).average),
            levels: self.levels_placed(&atoms),
            ..Table::default()
        };
        if set.len() < MIN_BOARDS as usize {
            return Ok(table);
        }
        let asked = self.asked(&set, None);
        let places = self.places();
        let units = (0..places.units).map(|at| UnitNo(at as u8));
        for unit in units {
            let better = Starred {
                unit,
                star: 2,
                exact: false,
            };
            let id = self.unit_id(unit);
            table.units.extend(self.row(
                &asked,
                usize::from(unit.0),
                &Atom::Unit(better),
                (id, None),
            ));
            for star in 1..=STARS as u8 {
                let exact = Starred {
                    star,
                    exact: true,
                    ..better
                };
                let at = places.star(unit, star);
                table
                    .stars
                    .extend(self.row(&asked, at, &Atom::Unit(exact), (id, Some(star))));
            }
        }
        for (at, step) in self.explorer.steps.iter().enumerate() {
            let named = (self.trait_id(step.of), Some(step.count));
            let row = self.row(&asked, places.step(at), &Atom::Step(*step), named);
            table.traits.extend(row);
        }
        let items: Vec<ItemNo> = self
            .item_numbers()
            .filter(|&i| asked.here[places.item(i)].sum.n >= MIN_BOARDS)
            .collect();
        let holders = self.usual_holders(&set, &items);
        for (&item, holder) in items.iter().zip(holders) {
            let named = (self.item_id(item), None);
            let row = self.row(&asked, places.item(item), &Atom::Item(item, 1), named);
            table.items.extend(row.map(|row| TableRow {
                holder: holder.map(|u| self.unit_id(u).to_owned()),
                ..row
            }));
        }
        for unit in self.asked_for(&atoms) {
            let asked = self.asked(&set, Some(unit));
            let row = |item: ItemNo| {
                let held = Atom::Held(unit, item, 1);
                let named = (self.item_id(item), None);
                self.row(&asked, usize::from(item.0), &held, named)
            };
            table.held.push(HeldRows {
                unit_id: self.unit_id(unit).to_owned(),
                rows: self.item_numbers().filter_map(row).collect(),
            });
        }
        table.comps = self.comps_placed(&set);
        Ok(table)
    }

    fn filter_atoms(&self, filters: &[Filter]) -> Result<Vec<Atom>, TooManyFilters> {
        if filters.len() > MAX_FILTERS || filters.iter().any(|f| f.any.len() > MAX_ANY) {
            return Err(TooManyFilters);
        }
        let (without, with): (Vec<&Filter>, Vec<&Filter>) = filters
            .iter()
            .filter(|f| !f.any.is_empty())
            .partition(|f| f.without);
        let wanted = |filter: &&Filter| {
            // The same item asked for twice is two of it, as in a search.
            let same = match filter.any[..] {
                [_] => with.iter().filter(|f| *f == filter).count(),
                _ => 1,
            };
            let any = filter.any.iter();
            any_of(any.map(|t| self.atom(t, same as u8, &[])).collect())
        };
        let mut atoms: Vec<Atom> = with.iter().map(wanted).collect();
        // Without one and without another is without either: one thing, however it's asked.
        let none: Vec<Atom> = without
            .iter()
            .flat_map(|f| &f.any)
            .map(|t| self.atom(t, 1, &[]))
            .collect();
        if !none.is_empty() {
            atoms.push(Atom::Not(Box::new(any_of(none))));
        }
        // The same games are the same answer, however many filters say so.
        Ok(without_needless(atoms, |atom, other| other.implies(atom)))
    }

    fn item_numbers(&self) -> impl Iterator<Item = ItemNo> + use<> {
        (0..self.columns.items.len()).map(|at| ItemNo(at as u8))
    }

    fn places(&self) -> Places {
        Places {
            units: self.columns.units.len(),
            steps: self.explorer.steps.len(),
        }
    }

    /// The champions the terms ask to be there.
    fn asked_for(&self, atoms: &[Atom]) -> Vec<UnitNo> {
        fn units(atom: &Atom) -> Vec<UnitNo> {
            match atom {
                Atom::Unit(u) => vec![u.unit],
                Atom::Held(unit, ..) => vec![*unit],
                Atom::Any(any) => any.iter().flat_map(units).collect(),
                _ => vec![],
            }
        }
        let mut all: Vec<UnitNo> = atoms.iter().flat_map(units).collect();
        all.sort_unstable();
        all.dedup();
        all
    }

    fn asked<'a>(&self, set: &'a Set, on: Option<UnitNo>) -> Asked<'a> {
        let counts = |atoms: &[Atom]| self.counts(&self.set(set.levels, atoms), on);
        Asked {
            here: self.counts(set, on),
            every: counts(&[]),
            each: set
                .atoms
                .iter()
                .map(|a| counts(std::slice::from_ref(a)))
                .collect(),
            set,
        }
    }

    /// Everything on the set's boards by [`Places`], or by number the items `on` one champion.
    fn counts(&self, set: &Set, on: Option<UnitNo>) -> Counts {
        // What a champion holds is the same whether or not it's asked for.
        let there = |a: &Atom| matches!(a, Atom::Unit(u) if Some(u.unit) == on && u.is_any());
        let atoms = set.atoms.iter().filter(|a| !there(a)).cloned().collect();
        let key = (set.levels, atoms, on);
        self.explorer.counts.get(key, || match on {
            Some(unit) => self.count_held(set, unit),
            None => self.count_all(set),
        })
    }

    fn count_all(&self, set: &Set) -> Vec<Count> {
        let index = &self.explorer;
        let places = self.places();
        let mut counts = vec![Count::default(); places.all()];
        for &b in &set.boards {
            let place = self.finish(b).place;
            let parts = index.parts(&set.from, b);
            let (things, stars) = index.things_and_stars_on(b);
            for star in stars.iter().map(|at| usize::from(*at)) {
                if star % STARS > 0 {
                    counts[star / STARS].add(place, parts);
                }
                counts[places.units + star].add(place, parts);
            }
            // Items and steps are numbered here as they are there, after the champions.
            for thing in things.iter().map(|at| usize::from(*at)) {
                if let Some(at) = thing.checked_sub(places.units) {
                    counts[places.item(ItemNo(0)) + at].add(place, parts);
                }
            }
        }
        counts
    }

    fn count_held(&self, set: &Set, unit: UnitNo) -> Vec<Count> {
        let mut counts = vec![Count::default(); ITEMS];
        let mut held: Vec<ItemNo> = Vec::new();
        let holding = &self.explorer.holding[usize::from(unit.0)];
        let count = |b| {
            held.clear();
            for copy in self.copies_of(b).filter(|c| c.unit == unit) {
                held.extend(copy.items);
            }
            let place = self.finish(b).place;
            let parts = self.explorer.parts(&set.from, b);
            for item in distinct(&held) {
                counts[usize::from(item.0)].add(place, parts);
            }
        };
        if set.is_many(self.len()) {
            set.mask(self.len()).and(holding).for_each(count);
        } else {
            let there = set.boards.iter().copied().filter(|&b| holding.has(b));
            there.for_each(count);
        }
        counts
    }

    /// `None` on too few boards. Its estimate is what a filter for it would make of all of them, so
    /// a filter that `thing` is a closer look at doesn't count beside it.
    fn row(
        &self,
        asked: &Asked,
        at: usize,
        thing: &Atom,
        (id, step): (&str, Option<u8>),
    ) -> Option<TableRow> {
        let on = &asked.here[at];
        if on.sum.n < MIN_BOARDS {
            return None;
        }
        let set = asked.set;
        let adjusted = if set.atoms.iter().any(|a| a.implies(thing)) {
            set.average
        } else {
            let each = asked.each.iter().map(|counts| counts[at].sum);
            let every = asked.every[at].sum;
            let beside = |a: &Atom| !thing.implies(a);
            Some(self.with_more(set, beside, thing, on.sum, every, each))
        };
        Some(TableRow {
            id: id.to_owned(),
            at: step,
            holder: None,
            finishes: on.finishes(adjusted),
        })
    }

    fn levels_placed(&self, atoms: &[Atom]) -> Vec<LevelCell> {
        let anywhere = self.set(Levels::default(), atoms);
        let mut placed = [super::super::tally::Placed::default(); Levels::EACH.len()];
        for &b in &anywhere.boards {
            let level = self.level(b);
            if let Some(at) = Levels::EACH.iter().position(|l| l.has(level)) {
                placed[at].add(self.finish(b).place);
            }
        }
        placed.map(LevelCell::from).to_vec()
    }

    fn comps_placed(&self, set: &Set) -> Vec<TableRow> {
        // The last is of those with none.
        let mut counts = vec![Count::default(); self.comps.len() + 1];
        for &b in &set.boards {
            let comp = self.comp_of(b);
            let at = comp.map_or(self.comps.len(), |c| usize::from(c.0));
            let parts = self.explorer.parts(&set.from, b);
            counts[at].add(self.finish(b).place, parts);
        }
        let keys = self.comps.iter().map(|c| c.name.key.as_str()).chain([""]);
        let rows = keys.zip(&counts);
        rows.filter(|(_, on)| on.sum.n >= MIN_BOARDS)
            .map(|(key, on)| TableRow {
                id: key.to_owned(),
                at: None,
                holder: None,
                finishes: on.finishes(self.some_of(set, on.sum)),
            })
            .collect()
    }
}
