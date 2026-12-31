//! What a board counts as: its comp's average placement, plus how it did against that comp's boards
//! at the same level with as many items. So what only late boards reach gets no credit for being
//! late.
//!
//! Asked about some final levels only, a comp's average is that of its boards there ([`Baseline`]).

use std::sync::Arc;

use super::super::numbers::BoardNo;
use super::super::tally::{Cell, Finish, Placed};
use super::super::{Boards, UnitCopy};
use super::index::UnitInfo;
use super::kept::Kept;
use super::levels::Levels;

/// Every board's placement, on average, where there are none to ask.
const AVERAGE: f64 = 4.5;
/// Final levels are below this; the few past it count as the last.
const LEVELS: usize = 13;
/// Boards of the whole comp's average that a side of it is moved towards that by.
const SIDE: f64 = 100.0;

/// A board's two parts: what its comp averages, and how it did against that comp's boards alike.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Score {
    pub comp: f64,
    pub own: f64,
}

/// How many boards, and their scores added up.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Sum {
    pub n: u32,
    pub comp: f64,
    pub own: f64,
}

impl Sum {
    pub fn add(&mut self, score: Score) {
        self.n += 1;
        self.comp += score.comp;
        self.own += score.own;
    }
}

/// What the boards of some final levels start from.
#[derive(Debug)]
pub(super) struct Baseline {
    /// Of all of them.
    pub average: f64,
    /// By group, its comp's average.
    comps: Vec<f64>,
}

/// A comp is two groups: its boards, and those of the side of it that rerolls. Where a comp doesn't
/// usually, its boards with a cheap three-star carry are compared among themselves: they stay at
/// level 7 on purpose, and the comp's others at that level are there because they lost.
#[derive(Debug, Default)]
pub(super) struct Scores {
    /// By board.
    group: Vec<u16>,
    own: Vec<f32>,
    /// By group and final level, how its boards placed.
    placed: Vec<[Placed; LEVELS]>,
    baselines: Kept<Levels, Baseline>,
}

impl Scores {
    pub fn new(boards: &Boards, units: &[UnitInfo]) -> Self {
        let groups = groups(boards, units);
        let count = (boards.comps.len() + 1) * 2;
        let mut cells = vec![[Placed::default(); Cell::COUNT]; count];
        let mut placed = vec![[Placed::default(); LEVELS]; count];
        for (b, &group) in boards.all().zip(&groups) {
            let Finish { cell, place } = boards.finish(b);
            let level = usize::from(boards.level(b)).min(LEVELS - 1);
            cells[usize::from(group)][cell.index()].add(place);
            placed[usize::from(group)][level].add(place);
        }
        let own = boards.all().zip(&groups).map(|(b, &group)| {
            let Finish { cell, place } = boards.finish(b);
            let alike = cells[usize::from(group)][cell.index()].average();
            (f64::from(place) - alike.unwrap_or(AVERAGE)) as f32
        });
        Self {
            own: own.collect(),
            group: groups,
            placed,
            baselines: Kept::default(),
        }
    }

    pub fn of(&self, from: &Baseline, b: BoardNo) -> Score {
        let at = b.0 as usize;
        Score {
            comp: from.comps[usize::from(self.group[at])],
            own: self.own[at].into(),
        }
    }

    /// What boards that ended at `levels` start from.
    pub fn baseline(&self, levels: Levels) -> Arc<Baseline> {
        self.baselines.get(levels, |levels| {
            let there = |by_level: &[Placed; LEVELS]| -> Placed {
                let there = (0u8..).zip(by_level).filter(|(l, _)| levels.has(*l));
                there.map(|(_, placed)| *placed).sum()
            };
            let placed: Vec<Placed> = self.placed.iter().map(there).collect();
            let average = |placed: Placed| placed.average().unwrap_or(AVERAGE);
            let comps = placed.as_chunks().0.iter().flat_map(|&[main, side]| {
                let all = average([main, side].into_iter().sum());
                let theirs = f64::from(side.places) + SIDE * all;
                [average(main), theirs / (f64::from(side.boards) + SIDE)]
            });
            Baseline {
                average: average(placed.iter().copied().sum()),
                comps: comps.collect(),
            }
        })
    }
}

/// Each board's group: twice its comp, and one more for the side that rerolls.
fn groups(boards: &Boards, units: &[UnitInfo]) -> Vec<u16> {
    let no_comp = boards.comps.len();
    let comp = |b| boards.comp_of(b).map_or(no_comp, |c| usize::from(c.0));
    let rerolls = |b| {
        let mut copies = boards.copies_of(b);
        copies.any(|UnitCopy { unit, star, items }| {
            star >= 3 && units[usize::from(unit.0)].is_cheap() && boards.finished(items)
        })
    };
    let sides: Vec<(usize, bool)> = boards.all().map(|b| (comp(b), rerolls(b))).collect();
    let mut many = vec![[0u32; 2]; no_comp + 1];
    for &(comp, side) in &sides {
        many[comp][usize::from(side)] += 1;
    }
    let group = |(comp, side): (usize, bool)| {
        let [without, with] = many[comp];
        (comp * 2 + usize::from(side && with <= without)) as u16
    };
    sides.into_iter().map(group).collect()
}
