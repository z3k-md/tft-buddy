//! Which champions usually hold the items.

use std::collections::BTreeMap;

use super::super::Boards;
use super::super::numbers::{BoardNo, ItemNo, UnitNo};
use super::MAX_HELD;
use crate::stats::StatsLineup;

/// A copy of a champion and the held items on it.
pub(super) struct Holder {
    pub unit: UnitNo,
    pub items: Vec<ItemNo>,
}

/// Who holds the items in a comp, and the lineup they play in.
#[derive(Default)]
pub(super) struct Usual {
    pub holders: Vec<Holder>,
    pub lineup: Option<StatsLineup>,
}

/// For each of some items in order, the champion holding it and the first of the items on that same
/// copy, which tells two copies of a champion apart; then nobody.
type Way = [(UnitNo, u8); MAX_HELD];
const NOBODY: Way = [(UnitNo::NONE, 0); MAX_HELD];

impl Boards {
    /// Who holds what on the most of `boards`, and the lineup played most when they do. With no
    /// items, the champion most often with a finished build.
    pub(super) fn usual(&self, boards: &[BoardNo], items: &[ItemNo]) -> Usual {
        let mut played: BTreeMap<Way, Vec<BoardNo>> = BTreeMap::new();
        for &b in boards {
            let ways = if items.is_empty() {
                self.finished_by(b)
            } else {
                self.held_by(b, items)
            };
            for way in ways {
                played.entry(way).or_default().push(b);
            }
        }
        // The first of equals, so the answer doesn't move.
        let Some((way, on)) = played.iter().rev().max_by_key(|(_, on)| on.len()) else {
            return Usual::default();
        };
        let held = way.iter().take_while(|(unit, _)| *unit != UnitNo::NONE);
        let holders = held
            .enumerate()
            .filter(|&(at, &(_, first))| usize::from(first) == at);
        let holder = |(_, &(unit, first)): (usize, &(UnitNo, u8))| {
            let on_it = items
                .iter()
                .zip(way)
                .filter(|(_, by)| **by == (unit, first));
            let items = on_it.map(|(&item, _)| item).collect();
            Holder { unit, items }
        };
        Usual {
            holders: holders.map(holder).collect(),
            lineup: self.top_lineup(on),
        }
    }

    /// Each champion with a finished build, as the one of a way.
    fn finished_by(&self, b: BoardNo) -> Vec<Way> {
        let full = self.copies_of(b).filter(|(_, on)| self.finished(on));
        let way = |(unit, _)| {
            let mut way = NOBODY;
            way[0] = (unit, 0);
            way
        };
        each_once(full.map(way).collect())
    }

    /// Every way the board's champions hold `items` (sorted).
    fn held_by(&self, b: BoardNo, items: &[ItemNo]) -> Vec<Way> {
        let copies: Vec<(UnitNo, &[ItemNo])> = self
            .copies_of(b)
            .filter(|(_, on)| on.iter().any(|i| items.contains(i)))
            .collect();
        // Where each item's holder is in `copies`.
        let mut ways: Vec<[usize; MAX_HELD]> = vec![[0; MAX_HELD]];
        for (at, item) in items.iter().enumerate() {
            let earlier = items[..at].iter().filter(|i| *i == item).count();
            let can_hold = |way: &[usize; MAX_HELD], copy: usize| {
                let holders = &way[at - earlier..at];
                let taken = holders.iter().filter(|c| **c == copy).count();
                let (unit, on) = copies[copy];
                let has = on.iter().filter(|i| *i == item).count();
                // One item twice goes to champions in order: which of the two one has says nothing.
                has > taken && holders.last().is_none_or(|&last| copies[last].0 <= unit)
            };
            let next = ways.iter().flat_map(|way| {
                let holders = (0..copies.len()).filter(|&copy| can_hold(way, copy));
                holders.map(|copy| {
                    let mut way = *way;
                    way[at] = copy;
                    way
                })
            });
            ways = next.collect();
        }
        let named = |by: &[usize; MAX_HELD]| {
            let mut way = NOBODY;
            for at in 0..items.len() {
                let first = by[..at]
                    .iter()
                    .position(|copy| *copy == by[at])
                    .unwrap_or(at);
                way[at] = (copies[by[at]].0, first as u8);
            }
            way
        };
        each_once(ways.iter().map(named).collect())
    }
}

/// Two copies of a champion with the same items make the same way twice.
fn each_once(mut ways: Vec<Way>) -> Vec<Way> {
    ways.sort_unstable();
    ways.dedup();
    ways
}
