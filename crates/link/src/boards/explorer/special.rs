//! Artifacts and radiants, on a champion and by who does best with one.
//!
//! Few games offer one, so they're asked of boards of every rank. What one does is how a champion
//! places with it against all its finished builds there, so that one who does well anyway gets no
//! credit for it.

use super::super::numbers::{ItemNo, UnitNo};
use super::super::{Boards, UnitCopy};
use super::holders::{BUILDS_FROM, thin};
use super::levels::Levels;
use super::sets::{Atom, Set, Starred};
use super::{HeldItem, Holder, ItemsOn, UnitSpecial, as_item, as_unit};

/// Fewest builds with one to list it. On fewer, how they rank in one region's games says little
/// about another's.
const MIN_BUILDS: f64 = 50.0;

impl Boards {
    /// What they do on each champion among `atoms`.
    pub(super) fn special_on(&self, levels: Levels, atoms: &[Atom]) -> Vec<UnitSpecial> {
        let typed: Vec<ItemNo> = atoms.iter().filter_map(as_item).collect();
        let no_item = |a: &&Atom| as_item(a).is_none();
        let others: Vec<Atom> = atoms.iter().filter(no_item).cloned().collect();
        let set = self.set(levels, atoms);
        let without = self.set(levels, &others);
        let each = atoms.iter().filter_map(as_unit).map(|asked| {
            let artifact = |i| self.kind(i).artifact && !typed.contains(&i);
            UnitSpecial {
                unit_id: self.unit_id(asked.unit).to_owned(),
                artifacts: self.those_on(&set, asked, artifact),
                radiants: self.those_on(&without, asked, |i| self.kind(i).radiant),
            }
        });
        each.collect()
    }

    fn those_on(&self, set: &Set, asked: Starred, listed: impl Fn(ItemNo) -> bool) -> ItemsOn {
        let fitted = self.fitted(set, asked, &self.prior(set, asked));
        fitted.map_or_else(ItemsOn::default, |fitted| ItemsOn {
            average: fitted.all(),
            items: self.items_on(&fitted, |i, n| listed(i) && n >= MIN_BUILDS),
        })
    }

    /// The `top` champions each artifact and radiant among `atoms` does most for.
    pub(super) fn best_on(&self, levels: Levels, atoms: &[Atom], top: usize) -> Vec<HeldItem> {
        let special = |i: &ItemNo| self.kind(*i).artifact || self.kind(*i).radiant;
        let items = atoms.iter().filter_map(as_item).filter(special);
        let each = items.map(|item| {
            let set = self.set(levels, atoms);
            HeldItem {
                item_id: self.item_id(item).to_owned(),
                boards: set.len() as u32,
                holders: self.best_with(&set, item, top),
            }
        });
        each.filter(|h| !h.holders.is_empty()).collect()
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
                let its = self.those_on(&self.set(set.levels, &atoms), asked, |i| i == item);
                let with = its.items.first()?;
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

    /// The champion as it's mostly played.
    fn usual(&self, unit: UnitNo) -> Starred {
        Starred {
            unit,
            star: self.explorer.unit_info(unit).usual_star(),
            exact: false,
        }
    }
}
