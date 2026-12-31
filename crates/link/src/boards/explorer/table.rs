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
use super::super::numbers::{BoardNo, ItemNo, UnitNo};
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
/// Three is four too.
const STARS: usize = 3;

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
    /// Really placed, at each of [`Levels::EACH`], whichever were asked about.
    pub levels: Vec<LevelCell>,
    /// Champions at any star, and at each.
    pub units: Vec<TableRow>,
    pub stars: Vec<TableRow>,
    /// Items on anyone.
    pub items: Vec<TableRow>,
    /// Items on each champion a filter asks for.
    pub held: Vec<HeldRows>,
    /// Traits at a breakpoint, and no further.
    pub traits: Vec<TableRow>,
    /// By the comp's key.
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

/// Counted before.
#[derive(Debug, Default)]
pub(super) struct KeptCounts(Mutex<HashMap<Key, Counts>>);

impl KeptCounts {
    fn get(&self, key: Key, count: impl FnOnce() -> Vec<Count>) -> Counts {
        let lock = || self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(counts) = lock().get(&key) {
            return counts.clone();
        }
        let counts = Arc::new(count());
        let mut kept = lock();
        if kept.len() >= KEPT {
            kept.clear();
        }
        kept.insert(key, counts.clone());
        counts
    }
}

/// Where each thing's count is: champions, their stars, items, then trait steps.
struct Places {
    units: usize,
    steps: usize,
}

impl Places {
    fn star(&self, unit: UnitNo, star: u8) -> usize {
        self.units + usize::from(unit.0) * STARS + usize::from(star.clamp(1, 3)) - 1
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
        let atoms = self.filter_atoms(filters)?;
        let set = self.set(levels, &atoms);
        let mut whole = Count::default();
        for &b in &set.boards {
            whole.add(self.finish(b).place, self.explorer.parts(&set.from, b));
        }
        let mut table = Table {
            total: whole.finishes(set.average),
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
            let any = Starred {
                unit,
                star: 1,
                exact: false,
            };
            let id = self.unit_id(unit);
            table
                .units
                .extend(self.row(&asked, usize::from(unit.0), &Atom::Unit(any), (id, None)));
            for star in 1..=STARS as u8 {
                let exact = Starred {
                    star,
                    exact: true,
                    ..any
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
        let key = (set.levels, set.atoms.clone(), on);
        self.explorer.counts.get(key, || match on {
            Some(unit) => self.count_held(set, unit),
            None => self.count_all(set),
        })
    }

    fn count_all(&self, set: &Set) -> Vec<Count> {
        let index = &self.explorer;
        let places = self.places();
        let mut counts = vec![Count::default(); places.all()];
        // Steps come last among a board's things.
        let first_step = index.codes() - index.steps.len();
        let mut stars: Vec<(UnitNo, u8)> = Vec::new();
        for &b in &set.boards {
            let place = self.finish(b).place;
            let parts = index.parts(&set.from, b);
            stars.clear();
            for copy in self.copies_of(b) {
                match stars.iter_mut().find(|(unit, _)| *unit == copy.unit) {
                    Some((_, best)) => *best = copy.star.max(*best),
                    None => stars.push((copy.unit, copy.star)),
                }
            }
            for &(unit, star) in &stars {
                counts[usize::from(unit.0)].add(place, parts);
                counts[places.star(unit, star)].add(place, parts);
            }
            for item in distinct(self.items_of(b)) {
                counts[places.item(item)].add(place, parts);
            }
            for &code in index.things_on(b) {
                if let Some(at) = usize::from(code).checked_sub(first_step) {
                    counts[places.step(at)].add(place, parts);
                }
            }
        }
        counts
    }

    fn count_held(&self, set: &Set, unit: UnitNo) -> Vec<Count> {
        let mut counts = vec![Count::default(); ITEMS];
        let mut held: Vec<ItemNo> = Vec::new();
        for &b in &set.boards {
            if !self.units_of(b).contains(&unit) {
                continue;
            }
            held.clear();
            for copy in self.copies_of(b).filter(|c| c.unit == unit) {
                held.extend(copy.items);
            }
            let place = self.finish(b).place;
            let parts = self.explorer.parts(&set.from, b);
            for item in distinct(&held) {
                counts[usize::from(item.0)].add(place, parts);
            }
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
            let beside = || {
                set.atoms
                    .iter()
                    .zip(&asked.each)
                    .filter(|(a, _)| !thing.implies(a))
            };
            let each = beside().map(|(_, counts)| counts[at].sum);
            let every = asked.every[at].sum;
            Some(if beside().count() == set.atoms.len() {
                self.with_more(set, thing, on.sum, every, each)
            } else {
                let atoms: Vec<Atom> = beside().map(|(a, _)| a.clone()).collect();
                let rest = self.set(set.levels, &atoms);
                self.with_more(&rest, thing, on.sum, every, each)
            })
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
        let mut counts = vec![Count::default(); self.comps.len()];
        let mut count = |b: BoardNo| {
            if let Some(comp) = self.comp_of(b) {
                let parts = self.explorer.parts(&set.from, b);
                counts[usize::from(comp.0)].add(self.finish(b).place, parts);
            }
        };
        set.boards.iter().for_each(|&b| count(b));
        let rows = self.comps.iter().zip(&counts);
        rows.filter(|(_, on)| on.sum.n >= MIN_BOARDS)
            .map(|(comp, on)| TableRow {
                id: comp.name.key.clone(),
                at: None,
                holder: None,
                finishes: on.finishes(self.some_of(set, on.sum)),
            })
            .collect()
    }
}
