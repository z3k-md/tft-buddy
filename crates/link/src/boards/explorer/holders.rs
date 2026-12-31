//! Who holds what on a set of boards.

use std::cmp::Reverse;
use std::collections::HashMap;

use super::super::items::{SLOTS, distinct};
use super::super::numbers::{BoardNo, ItemNo, UnitNo};
use super::super::units::Units;
use super::super::{Boards, UnitCopy};
use super::index::most;
use super::score::Sum;
use super::sets::Set;
use super::{HeldItem, ItemHolder, MIN_BOARDS, rounded};

/// Boards read to see what somebody usually holds.
pub(super) const BUILDS_FROM: usize = 8000;
/// The share of the boards somebody holds something on, and carries on, to be listed.
const MIN_HOLDING: f64 = 0.03;
const MIN_CARRYING: f64 = 0.05;
const CARRIERS: usize = 6;

/// At most `most` of the boards, spread evenly.
pub(super) fn thin(boards: &[BoardNo], most: usize) -> Vec<BoardNo> {
    let n = boards.len();
    if n <= most {
        return boards.to_vec();
    }
    (0..most).map(|at| boards[at * n / most]).collect()
}

/// Items on one champion, counted.
struct Usual<'a> {
    unit: UnitNo,
    /// Only builds with all of these.
    with: &'a [ItemNo],
    builds: u32,
    gloves: HashMap<ItemNo, u32>,
    /// How many builds hold it, and hold it once more.
    held: [[u32; 256]; 2],
    /// In the order they were first seen, so a tie never moves.
    each: Vec<([ItemNo; SLOTS], u32)>,
    at: HashMap<[ItemNo; SLOTS], usize>,
}

/// Each item of a sorted build, by whether it's there once already.
fn by_turn(build: &[ItemNo; SLOTS]) -> impl Iterator<Item = (usize, usize)> {
    let each = build.iter().enumerate();
    each.map(|(at, item)| {
        let again = at > 0 && build[at - 1] == *item;
        (usize::from(again), usize::from(item.0))
    })
}

impl<'a> Usual<'a> {
    fn new(unit: UnitNo, with: &'a [ItemNo]) -> Self {
        Self {
            unit,
            with,
            builds: 0,
            gloves: HashMap::new(),
            held: [[0; 256]; 2],
            each: Vec::new(),
            at: HashMap::new(),
        }
    }

    fn add(&mut self, items: &[ItemNo]) {
        if !self.with.iter().all(|i| items.contains(i)) {
            return;
        }
        self.builds += 1;
        let Ok(mut build) = <[ItemNo; SLOTS]>::try_from(items) else {
            // Thief's Gloves, alone on their holder.
            *self.gloves.entry(items[0]).or_default() += 1;
            return;
        };
        build.sort_unstable();
        for (turn, item) in by_turn(&build) {
            self.held[turn][item] += 1;
        }
        let at = *self.at.entry(build).or_insert_with(|| {
            self.each.push((build, 0));
            self.each.len() - 1
        });
        self.each[at].1 += 1;
    }

    /// A build people really make: the one made of what is held most.
    fn best(&self) -> Option<Vec<ItemNo>> {
        let gloves = self.gloves.iter().max_by_key(|&(item, &n)| (n, *item));
        if self.gloves.values().sum::<u32>() * 2 > self.builds || self.each.is_empty() {
            return gloves.map(|(&item, _)| vec![item]);
        }
        let held = |build| -> u32 {
            by_turn(build)
                .map(|(turn, item)| self.held[turn][item])
                .sum()
        };
        let each = self.each.iter().rev();
        let (build, _) = each.max_by_key(|(build, n)| (held(build), *n))?;
        let mut build = build.to_vec();
        build.sort_by_key(|i| {
            let held = self.held[0][usize::from(i.0)];
            (!self.with.contains(i), Reverse(held))
        });
        Some(build)
    }
}

impl Boards {
    /// The items each champion usually finishes its build with there, among the builds that have
    /// the ones named with it.
    pub(super) fn usual_builds(
        &self,
        boards: &[BoardNo],
        asks: &[(UnitNo, &[ItemNo])],
    ) -> Vec<Option<Vec<ItemNo>>> {
        let mut all: Vec<Usual> = asks.iter().map(|&(u, with)| Usual::new(u, with)).collect();
        let asked: Vec<UnitNo> = asks.iter().map(|a| a.0).collect();
        let asked = Units::of(&asked);
        for &b in boards {
            for UnitCopy { unit, items, .. } in self.copies_of(b) {
                if asked.has(unit) && self.finished(items) {
                    let theirs = all.iter_mut().filter(|u| u.unit == unit);
                    theirs.for_each(|u| u.add(items));
                }
            }
        }
        all.iter().map(Usual::best).collect()
    }

    /// Who holds each item, most often first, at most `top`, and the average when it's them.
    pub(super) fn held_by(&self, set: &Set, items: &[ItemNo], top: usize) -> Vec<HeldItem> {
        if items.is_empty() {
            return Vec::new();
        }
        let mut sums = vec![vec![Sum::default(); self.columns.units.len()]; items.len()];
        for (b, score) in self.scored(set) {
            for (item, sums) in items.iter().zip(&mut sums) {
                let mut on = Units::default();
                let holding = self.copies_of(b).filter(|c| c.items.contains(item));
                holding.for_each(|c| on.insert(c.unit));
                on.iter().for_each(|u| sums[usize::from(u.0)].add(score));
            }
        }
        let held = items.iter().zip(&sums).map(|(item, sums)| HeldItem {
            item_id: self.item_id(*item).to_owned(),
            boards: set.sum.n,
            average: set.shown_average(),
            holders: self.most_often(set, sums, MIN_HOLDING, std::slice::from_ref(item), top),
        });
        held.filter(|h| !h.holders.is_empty()).collect()
    }

    pub(super) fn carriers(&self, set: &Set) -> Vec<ItemHolder> {
        let mut sums = vec![Sum::default(); self.columns.units.len()];
        for (b, score) in self.scored(set) {
            let on = self.carrying(b);
            on.iter().for_each(|u| sums[usize::from(u.0)].add(score));
        }
        self.most_often(set, &sums, MIN_CARRYING, &[], CARRIERS)
    }

    /// The champions on a board with a finished build.
    pub(super) fn carrying(&self, b: BoardNo) -> Units {
        let mut on = Units::default();
        let finished = self.copies_of(b).filter(|c| self.finished(c.items));
        finished.for_each(|c| on.insert(c.unit));
        on
    }

    /// The `top` champions by their `sums`, of those on at least `share` of the set's boards, each
    /// with its usual build that has the items `with`.
    fn most_often(
        &self,
        set: &Set,
        sums: &[Sum],
        share: f64,
        with: &[ItemNo],
        top: usize,
    ) -> Vec<ItemHolder> {
        let floor = f64::from(MIN_BOARDS).max(share * set.len() as f64);
        let units = (0u8..).map(UnitNo).zip(sums);
        let mut most: Vec<(UnitNo, &Sum)> =
            units.filter(|(_, on)| f64::from(on.n) >= floor).collect();
        most.sort_by_key(|(_, on)| Reverse(on.n));
        most.truncate(top);
        let asks: Vec<_> = most.iter().map(|&(u, _)| (u, with)).collect();
        let builds = self.usual_builds(&thin(&set.boards, BUILDS_FROM), &asks);
        let holders = most
            .iter()
            .zip(builds)
            .map(|(&(unit, on), build)| ItemHolder {
                unit_id: self.unit_id(unit).to_owned(),
                average: Some(rounded(set.average_of(*on))),
                usual: None,
                boards: on.n,
                item_ids: self.item_ids(&build.unwrap_or_default()),
            });
        holders.collect()
    }

    /// The champion who holds the item on the most of the set's boards.
    pub(super) fn usual_holder(&self, set: &Set, item: ItemNo) -> Option<String> {
        let all = set.holders.get_or_init(|| self.every_holder(set));
        all[usize::from(item.0)].map(|u| self.unit_id(u).to_owned())
    }

    fn every_holder(&self, set: &Set) -> Vec<Option<UnitNo>> {
        let units = self.columns.units.len();
        let mut counts = vec![0u32; self.columns.items.len() * units];
        for &b in &set.boards {
            for UnitCopy { unit, items, .. } in self.copies_of(b) {
                for item in distinct(items) {
                    counts[usize::from(item.0) * units + usize::from(unit.0)] += 1;
                }
            }
        }
        let holder = |counts: &[u32]| {
            let unit = most(counts);
            (counts[unit] > 0).then_some(UnitNo(unit as u8))
        };
        counts.chunks(units).map(holder).collect()
    }

    pub(super) fn item_ids(&self, items: &[ItemNo]) -> Vec<String> {
        items.iter().map(|&i| self.item_id(i).to_owned()).collect()
    }
}
