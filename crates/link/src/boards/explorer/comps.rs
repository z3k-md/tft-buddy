//! The comps on a set of boards, and a board of each that people really play.

use std::cmp::Reverse;
use std::collections::HashMap;
use std::sync::Arc;

use super::super::Boards;
use super::super::numbers::{BoardNo, CompNo, ItemNo, UnitNo};
use super::super::units::Units;
use super::atom::Atom;
use super::holders::thin;
use super::index::{Step, TraitNo, most};
use super::levels::Levels;
use super::score::Sum;
use super::sets::Set;
use super::terms::Atoms;
use super::{CompCarrier, CompGroup, CompRow, MIN_WITH, TraitStep, rounded};

/// Rows of a search, of one with nothing typed, and of each group with a term less.
const ROWS: usize = 12;
const ALL_ROWS: usize = 60;
const ROWS_WITHOUT: usize = 2;
/// Fewer boards than this with everything, and hardly a comp among them, also show what the comps
/// are with a term less.
const FEW_BOARDS: usize = 300;
/// The most groups with as many terms less.
const WAYS: usize = 2;
/// Boards read to picture a comp.
const PICTURED: usize = 2000;
/// Fewest boards of a comp at one depth to picture it.
const MIN_BOARDS: usize = 8;
/// Fewer comps than this list each of their depths.
const FEW_ROWS: usize = 3;
/// Depths are below this.
const DEPTHS: usize = 32;

/// What the player asked for, as a comp's picture must show it.
pub(super) struct Asked {
    pub steps: Vec<Step>,
    pub items: Vec<ItemNo>,
    pub units: Vec<UnitNo>,
}

struct Row {
    comp: CompNo,
    depth: u8,
    boards: Vec<BoardNo>,
    sum: Sum,
}

impl Boards {
    /// The comps with all of the terms, and when those are hardly any, with fewer of them.
    pub(super) fn comp_groups(&self, set: &Set, atoms: &Atoms) -> Vec<CompGroup> {
        let mut asked = Asked {
            steps: atoms.steps(),
            items: atoms.items(),
            units: atoms.units().iter().map(|u| u.unit).collect(),
        };
        // Components that can only make one item are as good as that item.
        if let ([only], true) = (atoms.made(), asked.items.is_empty()) {
            asked.items.push(*only);
        }
        let typed = atoms.all.len();
        let mut groups = Vec::new();
        let rows = self.comp_rows(set, &asked, if typed == 0 { ALL_ROWS } else { ROWS });
        let hardly_any = rows.len() < 2 && set.len() < FEW_BOARDS && typed > 1;
        if !rows.is_empty() {
            groups.push(CompGroup {
                without: vec![],
                average: set.average().map(rounded),
                rows,
            });
        }
        if hardly_any {
            let most = if groups.is_empty() { typed - 1 } else { 1 };
            let mut less = (1..=most).map(|n| self.groups_without(set.levels, atoms, n, &asked));
            groups.extend(less.find(|g| !g.is_empty()).unwrap_or_default());
        }
        groups
    }

    /// The comps with `n` terms left out, in the ways to that keep the most boards.
    fn groups_without(
        &self,
        levels: Levels,
        atoms: &Atoms,
        n: usize,
        asked: &Asked,
    ) -> Vec<CompGroup> {
        let all = atoms.all.len();
        let mut ways: Vec<(Vec<usize>, Arc<Set>)> = (1u32..1 << all)
            .filter(|bits| bits.count_ones() as usize == n)
            .map(|bits| {
                let gone: Vec<usize> = (0..all).filter(|at| bits >> at & 1 == 1).collect();
                let set = self.set(levels, &atoms.without(&gone));
                (gone, set)
            })
            .filter(|(_, set)| set.len() >= MIN_WITH)
            .collect();
        ways.sort_by_key(|(_, set)| Reverse(set.len()));
        ways.truncate(WAYS);
        let groups = ways.iter().map(|(gone, set)| {
            let asked = Asked {
                steps: set.atoms.iter().filter_map(Atom::step).collect(),
                items: set.atoms.iter().filter_map(Atom::item).collect(),
                units: asked.units.clone(),
            };
            let term = |at: &usize| atoms.of.iter().position(|a| a == at);
            CompGroup {
                without: gone.iter().filter_map(term).collect(),
                average: set.average().map(rounded),
                rows: self.rows(set, &asked, ROWS_WITHOUT, false),
            }
        });
        groups.filter(|g| !g.rows.is_empty()).collect()
    }

    /// The comps on the set's boards, best first, at most `top`.
    fn comp_rows(&self, set: &Set, asked: &Asked, top: usize) -> Vec<CompRow> {
        let rows = self.rows(set, asked, top, false);
        if rows.len() < FEW_ROWS {
            self.rows(set, asked, top, true)
        } else {
            rows
        }
    }

    /// Each comp is one depth of its own trait, the one most of its boards here go to, and its
    /// numbers are those boards'. `every_depth`: the others enough of them go to as well. With
    /// nothing typed a comp is all its boards, shown at that depth.
    fn rows(&self, set: &Set, asked: &Asked, top: usize, every_depth: bool) -> Vec<CompRow> {
        let mut all = vec![[0u32; DEPTHS]; self.comps.len()];
        let mut late = all.clone();
        let depth = |b: BoardNo| self.explorer.on.depth(b);
        for &b in &set.boards {
            if let Some(comp) = self.comp_of(b) {
                let (comp, depth) = (usize::from(comp.0), usize::from(depth(b)));
                all[comp][depth] += 1;
                late[comp][depth] += u32::from(self.level(b) >= 8);
            }
        }
        let n = set.len() as f64;
        let floor = (0.1 * n).min(40.0).max((0.01 * n).min(300.0)).max(8.0);
        let whole = set.atoms.is_empty();
        let mut rows: Vec<Row> = Vec::new();
        for (at, (all, late)) in all.iter().zip(&late).enumerate() {
            if f64::from(all.iter().sum::<u32>()) < floor {
                continue;
            }
            let usual = most(if late.iter().any(|&n| n > 0) {
                late
            } else {
                all
            });
            for (depth, &boards) in all.iter().enumerate() {
                let listed = if depth == usual {
                    boards as usize >= MIN_BOARDS
                } else {
                    every_depth && !whole && depth > 0 && f64::from(boards) >= floor
                };
                if listed {
                    rows.push(Row {
                        comp: CompNo(at as u8),
                        depth: depth as u8,
                        boards: Vec::with_capacity(boards as usize),
                        sum: Sum::default(),
                    });
                }
            }
        }
        for (b, score) in self.scored(set) {
            let Some(comp) = self.comp_of(b) else {
                continue;
            };
            let row = rows
                .iter_mut()
                .find(|r| r.comp == comp && (whole || r.depth == depth(b)));
            if let Some(row) = row {
                row.boards.push(b);
                row.sum.add(score);
            }
        }
        let average = |r: &Row| set.average_of(r.sum);
        rows.sort_by(|a, b| average(a).total_cmp(&average(b)));
        rows.truncate(top);
        rows.iter()
            .map(|r| self.pictured(r, rounded(set.average_of(r.sum)), asked))
            .collect()
    }

    fn pictured(&self, row: &Row, average: f64, asked: &Asked) -> CompRow {
        let info = self.explorer.comp_info(row.comp);
        let own = info.own.filter(|_| row.depth > 0);
        let own = own.map(|of| Step {
            of,
            count: row.depth,
        });
        let others = asked.steps.iter().filter(|s| Some(s.of) != info.own);
        let steps: Vec<Step> = own.iter().chain(others).copied().collect();
        let (carriers, rest) = self.picture(&row.boards, asked, &steps);
        let name = &self.comp(row.comp).name;
        CompRow {
            key: name.key.clone(),
            name: name.name.clone(),
            average,
            boards: row.sum.n,
            depth: own.map(|step| self.trait_step(step)),
            carriers,
            unit_ids: rest.iter().map(|&u| self.unit_id(u).to_owned()).collect(),
            level: info.level,
            reroll: info.reroll.map(|u| self.unit_id(u).to_owned()),
        }
    }

    fn trait_step(&self, step: Step) -> TraitStep {
        TraitStep {
            trait_id: self.trait_id(step.of).to_owned(),
            count: step.count.into(),
        }
    }

    pub(super) fn trait_id(&self, t: TraitNo) -> &str {
        &self.catalog.traits[usize::from(t.0)].id
    }

    /// How a board suits a picture at these steps, higher better: a later level first, then one
    /// that reaches them without an emblem, and goes no further in a trait that was typed.
    fn suits(&self, b: BoardNo, asked: &Asked, steps: &[Step]) -> usize {
        let units = Units::of(self.units_of(b));
        let mut bare = 2;
        for step in steps {
            let info = self.explorer.trait_info(step.of);
            let n = units.shared(info.members).len() as u8;
            if info.reached(n) != step.count {
                bare = 0;
                break;
            }
            if n > step.count && asked.steps.iter().any(|s| s.of == step.of) {
                bare = 1;
            }
        }
        usize::from(self.level(b).clamp(6, 8) - 6) * 3 + bare
    }

    /// Everyone on it who carries items, with what they usually hold, then the rest.
    fn picture(
        &self,
        boards: &[BoardNo],
        asked: &Asked,
        steps: &[Step],
    ) -> (Vec<CompCarrier>, Vec<UnitNo>) {
        let few = thin(boards, PICTURED);
        let n = few.len() as f64;
        let units = self.columns.units.len();
        let mut holds = vec![0u32; units];
        // By item asked for, who has it.
        let mut keeps = vec![vec![0u32; units]; asked.items.len()];
        let mut suited = [0u32; 9];
        let mut suits = Vec::with_capacity(few.len());
        for &b in &few {
            for unit in self.carrying(b).iter() {
                holds[usize::from(unit.0)] += 1;
            }
            if !asked.items.is_empty() {
                for copy in self.copies_of(b) {
                    for item in copy.items {
                        if let Some(at) = asked.items.iter().position(|i| i == item) {
                            keeps[at][usize::from(copy.unit.0)] += 1;
                        }
                    }
                }
            }
            let suit = self.suits(b, asked, steps);
            suited[suit] += 1;
            suits.push(suit);
        }
        let enough = (0.05 * n).clamp(1.0, 3.0);
        let best = (0..suited.len()).rev().find(|&suit| {
            let exact = suit % 3 == 2 && !asked.steps.is_empty();
            let enough = if exact { enough.max(n / 6.0) } else { enough };
            f64::from(suited[suit]) >= enough
        });
        let best = best.unwrap_or_else(|| most(&suited));
        let keepers: Vec<UnitNo> = keeps.iter().map(|k| UnitNo(most(k) as u8)).collect();
        let keepers = Units::of(&keepers);
        let pool: Vec<BoardNo> = few
            .iter()
            .zip(&suits)
            .filter(|(_, s)| **s == best)
            .map(|(&b, _)| b)
            .collect();
        let with_them = |b: &&BoardNo| Units::of(self.units_of(**b)).holds(keepers);
        let with: Vec<BoardNo> = pool.iter().filter(with_them).copied().collect();
        let shown =
            Units::of(self.units_of(self.usual_board(if with.is_empty() { &pool } else { &with })));

        let share = |u: UnitNo| f64::from(holds[usize::from(u.0)]) / n;
        let mut by_items: Vec<UnitNo> = shown.iter().filter(|&u| share(u) >= 0.12).collect();
        by_items.sort_by_key(|u| Reverse(holds[usize::from(u.0)]));
        // Whoever holds what was typed is always there.
        let worn_by: Vec<Option<UnitNo>> = keeps
            .iter()
            .map(|k| {
                shown
                    .iter()
                    .max_by_key(|u| (k[usize::from(u.0)], Reverse(u.0)))
            })
            .collect();
        let mut main: Vec<UnitNo> = Vec::new();
        for unit in worn_by.iter().flatten() {
            if !main.contains(unit) {
                main.push(*unit);
            }
        }
        let carrying = f64::from(holds.iter().sum::<u32>()) / n;
        let wanted = (carrying.round() as usize).clamp(2, 4);
        for (at, &unit) in by_items.iter().enumerate() {
            let often = at < 2 || share(unit) >= 0.25;
            if often && main.len() < wanted && !main.contains(&unit) {
                main.push(unit);
            }
        }
        let tank = |u: UnitNo| self.explorer.unit_info(u).tank;
        main.sort_by_key(|&u| (tank(u), Reverse(holds[usize::from(u.0)])));

        let theirs: Vec<Vec<ItemNo>> = main
            .iter()
            .map(|&unit| {
                let worn = asked.items.iter().zip(&worn_by);
                worn.filter(|(_, by)| **by == Some(unit))
                    .map(|(&i, _)| i)
                    .collect()
            })
            .collect();
        let asks: Vec<(UnitNo, &[ItemNo])> = main
            .iter()
            .zip(&theirs)
            .map(|(&u, items)| (u, &items[..]))
            .chain(main.iter().map(|&u| (u, &[][..])))
            .collect();
        let builds = self.usual_builds(&few, &asks);
        let carriers = main
            .iter()
            .zip(&theirs)
            .enumerate()
            .map(|(at, (&unit, typed))| {
                let build = builds[at].as_ref().or(builds[main.len() + at].as_ref());
                CompCarrier {
                    unit_id: self.unit_id(unit).to_owned(),
                    item_ids: self.item_ids(build.unwrap_or(typed)),
                }
            });
        let mut rest: Vec<UnitNo> = shown.without(Units::of(&main)).iter().collect();
        let cost = |u: UnitNo| self.explorer.unit_info(u).cost;
        rest.sort_by_key(|&u| (!asked.units.contains(&u), Reverse(cost(u))));
        (carriers.collect(), rest)
    }

    /// The board played most among these, or, where hardly any repeats, the one most like the
    /// others.
    fn usual_board(&self, boards: &[BoardNo]) -> BoardNo {
        /// Boards compared.
        const COMPARED: usize = 600;
        let mut counts: HashMap<Units, u32> = HashMap::new();
        let (mut usual, mut times) = (boards[0], 0);
        for &b in boards {
            let count = counts.entry(Units::of(self.units_of(b))).or_default();
            *count += 1;
            if *count > times {
                (usual, times) = (b, *count);
            }
        }
        if f64::from(times) >= (0.01 * boards.len() as f64).max(3.0) {
            return usual;
        }
        let some = &boards[..boards.len().min(COMPARED)];
        let mut on = vec![0u32; self.columns.units.len()];
        for &b in some {
            for unit in Units::of(self.units_of(b)).iter() {
                on[usize::from(unit.0)] += 1;
            }
        }
        // A champion on less than a third of them makes a board less like the others.
        let alike = |b: BoardNo| -> f64 {
            let units = Units::of(self.units_of(b));
            let share = |u: UnitNo| f64::from(on[usize::from(u.0)]) / some.len() as f64;
            units.iter().map(|u| share(u) - 0.3).sum()
        };
        let likest = some
            .iter()
            .rev()
            .max_by(|a, b| alike(**a).total_cmp(&alike(**b)));
        likest.copied().unwrap_or(usual)
    }
}
