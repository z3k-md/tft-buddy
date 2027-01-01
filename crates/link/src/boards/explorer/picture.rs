//! A board of a comp that people really play, to show it by.

use std::cmp::Reverse;
use std::collections::{BTreeMap, HashMap};

use super::super::Boards;
use super::super::numbers::{BoardNo, ItemNo, UnitNo};
use super::super::units::Units;
use super::CompCarrier;
use super::comps::{Asked, AskedItem};
use super::holders::thin;
use super::index::Step;

/// Boards read to picture a comp, and those of them compared to find the one most like the others.
const READ: usize = 2000;
const COMPARED: usize = 600;
/// The share of the boards a champion carries on to be shown with items, and past the first two.
const MIN_CARRYING: f64 = 0.12;
const MIN_MORE: f64 = 0.25;
/// The share of the boards that suit best for the shown one to be of them. One to three will do.
const MIN_SUITED: f64 = 0.05;
/// Meeting what was typed without an emblem is rare when fewer than one board in this many does.
const RARE: f64 = 6.0;
/// The share of the boards, and the fewest, that are the same team for it to be the usual one.
const SAME_SHARE: f64 = 0.01;
const MIN_SAME: f64 = 3.0;
/// The share of the boards with a champion past which it makes one more like the others, not less.
const COMMON: f64 = 0.3;

/// Everyone on it who carries items, with what they usually hold, then the rest.
pub(super) struct Picture {
    pub carriers: Vec<CompCarrier>,
    pub unit_ids: Vec<String>,
}

/// How well a board shows the steps: without an emblem, and no further in a trait that was typed.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Reach {
    Short,
    Past,
    Exact,
}

/// By champion, how many of some boards it carries on.
struct Carrying {
    on: Vec<u32>,
    boards: f64,
}

impl Carrying {
    fn times(&self, unit: UnitNo) -> u32 {
        self.on[usize::from(unit.0)]
    }

    fn share(&self, unit: UnitNo) -> f64 {
        f64::from(self.times(unit)) / self.boards
    }

    /// Who of those `shown` has items: whoever wears what was typed, then who carries most often,
    /// as many as usually do.
    fn carriers(&self, shown: Units, wearing: &[(UnitNo, ItemNo)]) -> Vec<UnitNo> {
        let mut often: Vec<UnitNo> = shown.iter().collect();
        often.retain(|&u| self.share(u) >= MIN_CARRYING);
        often.sort_by_key(|&u| Reverse(self.times(u)));
        let usually = f64::from(self.on.iter().sum::<u32>()) / self.boards;
        let usually = (usually.round() as usize).clamp(2, 4);
        let mut carriers: Vec<UnitNo> = Vec::new();
        for (unit, _) in wearing {
            if !carriers.contains(unit) {
                carriers.push(*unit);
            }
        }
        for (at, unit) in often.into_iter().enumerate() {
            let enough = at < 2 || self.share(unit) >= MIN_MORE;
            if enough && carriers.len() < usually && !carriers.contains(&unit) {
                carriers.push(unit);
            }
        }
        carriers
    }
}

/// An item typed and, when it isn't asked of one champion, how often each wears it on some boards.
struct Worn {
    asked: AskedItem,
    by: Vec<u32>,
}

impl Worn {
    /// The champion it was asked of, or who of `units` wears it most, the first of them on a tie.
    fn mostly_by(&self, units: impl Iterator<Item = UnitNo>) -> Option<UnitNo> {
        let most = || units.max_by_key(|u| (self.by[usize::from(u.0)], Reverse(u.0)));
        self.asked.on.or_else(most)
    }
}

impl Boards {
    pub(super) fn picture(&self, boards: &[BoardNo], asked: &Asked, steps: &[Step]) -> Picture {
        let boards = thin(boards, READ);
        let mut carrying = Carrying {
            on: vec![0; self.columns.units.len()],
            boards: boards.len() as f64,
        };
        for &b in &boards {
            let on = self.carrying(b);
            on.iter().for_each(|u| carrying.on[usize::from(u.0)] += 1);
        }
        let worn = self.worn(&boards, &asked.items);
        let everyone = || (0..self.columns.units.len()).map(|at| UnitNo(at as u8));
        let wearers: Vec<UnitNo> = worn
            .iter()
            .filter_map(|w| w.mostly_by(everyone()))
            .collect();
        let shown = self.on(self.shown_board(&boards, asked, steps, Units::of(&wearers)));

        let wearing = worn
            .iter()
            .filter_map(|w| Some((w.mostly_by(shown.iter())?, w.asked.item)));
        let wearing: Vec<(UnitNo, ItemNo)> = wearing.collect();
        let info = |u: UnitNo| self.explorer.unit_info(u);
        let mut carriers = carrying.carriers(shown, &wearing);
        carriers.sort_by_key(|&u| (info(u).tank, Reverse(carrying.times(u))));
        let mut rest: Vec<UnitNo> = shown.without(Units::of(&carriers)).iter().collect();
        rest.sort_by_key(|&u| (!asked.units.contains(&u), Reverse(info(u).cost)));

        let with_typed = |unit: UnitNo| {
            let its = wearing.iter().filter(|(by, _)| *by == unit);
            (unit, its.map(|(_, item)| *item).collect())
        };
        let carriers: Vec<(UnitNo, Vec<ItemNo>)> = carriers.into_iter().map(with_typed).collect();
        let asks: Vec<_> = carriers.iter().map(|(u, typed)| (*u, &typed[..])).collect();
        let builds = self.usual_builds(&boards, &asks);
        let carriers = carriers
            .into_iter()
            .zip(builds)
            .map(|((unit, typed), build)| {
                // When nobody builds what was typed, whatever they usually have.
                let usual = || self.usual_builds(&boards, &[(unit, &[])]).remove(0);
                CompCarrier {
                    unit_id: self.unit_id(unit).to_owned(),
                    item_ids: self.item_ids(&build.or_else(usual).unwrap_or(typed)),
                }
            });
        Picture {
            carriers: carriers.collect(),
            unit_ids: rest.iter().map(|&u| self.unit_id(u).to_owned()).collect(),
        }
    }

    fn on(&self, b: BoardNo) -> Units {
        Units::of(self.units_of(b))
    }

    fn worn(&self, boards: &[BoardNo], items: &[AskedItem]) -> Vec<Worn> {
        let by = vec![0; self.columns.units.len()];
        let none = |&asked: &AskedItem| Worn {
            asked,
            by: by.clone(),
        };
        let mut worn: Vec<Worn> = items.iter().map(none).collect();
        if worn.is_empty() {
            return worn;
        }
        for copy in boards.iter().flat_map(|&b| self.copies_of(b)) {
            for item in copy.items {
                let is_it = |w: &&mut Worn| w.asked.on.is_none() && w.asked.item == *item;
                if let Some(worn) = worn.iter_mut().find(is_it) {
                    worn.by[usize::from(copy.unit.0)] += 1;
                }
            }
        }
        worn
    }

    /// The usual one of the boards that suit the picture best, with `wearers` on it if any has them.
    fn shown_board(
        &self,
        boards: &[BoardNo],
        asked: &Asked,
        steps: &[Step],
        wearers: Units,
    ) -> BoardNo {
        // A later level first, from 6 to 8.
        let mut suited: BTreeMap<(u8, Reach), Vec<BoardNo>> = BTreeMap::new();
        for &b in boards {
            let suit = (self.level(b).clamp(6, 8), self.reach(b, asked, steps));
            suited.entry(suit).or_default().push(b);
        }
        let n = boards.len() as f64;
        let few = (MIN_SUITED * n).clamp(1.0, 3.0);
        let enough = |&(_, reach): &(u8, Reach)| {
            // What was typed is met without an emblem only where that isn't rare.
            let exact = reach == Reach::Exact && !asked.steps.is_empty();
            if exact { few.max(n / RARE) } else { few }
        };
        let mut best = suited.iter().rev();
        let best = best.find(|(suit, on)| on.len() as f64 >= enough(suit));
        let suiting = best.map_or(boards, |(_, on)| on);
        let worn = suiting.iter().copied();
        let worn: Vec<BoardNo> = worn.filter(|&b| self.on(b).holds(wearers)).collect();
        self.usual_board(if worn.is_empty() { suiting } else { &worn })
    }

    fn reach(&self, b: BoardNo, asked: &Asked, steps: &[Step]) -> Reach {
        let units = self.on(b);
        let reach = |step: &Step| {
            let info = self.explorer.trait_info(step.of);
            let n = units.shared(info.members).len() as u8;
            if info.reached(n) != step.count {
                Reach::Short
            } else if n > step.count && asked.steps.iter().any(|s| s.of == step.of) {
                Reach::Past
            } else {
                Reach::Exact
            }
        };
        steps.iter().map(reach).min().unwrap_or(Reach::Exact)
    }

    /// The board played most among these, or, where hardly any repeats, the one most like the
    /// others.
    fn usual_board(&self, boards: &[BoardNo]) -> BoardNo {
        let mut counts: HashMap<Units, u32> = HashMap::new();
        let (mut usual, mut times) = (boards[0], 0);
        for &b in boards {
            let count = counts.entry(self.on(b)).or_default();
            *count += 1;
            if *count > times {
                (usual, times) = (b, *count);
            }
        }
        if f64::from(times) >= (SAME_SHARE * boards.len() as f64).max(MIN_SAME) {
            return usual;
        }
        let some = &boards[..boards.len().min(COMPARED)];
        let mut on = vec![0u32; self.columns.units.len()];
        for unit in some.iter().flat_map(|&b| self.on(b).iter()) {
            on[usize::from(unit.0)] += 1;
        }
        let alike = |b: BoardNo| -> f64 {
            let share = |u: UnitNo| f64::from(on[usize::from(u.0)]) / some.len() as f64;
            self.on(b).iter().map(|u| share(u) - COMMON).sum()
        };
        let mut likest = (usual, f64::MIN);
        for &b in some {
            let alike = alike(b);
            if alike > likest.1 {
                likest = (b, alike);
            }
        }
        likest.0
    }
}
