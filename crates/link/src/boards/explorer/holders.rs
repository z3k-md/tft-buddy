//! Who holds what on a set of boards.

use std::collections::HashMap;

use super::super::items::SLOTS;
use super::super::numbers::{BoardNo, ItemNo, UnitNo};
use super::super::units::Units;
use super::super::{Boards, UnitCopy};
use super::sets::{Set, Sum};
use super::{HeldItem, Holder, rounded};

/// Boards read to see what somebody usually holds.
pub(super) const BUILDS_FROM: usize = 8000;
/// Item numbers are a byte.
const ITEMS: usize = 256;
/// Fewest boards somebody holds something on, and carries on, to be listed.
const MIN_BOARDS: f64 = 8.0;
const MIN_HOLDING: f64 = 0.03;
const MIN_CARRYING: f64 = 0.05;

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
    /// How many builds hold it, and hold it twice.
    once: [u32; 256],
    twice: [u32; 256],
    /// In the order they were first seen, so a tie never moves.
    each: Vec<([ItemNo; SLOTS], u32)>,
    at: HashMap<[ItemNo; SLOTS], usize>,
}

impl<'a> Usual<'a> {
    fn new(unit: UnitNo, with: &'a [ItemNo]) -> Self {
        Self {
            unit,
            with,
            builds: 0,
            gloves: HashMap::new(),
            once: [0; 256],
            twice: [0; 256],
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
        for (at, item) in build.iter().enumerate() {
            let again = at > 0 && build[at - 1] == *item;
            let counts = if again {
                &mut self.twice
            } else {
                &mut self.once
            };
            counts[usize::from(item.0)] += 1;
        }
        let next = self.each.len();
        let at = *self.at.entry(build).or_insert(next);
        if at == next {
            self.each.push((build, 0));
        }
        self.each[at].1 += 1;
    }

    /// A build people really make: the one made of what is held most.
    fn best(&self) -> Option<Vec<ItemNo>> {
        let gloves = self.gloves.iter().max_by_key(|&(item, &n)| (n, *item));
        if self.gloves.values().sum::<u32>() * 2 > self.builds || self.each.is_empty() {
            return gloves.map(|(&item, _)| vec![item]);
        }
        let held = |build: &[ItemNo; SLOTS]| -> u32 {
            let each = build.iter().enumerate();
            each.map(|(at, item)| {
                let again = at > 0 && build[at - 1] == *item;
                let counts = if again { &self.twice } else { &self.once };
                counts[usize::from(item.0)]
            })
            .sum()
        };
        let most = self.each.iter().rev();
        let (build, _) = most.max_by_key(|(build, n)| (held(build), *n))?;
        let mut build = build.to_vec();
        build.sort_by_key(|i| {
            let held = self.once[usize::from(i.0)];
            (!self.with.contains(i), std::cmp::Reverse(held))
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
                    all.iter_mut()
                        .filter(|u| u.unit == unit)
                        .for_each(|u| u.add(items));
                }
            }
        }
        all.iter().map(Usual::best).collect()
    }

    /// Who holds each item, most often first, at most `top`, and the average when it's them.
    pub(super) fn held_by(&self, set: &Set, items: &[ItemNo], top: usize) -> Vec<HeldItem> {
        let mut sums = vec![vec![Sum::default(); self.columns.units.len()]; items.len()];
        for &b in &set.boards {
            let (comp, own) = self.explorer.parts(&set.from, b);
            for (item, sums) in items.iter().zip(&mut sums) {
                let mut seen = Units::default();
                for copy in self.copies_of(b).filter(|c| c.items.contains(item)) {
                    if !seen.has(copy.unit) {
                        seen.insert(copy.unit);
                        sums[usize::from(copy.unit.0)].add(comp, own);
                    }
                }
            }
        }
        let few = thin(&set.boards, BUILDS_FROM);
        let listed = items.iter().zip(&sums).map(|(item, sums)| {
            let holders = self.most_of(set, sums, MIN_HOLDING, top);
            let asks: Vec<_> = holders
                .iter()
                .map(|&u| (u, std::slice::from_ref(item)))
                .collect();
            let builds = self.usual_builds(&few, &asks);
            HeldItem {
                item_id: self.item_id(*item).to_owned(),
                boards: set.len() as u32,
                average: self.average(set),
                holders: self.as_holders(set, sums, &holders, builds),
            }
        });
        listed.filter(|h| !h.holders.is_empty()).collect()
    }

    /// Who carries there, with three items, most often first, at most `top`.
    pub(super) fn carriers(&self, set: &Set, top: usize) -> Vec<Holder> {
        let mut sums = vec![Sum::default(); self.columns.units.len()];
        for &b in &set.boards {
            let (comp, own) = self.explorer.parts(&set.from, b);
            for unit in self.carrying(b).iter() {
                sums[usize::from(unit.0)].add(comp, own);
            }
        }
        let carriers = self.most_of(set, &sums, MIN_CARRYING, top);
        let asks: Vec<(UnitNo, &[ItemNo])> = carriers.iter().map(|&u| (u, &[][..])).collect();
        let builds = self.usual_builds(&thin(&set.boards, BUILDS_FROM), &asks);
        self.as_holders(set, &sums, &carriers, builds)
    }

    /// The champions on a board with a finished build.
    pub(super) fn carrying(&self, b: BoardNo) -> Units {
        let mut on = Units::default();
        for copy in self.copies_of(b).filter(|c| self.finished(c.items)) {
            on.insert(copy.unit);
        }
        on
    }

    /// The champions of the biggest sums, on at least `share` of the set's boards.
    fn most_of(&self, set: &Set, sums: &[Sum], share: f64, top: usize) -> Vec<UnitNo> {
        let floor = MIN_BOARDS.max(share * set.len() as f64);
        let mut most: Vec<UnitNo> = (0..sums.len() as u8)
            .map(UnitNo)
            .filter(|u| f64::from(sums[usize::from(u.0)].n) >= floor)
            .collect();
        most.sort_by_key(|u| std::cmp::Reverse(sums[usize::from(u.0)].n));
        most.truncate(top);
        most
    }

    fn as_holders(
        &self,
        set: &Set,
        sums: &[Sum],
        units: &[UnitNo],
        builds: Vec<Option<Vec<ItemNo>>>,
    ) -> Vec<Holder> {
        let mut builds = builds.into_iter();
        let each = units.iter().map(|&unit| {
            let on = sums[usize::from(unit.0)];
            Holder {
                unit_id: self.unit_id(unit).to_owned(),
                average: rounded(self.some_of(set, on)),
                usual: None,
                boards: on.n,
                item_ids: self.item_ids(&builds.next().flatten().unwrap_or_default()),
            }
        });
        each.collect()
    }

    /// The champion who holds each of the items most.
    pub(super) fn usual_holders(&self, set: &Set, items: &[ItemNo]) -> Vec<Option<UnitNo>> {
        let all = set.holders.get_or_init(|| self.every_holder(set));
        items.iter().map(|i| all[usize::from(i.0)]).collect()
    }

    /// By item, who holds it most on the set's boards.
    fn every_holder(&self, set: &Set) -> Vec<Option<UnitNo>> {
        let units = self.columns.units.len();
        let mut counts = vec![0u32; ITEMS * units];
        for &b in &set.boards {
            for UnitCopy { unit, items, .. } in self.copies_of(b) {
                for (at, item) in items.iter().enumerate() {
                    // Twice on one of them is once.
                    if !items[..at].contains(item) {
                        counts[usize::from(item.0) * units + usize::from(unit.0)] += 1;
                    }
                }
            }
        }
        let most = (0..ITEMS).map(|item| {
            let counts = &counts[item * units..][..units];
            let most = (0..units).rev().max_by_key(|&u| counts[u])?;
            (counts[most] > 0).then_some(UnitNo(most as u8))
        });
        most.collect()
    }

    pub(super) fn item_ids(&self, items: &[ItemNo]) -> Vec<String> {
        items.iter().map(|&i| self.item_id(i).to_owned()).collect()
    }
}
