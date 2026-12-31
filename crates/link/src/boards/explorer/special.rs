//! Artifacts and radiants, on a champion and by who does best with one.
//!
//! Few games offer one, so they're asked of boards of every rank. What one does is how a champion
//! places with it against all its finished builds there, so that one who does well anyway gets no
//! credit for it.

use std::sync::{Arc, PoisonError};

use super::super::items::ItemFacts;
use super::super::numbers::{ItemNo, UnitNo};
use super::super::{Boards, UnitCopy};
use super::holders::{BUILDS_FROM, thin};
use super::levels::Levels;
use super::sets::{Atom, Set, Starred};
use super::{HeldItem, Holder, ItemOn, ItemsOn, UnitSpecial, as_item, as_unit};
use crate::held_by::{HeldBy, Holders, MOST};

/// Fewest builds with one to list it. On fewer, how they rank in one region's games says little
/// about another's.
const MIN_BUILDS: f64 = 50.0;

impl Boards {
    /// What they do on the champion among `atoms`, when there's just one.
    pub(super) fn special_on(&self, levels: Levels, atoms: &[Atom]) -> Option<UnitSpecial> {
        let mut units = atoms.iter().filter_map(as_unit);
        let asked = units.next().filter(|_| units.next().is_none())?;
        let no_item = |a: &&Atom| as_item(a).is_none();
        let others: Vec<Atom> = atoms.iter().filter(no_item).cloned().collect();
        let mut special = (*self.special_of(levels, atoms, asked)).clone();
        if others.len() < atoms.len() {
            let typed = atoms.iter().filter_map(as_item);
            let typed: Vec<&str> = typed.map(|i| self.item_id(i)).collect();
            let more = |i: &ItemOn| !typed.contains(&&i.item_id[..]);
            special.artifacts.items.retain(more);
            special.radiants = self.special_of(levels, &others, asked).radiants.clone();
        }
        Some(special)
    }

    /// Every one on a champion, on the boards with all of `atoms`, it among them.
    fn special_of(&self, levels: Levels, atoms: &[Atom], asked: Starred) -> Arc<UnitSpecial> {
        let kept = || {
            let kept = self.explorer.special.lock();
            kept.unwrap_or_else(PoisonError::into_inner)
        };
        let anywhere = levels == Levels::default() && atoms == [Atom::Unit(asked)];
        if anywhere && let Some(special) = kept().get(&asked) {
            return special.clone();
        }
        let set = self.set(levels, atoms);
        let fitted = self.fitted(&set, asked, &self.prior(&set, asked));
        let those = |listed: fn(ItemFacts) -> bool| {
            fitted.as_ref().map_or_else(ItemsOn::default, |f| ItemsOn {
                average: f.all(),
                items: self.items_on(f, |i, n| listed(self.about(i)) && n >= MIN_BUILDS),
            })
        };
        let special = Arc::new(UnitSpecial {
            unit_id: self.unit_id(asked.unit).to_owned(),
            artifacts: those(|kind| kind.artifact),
            radiants: those(|kind| kind.radiant),
        });
        if anywhere {
            kept().insert(asked, special.clone());
        }
        special
    }

    /// The `top` champions each artifact and radiant among `atoms` does most for, or with too few
    /// builds to say, who holds it most.
    pub(super) fn held_special(&self, levels: Levels, atoms: &[Atom], top: usize) -> Vec<HeldItem> {
        let special = |i: &ItemNo| self.about(*i).special();
        let items = atoms.iter().filter_map(as_item).filter(special);
        let each = items.flat_map(|item| {
            let set = self.set(levels, atoms);
            let holders = self.best_with(&set, item, top);
            if holders.is_empty() {
                return self.held_by(&set, &[item], top);
            }
            vec![HeldItem {
                item_id: self.item_id(item).to_owned(),
                boards: set.len() as u32,
                average: self.average(&set),
                holders,
            }]
        });
        each.collect()
    }

    fn best_with(&self, set: &Set, item: ItemNo, top: usize) -> Vec<Holder> {
        let mut builds = vec![0u32; self.columns.units.len()];
        for &b in &set.boards {
            for UnitCopy { unit, star, items } in self.copies_of(b) {
                if items.contains(&item) && self.usual(unit).fits(star) && self.finished(items) {
                    builds[usize::from(unit.0)] += 1;
                }
            }
        }
        let enough = (0u8..).map(UnitNo).zip(builds);
        let enough = enough.filter(|&(_, n)| f64::from(n) >= MIN_BUILDS);
        let others = set.atoms.iter().filter(|a| as_item(a) != Some(item));
        let others: Vec<Atom> = others.cloned().collect();
        let mut best: Vec<(UnitNo, Holder)> = enough
            .filter_map(|(unit, _)| {
                let asked = self.usual(unit);
                let atoms = [&others[..], &[Atom::Unit(asked)]].concat();
                let special = self.special_of(set.levels, &atoms, asked);
                let its = if self.about(item).artifact {
                    &special.artifacts
                } else {
                    &special.radiants
                };
                let with = its.items.iter().find(|i| i.item_id == self.item_id(item))?;
                let holder = Holder {
                    unit_id: self.unit_id(unit).to_owned(),
                    average: Some(with.average),
                    usual: its.average,
                    boards: with.boards,
                    item_ids: Vec::new(),
                };
                Some((unit, holder))
            })
            .collect();
        let gain = |h: &Holder| h.average.zip(h.usual).map_or(0.0, |(with, all)| with - all);
        best.sort_by(|(_, a), (_, b)| gain(a).total_cmp(&gain(b)));
        best.truncate(top);
        let asks: Vec<_> = best
            .iter()
            .map(|(unit, _)| (*unit, std::slice::from_ref(&item)))
            .collect();
        let builds = self.usual_builds(&thin(&set.boards, BUILDS_FROM), &asks);
        let holders = best
            .into_iter()
            .zip(builds)
            .map(|((_, holder), build)| Holder {
                item_ids: self.item_ids(&build.unwrap_or_default()),
                ..holder
            });
        holders.collect()
    }

    /// The champions each artifact and radiant does most for, on boards of every rank: the first of
    /// what a search for it alone finds, from one look at each champion.
    pub fn special_holders(&self) -> Holders {
        let everyone = self.everyone();
        let mut all = Holders::new();
        for unit in (0u8..).map(UnitNo).take(everyone.columns.units.len()) {
            let asked = everyone.usual(unit);
            let its = everyone.special_of(Levels::default(), &[Atom::Unit(asked)], asked);
            let Some(usual) = its.artifacts.average else {
                continue;
            };
            for on in its.artifacts.items.iter().chain(&its.radiants.items) {
                all.entry(on.item_id.clone()).or_default().push(HeldBy {
                    unit_id: everyone.unit_id(unit).to_owned(),
                    count: on.boards,
                    delta: on.average - usual,
                });
            }
        }
        for on in all.values_mut() {
            on.sort_by(|a, b| a.delta.total_cmp(&b.delta));
            on.truncate(MOST);
        }
        all
    }

    /// The champion as it's mostly played.
    fn usual(&self, unit: UnitNo) -> Starred {
        Starred {
            unit,
            star: self.explorer.unit_info(unit).usual_star(),
            exact: false,
        }
    }
}
