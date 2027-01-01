//! Explorer's table: everything on the ranked boards some filters leave, each with how its boards
//! really placed beside the estimate every search shows.
//!
//! Unlike a search ([`super`]) it leaves nothing out for being rare or common, so the player sorts
//! it. `average`, `top4` and `win` are plain counts. `adjusted` is what [`super::sets`] makes of
//! them, so what only late boards reach gets no credit there for being late.

use std::sync::Arc;

use serde::{Deserialize, Serialize};
use thiserror::Error;
use ts_rs::TS;

use super::super::Boards;
use super::super::items::distinct;
use super::super::numbers::{ItemNo, UnitNo};
use super::super::tally::Placed;
use super::atom::{Atom, Starred};
use super::gains::HolderRow;
use super::index::{STARS, starred};
use super::levels::{LevelCell, Levels};
use super::score::{Score, Sum};
use super::sets::{More, Set};
use super::{MIN_BOARDS, Term, rounded};

/// The most filters at once, the most choices in one: all that a search's components can make, and
/// the most terms in a choice.
pub const MAX_FILTERS: usize = 16;
const MAX_ANY: usize = 16;
const MAX_ALL: usize = 16;

/// Boards that any of these is true of.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Filter {
    pub any: Vec<Choice>,
}

/// Boards that all of these are true of: a champion, say, and what they hold or don't.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Choice {
    pub all: Vec<Part>,
}

/// Boards with a term, or without it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Part {
    #[serde(flatten)]
    pub term: Term,
    #[serde(default)]
    pub without: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
#[error(
    "Explorer takes at most {MAX_FILTERS} filters, of {MAX_ANY} choices and {MAX_ALL} terms each."
)]
pub struct TooManyFilters;

/// The boards every filter leaves, and what is on them. The rows are in no order, and one on fewer
/// than [`MIN_BOARDS`] is left out.
#[derive(Debug, Clone, Default, PartialEq, Serialize, TS)]
pub struct Table {
    pub total: Finishes,
    /// How every board there is placed, whatever is asked: what an average is good or bad beside.
    pub overall: Option<f64>,
    /// Really placed, at each of [`Levels::EACH`], whichever were asked about.
    pub levels: Vec<LevelCell>,
    /// Champions at each star.
    pub stars: Vec<TableRow>,
    /// Items on anyone.
    pub items: Vec<TableRow>,
    /// Items on each champion a filter asks for.
    pub held: Vec<HeldRows>,
    /// Everyone who holds the items that filters ask for on anyone; none when they ask for none.
    pub holders: Vec<HolderRow>,
    /// Traits at a breakpoint, and no further.
    pub traits: Vec<TableRow>,
    /// By the comp's key; an empty one for the boards of no comp.
    pub comps: Vec<TableRow>,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
pub struct HeldRows {
    pub unit_id: String,
    pub rows: Vec<TableRow>,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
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
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, TS)]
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
pub(super) struct Count {
    sum: Sum,
    places: u32,
    top4: u32,
    wins: u32,
}

impl Count {
    fn add(&mut self, place: u8, score: Score) {
        self.sum.add(score);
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
            average: enough.then(|| rounded(share(self.places))),
            adjusted: adjusted.filter(|_| enough).map(rounded),
            top4: share(self.top4),
            win: share(self.wins),
        }
    }
}

/// What of some boards is counted. Each numbers its counts its own way, which [`Boards::place`]
/// knows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum Counted {
    /// Champions at each star, items on anyone and trait steps.
    Everything,
    /// The items one champion holds.
    HeldBy(UnitNo),
}

/// The set some counts are of, by its levels and terms.
pub(super) type CountsOf = (Levels, Vec<Atom>, Counted);

/// The boards the filters leave, and what counting something more of them starts from.
struct Asked<'a> {
    set: &'a Set,
    what: Counted,
    /// By [`Boards::place`], of the set, of every board there, and of each of its terms alone.
    here: Arc<Vec<Count>>,
    every: Arc<Vec<Count>>,
    each: Vec<Arc<Vec<Count>>>,
}

/// `atoms` in order, each once, less any that is `needless` beside another.
pub(super) fn without_needless(
    mut atoms: Vec<Atom>,
    needless: impl Fn(&Atom, &Atom) -> bool,
) -> Vec<Atom> {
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
        for (b, score) in self.scored(&set) {
            whole.add(self.finish(b).place, score);
        }
        let table = Table {
            total: whole.finishes(set.average()),
            overall: self.every(Levels::default()).average().map(rounded),
            levels: self.levels_placed(&atoms),
            ..Table::default()
        };
        if set.sum.n < MIN_BOARDS {
            return Ok(table);
        }
        let asked = self.asked(&set, Counted::Everything);
        let row = |thing: Atom| self.row(&asked, &thing);
        let units = (0..self.columns.units.len()).map(|at| UnitNo(at as u8));
        let stars = units.flat_map(|u| (1..=STARS).map(move |star| Starred::exactly(u, star)));
        let steps = self.explorer.steps.iter();
        let items = self.item_numbers().filter_map(|item| {
            Some(TableRow {
                holder: self.usual_holder(&set, item),
                ..row(Atom::Item(item, 1))?
            })
        });
        let held = self.asked_for(&atoms).into_iter().map(|unit| {
            let asked = self.asked(&set, Counted::HeldBy(unit));
            let row = |item| self.row(&asked, &Atom::Held(unit, item, 1));
            HeldRows {
                unit_id: self.unit_id(unit).to_owned(),
                rows: self.item_numbers().filter_map(row).collect(),
            }
        });
        Ok(Table {
            stars: stars.map(Atom::Unit).filter_map(row).collect(),
            items: items.collect(),
            held: held.collect(),
            holders: self.gains(filters, &set)?,
            traits: steps.map(|s| Atom::Step(*s)).filter_map(row).collect(),
            comps: self.comps_placed(&set),
            ..table
        })
    }

    pub(super) fn filter_atoms(&self, filters: &[Filter]) -> Result<Vec<Atom>, TooManyFilters> {
        let is_long =
            |f: &Filter| f.any.len() > MAX_ANY || f.any.iter().any(|c| c.all.len() > MAX_ALL);
        if filters.len() > MAX_FILTERS || filters.iter().any(is_long) {
            return Err(TooManyFilters);
        }
        let mut atoms = Vec::new();
        // Without one and without another is without either: one thing, however it's asked.
        let mut none = Vec::new();
        // What every board has to have, whichever filter says so.
        let mut sole = Vec::new();
        for filter in filters {
            match &filter.any[..] {
                [] => {}
                [only] => sole.extend(&only.all),
                any => atoms.push(any_of(any.iter().map(|c| self.choice(c)).collect())),
            }
        }
        for part in &sole {
            let list = if part.without { &mut none } else { &mut atoms };
            list.push(self.part(part, &sole));
        }
        if !none.is_empty() {
            atoms.push(Atom::Not(Box::new(any_of(none))));
        }
        // The same games are the same answer, however many filters say so.
        Ok(without_needless(atoms, |atom, other| other.implies(atom)))
    }

    /// A part's term, `among` those asked for with it: the same item twice is two of it, as in a
    /// search.
    fn part(&self, part: &Part, among: &[&Part]) -> Atom {
        let same = among.iter().filter(|p| **p == part).count();
        let same = if part.without { 1 } else { same as u8 };
        self.atom(&part.term, same, &[])
    }

    fn choice(&self, choice: &Choice) -> Atom {
        let among: Vec<&Part> = choice.all.iter().collect();
        let atoms = among.iter().map(|part| {
            let atom = self.part(part, &among);
            if part.without {
                Atom::Not(Box::new(atom))
            } else {
                atom
            }
        });
        let mut all = without_needless(atoms.collect(), |atom, other| other.implies(atom));
        if all.len() == 1 {
            all.remove(0)
        } else {
            Atom::All(all)
        }
    }

    fn item_numbers(&self) -> impl Iterator<Item = ItemNo> + use<> {
        (0..self.columns.items.len()).map(|at| ItemNo(at as u8))
    }

    /// The champions the terms ask to be there.
    fn asked_for(&self, atoms: &[Atom]) -> Vec<UnitNo> {
        fn units(atom: &Atom) -> Vec<UnitNo> {
            match atom {
                Atom::Unit(u) => vec![u.unit],
                Atom::Held(unit, ..) => vec![*unit],
                Atom::Any(some) | Atom::All(some) => some.iter().flat_map(units).collect(),
                _ => vec![],
            }
        }
        let mut all: Vec<UnitNo> = atoms.iter().flat_map(units).collect();
        all.sort_unstable();
        all.dedup();
        all
    }

    fn asked<'a>(&self, set: &'a Set, what: Counted) -> Asked<'a> {
        let counts = |atoms: &[Atom]| self.counts(&self.set(set.levels, atoms), what);
        Asked {
            here: self.counts(set, what),
            every: counts(&[]),
            each: set
                .atoms
                .iter()
                .map(|a| counts(std::slice::from_ref(a)))
                .collect(),
            set,
            what,
        }
    }

    /// Where the count of `thing` is among those of `what`: champions at each star, then items and
    /// trait steps as every set numbers them, or what one champion holds by item. `None` when it
    /// isn't counted there.
    fn place(&self, what: Counted, thing: &Atom) -> Option<usize> {
        match (what, thing) {
            (Counted::Everything, Atom::Unit(u)) => Some(starred(u.unit, u.star)),
            (Counted::Everything, _) => Some(self.stars() + usize::from(self.code_of(thing)?)),
            (Counted::HeldBy(unit), Atom::Held(by, item, 1)) if *by == unit => {
                Some(usize::from(item.0))
            }
            (Counted::HeldBy(_), _) => None,
        }
    }

    fn stars(&self) -> usize {
        self.columns.units.len() * usize::from(STARS)
    }

    /// `what` is on the set's boards, by [`Boards::place`].
    fn counts(&self, set: &Set, what: Counted) -> Arc<Vec<Count>> {
        // What a champion holds is the same whether or not it's asked for.
        let there = |a: &Atom| {
            let unit = a.unit().filter(|u| u.is_any());
            unit.is_some_and(|u| what == Counted::HeldBy(u.unit))
        };
        let atoms = set.atoms.iter().filter(|a| !there(a)).cloned().collect();
        let counts = &self.explorer.counts;
        counts.get((set.levels, atoms, what), |_| match what {
            Counted::HeldBy(unit) => self.count_held(set, unit),
            Counted::Everything => self.count_all(set),
        })
    }

    fn count_all(&self, set: &Set) -> Vec<Count> {
        let units = self.columns.units.len();
        let mut counts = vec![Count::default(); self.stars() + self.explorer.codes()];
        for (b, score) in self.scored(set) {
            let place = self.finish(b).place;
            let (things, stars) = self.explorer.on.with_stars(b);
            for star in stars {
                counts[usize::from(*star)].add(place, score);
            }
            for thing in things.iter().map(|at| usize::from(*at)) {
                if thing >= units {
                    counts[self.stars() + thing].add(place, score);
                }
            }
        }
        counts
    }

    fn count_held(&self, set: &Set, unit: UnitNo) -> Vec<Count> {
        let mut counts = vec![Count::default(); self.columns.items.len()];
        let mut held: Vec<ItemNo> = Vec::new();
        let holding = &self.explorer.on.holding[usize::from(unit.0)];
        let count = |b| {
            held.clear();
            for copy in self.copies_of(b).filter(|c| c.unit == unit) {
                held.extend(copy.items);
            }
            let (place, score) = (self.finish(b).place, self.score(set, b));
            for item in distinct(&held) {
                counts[usize::from(item.0)].add(place, score);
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
    fn row(&self, asked: &Asked, thing: &Atom) -> Option<TableRow> {
        let at = self.place(asked.what, thing)?;
        let on = &asked.here[at];
        if on.sum.n < MIN_BOARDS {
            return None;
        }
        let set = asked.set;
        let adjusted = if set.atoms.iter().any(|a| a.implies(thing)) {
            set.average()
        } else {
            let more = More {
                here: on.sum,
                every: asked.every[at].sum,
                each: asked.each.iter().map(|counts| counts[at].sum),
            };
            Some(self.with_more(set, thing, more, |a| !thing.implies(a)))
        };
        let (id, at) = match *thing {
            Atom::Unit(u) => (self.unit_id(u.unit), Some(u.star)),
            Atom::Step(step) => (self.trait_id(step.of), Some(step.count)),
            _ => (self.item_id(thing.item()?), None),
        };
        Some(TableRow {
            id: id.to_owned(),
            at,
            holder: None,
            finishes: on.finishes(adjusted),
        })
    }

    fn levels_placed(&self, atoms: &[Atom]) -> Vec<LevelCell> {
        let anywhere = self.set(Levels::default(), atoms);
        let mut placed = [Placed::default(); Levels::EACH.len()];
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
        for (b, score) in self.scored(set) {
            let comp = self.comp_of(b);
            let at = comp.map_or(self.comps.len(), |c| usize::from(c.0));
            counts[at].add(self.finish(b).place, score);
        }
        let keys = self.comps.iter().map(|c| c.name.key.as_str()).chain([""]);
        let rows = keys.zip(&counts).filter(|(_, on)| on.sum.n >= MIN_BOARDS);
        rows.map(|(key, on)| TableRow {
            id: key.to_owned(),
            at: None,
            holder: None,
            finishes: on.finishes(Some(set.average_of(on.sum))),
        })
        .collect()
    }
}
