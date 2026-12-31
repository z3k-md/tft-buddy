//! Who an item does most for: each champion that holds it, with it against without it.
//!
//! Both sides are the champion's own finished builds on the boards the other filters leave
//! ([`super::builds`]), so one that does well whatever it holds gets no credit for that, nor does
//! an item for those it's usually held with.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread::{self, Builder};

use serde::Serialize;
use ts_rs::TS;

use super::super::numbers::{ItemNo, UnitNo};
use super::super::{Boards, UnitCopy};
use super::atom::{Atom, Starred};
use super::builds::{Fitted, MIN_ITEM, Portion};
use super::levels::Levels;
use super::sets::Set;
use super::table::{Choice, Filter, Part, without_needless};
use super::{MIN_BOARDS, Term};

const THREADS: usize = 4;

/// A champion's finished builds with the items, against those without them.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
pub struct HolderRow {
    pub unit_id: String,
    /// How many builds have them, and the share of all the champion's.
    pub boards: u32,
    pub share: f64,
    /// Estimates, as `adjusted` is.
    pub with: f64,
    pub without: f64,
}

/// The item a filter asks for whoever holds it, and nothing else.
fn sought(filter: &Filter) -> Option<&str> {
    let [Choice { all }] = &filter.any[..] else {
        return None;
    };
    match &all[..] {
        [
            Part {
                term: Term::Item { id, on: None },
                without: false,
            },
        ] => Some(id),
        _ => None,
    }
}

/// A champion's finished builds, all of them and those with each item by its number.
#[derive(Debug)]
pub(super) struct Held {
    all: Portion,
    with: Vec<Portion>,
}

impl Boards {
    /// Everyone who holds all the items `filters` ask for on anyone, on the boards of `set`, which
    /// is what they leave. None when they ask for no such item.
    pub(super) fn gains(&self, filters: &[Filter], set: &Set) -> Vec<HolderRow> {
        let ids = filters.iter().filter_map(sought);
        let items = ids.map(|id| self.item(id)).collect::<Option<Vec<_>>>();
        let Some(mut items) = items.filter(|items| !items.is_empty()) else {
            return vec![];
        };
        items.sort_unstable();
        let others = filters.iter().filter(|f| sought(f).is_none());
        let others: Vec<Filter> = others.cloned().collect();
        let Ok(others) = self.filter_atoms(&others) else {
            return vec![];
        };
        let holders = self.holding_all(set, &items);
        // Each looks at every board with the champion, so the first time is slow one by one.
        let next = AtomicUsize::new(0);
        let some = || {
            let mut rows = Vec::new();
            while let Some(&unit) = holders.get(next.fetch_add(1, Ordering::Relaxed)) {
                rows.extend(self.gain(set.levels, &others, unit, &items));
            }
            rows
        };
        thread::scope(|scope| {
            // Where there are no threads, as in a browser, this one does it all.
            let start = |_| Builder::new().spawn_scoped(scope, some).ok();
            let others: Vec<_> = (1..THREADS).filter_map(start).collect();
            let mut rows = some();
            for thread in others {
                rows.extend(thread.join().expect("a holder's builds are counted"));
            }
            rows.sort_by(|a, b| a.unit_id.cmp(&b.unit_id));
            rows
        })
    }

    /// The champions with enough finished builds that have all of `items`.
    fn holding_all(&self, set: &Set, items: &[ItemNo]) -> Vec<UnitNo> {
        let mut builds = vec![0u32; self.columns.units.len()];
        for &b in &set.boards {
            for UnitCopy {
                unit,
                star,
                items: on,
            } in self.copies_of(b)
            {
                if has_all(on, items) && self.finished(on) && self.usual(unit).fits(star) {
                    builds[usize::from(unit.0)] += 1;
                }
            }
        }
        let units = (0u8..).map(UnitNo).zip(builds);
        let enough = units.filter(|&(_, n)| n >= MIN_BOARDS);
        enough.map(|(unit, _)| unit).collect()
    }

    /// `None` with too few builds on either side.
    fn gain(
        &self,
        levels: Levels,
        others: &[Atom],
        unit: UnitNo,
        items: &[ItemNo],
    ) -> Option<HolderRow> {
        let asked = self.usual(unit);
        let anywhere = levels == Levels::default() && others.is_empty();
        let (all, with) = match items {
            &[item] if anywhere => {
                let held = self.explorer.held.get(asked, |&asked| {
                    let fitted = self.fitted_beside(levels, others, asked)?;
                    Some(Held {
                        all: fitted.some(|_| true),
                        with: fitted.by_item(),
                    })
                });
                let held = held.as_ref().as_ref()?;
                (held.all, held.with[usize::from(item.0)])
            }
            _ => {
                let fitted = self.fitted_beside(levels, others, asked)?;
                let with = fitted.some(|build| has_all(build, items));
                (fitted.some(|_| true), with)
            }
        };
        let without = with.rest_of(all);
        // One that hardly anybody crafts for them is there by luck. The rest aren't made to choice.
        let least = match items {
            &[item] if self.about(item).completed => MIN_ITEM * all.n,
            _ => 0.0,
        };
        let enough = |some: Portion, least: f64| some.n >= least.max(f64::from(MIN_BOARDS));
        (enough(with, least) && enough(without, 0.0)).then(|| HolderRow {
            unit_id: self.unit_id(unit).to_owned(),
            boards: with.n as u32,
            share: with.n / all.n,
            with: with.average(),
            without: without.average(),
        })
    }

    /// The champion's builds on the boards with `others` too.
    fn fitted_beside(&self, levels: Levels, others: &[Atom], asked: Starred) -> Option<Fitted> {
        let atoms = [others, &[Atom::Unit(asked)]].concat();
        let set = self.set(
            levels,
            &without_needless(atoms, |a, other| other.implies(a)),
        );
        self.fitted(&set, asked)
    }
}

/// Whether `on` has every one of `items`, which are in order: one that's there twice, twice.
fn has_all(on: &[ItemNo], items: &[ItemNo]) -> bool {
    items.chunk_by(|a, b| a == b).all(|same| {
        let times = on.iter().filter(|i| **i == same[0]).count();
        times >= same.len()
    })
}
