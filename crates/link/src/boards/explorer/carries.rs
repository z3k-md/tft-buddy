//! Which champions usually hold the items.

use std::collections::BTreeMap;

use super::super::Boards;
use super::super::items::SLOTS;
use super::super::numbers::{BoardNo, ItemNo, UnitNo};
use super::MAX_HELD;
use crate::stats::StatsLineup;

/// A champion and the held items on it.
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

/// The champion holding each of some items, in the items' order, then nobody.
type Way = [UnitNo; MAX_HELD];
const NOBODY: Way = [UnitNo::NONE; MAX_HELD];

impl Boards {
    /// Who holds what on the most of `boards`, and the lineup played most when they do. With no
    /// items, the champion most often holding three.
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
        let mut holders: Vec<Holder> = Vec::new();
        for (at, &unit) in way.iter().enumerate() {
            if unit == UnitNo::NONE {
                break;
            }
            let item = items.get(at).copied();
            match holders.iter_mut().find(|h| h.unit == unit) {
                Some(holder) => holder.items.extend(item),
                None => holders.push(Holder {
                    unit,
                    items: item.into_iter().collect(),
                }),
            }
        }
        Usual {
            holders,
            lineup: self.top_lineup(on),
        }
    }

    /// Each champion with three items, as the one of a way.
    fn finished_by(&self, b: BoardNo) -> Vec<Way> {
        let full = self.copies_of(b).filter(|(_, on)| on.len() == SLOTS);
        each_once(full.map(|(unit, _)| with(NOBODY, 0, unit)).collect())
    }

    /// Every way the board's champions hold `items` (sorted).
    fn held_by(&self, b: BoardNo, items: &[ItemNo]) -> Vec<Way> {
        let copies: Vec<(UnitNo, &[ItemNo])> = self
            .copies_of(b)
            .filter(|(_, on)| on.iter().any(|i| items.contains(i)))
            .collect();
        let mut ways = vec![NOBODY];
        for (at, item) in items.iter().enumerate() {
            let earlier = items[..at].iter().filter(|i| *i == item).count();
            let can_hold = |way: &Way, unit: UnitNo, on: &[ItemNo]| {
                let holders = &way[at - earlier..at];
                let taken = holders.iter().filter(|u| **u == unit).count();
                let has = on.iter().filter(|i| *i == item).count();
                // An item's copies go to champions in order: which copy one has says nothing.
                has > taken && holders.last().is_none_or(|last| *last <= unit)
            };
            let next = ways.iter().flat_map(|way| {
                let holders = copies.iter().filter(|(unit, on)| can_hold(way, *unit, on));
                holders.map(|&(unit, _)| with(*way, at, unit))
            });
            ways = next.collect();
        }
        each_once(ways)
    }
}

fn with(mut way: Way, at: usize, unit: UnitNo) -> Way {
    way[at] = unit;
    way
}

/// Two copies of a champion make the same way twice.
fn each_once(mut ways: Vec<Way>) -> Vec<Way> {
    ways.sort_unstable();
    ways.dedup();
    ways
}
