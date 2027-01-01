//! What the champions of a board hold.
//!
//! One build each, to put on the board: of those most played on the boards close to it, the one that
//! placed best at the same level with as many items ([`Tally`]). Unlike the pack's
//! ([`crate::Builds`]) it is for this team, and unlike Explorer's it is a choice and no estimate to
//! show, so an item's own worth is only asked for which two go beside an emblem.

use std::cmp::Reverse;
use std::collections::BTreeMap;

use super::super::MIN_SHOWN;
use super::super::items::SLOTS;
use super::super::numbers::{ItemNo, UnitNo};
use super::super::tally::{Ended, Tally};
use super::super::{Boards, UnitCopy};
use super::{ComponentUse, Game};

/// How far a build usually moves a board's placement (a standard deviation).
const SPREAD: f64 = 0.2;
/// The best build is one of this many most played: among hundreds, the best by its numbers is a
/// lucky one.
const BUILDS: usize = 10;
/// Slots a champion fills on average for the board to show a build on it.
const MIN_FILLED: f64 = 1.0;
/// A component is listed when a board uses this many.
const MIN_COMPONENTS: f64 = 0.5;

/// An emblem of the board and the champion it goes on.
#[derive(Clone, Copy)]
pub(super) struct WornEmblem {
    pub emblem: ItemNo,
    pub by: UnitNo,
}

/// Builds by their items, sorted, and all of them added up.
#[derive(Default)]
struct Builds {
    all: Tally,
    each: BTreeMap<Vec<ItemNo>, Tally>,
}

impl Builds {
    fn add(&mut self, items: Vec<ItemNo>, finish: Ended) {
        self.all.add(finish);
        self.each.entry(items).or_default().add(finish);
    }

    fn best(&self) -> Option<Vec<ItemNo>> {
        let mut played: Vec<_> = self
            .each
            .iter()
            .filter(|(_, t)| t.boards() >= MIN_SHOWN)
            .collect();
        played.sort_by_key(|(_, t)| Reverse(t.boards()));
        played
            .into_iter()
            .take(BUILDS)
            .filter_map(|(items, t)| Some((items, t.against_rest(&self.all)?.shrunk(SPREAD))))
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(items, _)| items.clone())
    }

    /// How the builds with an item did against those without it.
    fn worth(&self, item: ItemNo) -> f64 {
        let with = self.each.iter().filter(|(items, _)| items.contains(&item));
        with.fold(Tally::default(), |sum, (_, t)| sum.plus(t))
            .against_rest(&self.all)
            .map_or(0.0, |d| d.shrunk(SPREAD))
    }
}

/// What a champion's finished builds say.
#[derive(Default)]
struct Held {
    copies: u32,
    /// Slots filled on them.
    filled: u32,
    whole: Builds,
    /// The other two items beside its emblem.
    beside: Builds,
}

impl Held {
    fn build(&self) -> Vec<ItemNo> {
        if f64::from(self.filled) < MIN_FILLED * f64::from(self.copies) {
            return Vec::new();
        }
        let most = || {
            let most = self.whole.each.iter().max_by_key(|(_, t)| t.boards());
            most.map(|(items, _)| items.clone())
        };
        self.whole.best().or_else(most).unwrap_or_default()
    }

    /// The build with its emblem in one slot: the best two beside it, else the best two of
    /// the build without it.
    fn build_beside(&self) -> Vec<ItemNo> {
        self.beside.best().unwrap_or_else(|| {
            let mut items = self.build();
            // Thief's Gloves leaves no slot.
            if items.len() < SLOTS {
                return Vec::new();
            }
            items.sort_by(|&a, &b| self.whole.worth(a).total_cmp(&self.whole.worth(b)));
            items.truncate(SLOTS - 1);
            items
        })
    }
}

impl Boards {
    /// The best build on each champion of the board, the emblem one wears last; empty for a champion
    /// that seldom holds items. Of its copies the first wears it.
    pub(super) fn best_builds(
        &self,
        near: &[Game],
        board: &[UnitNo],
        worn: &[WornEmblem],
    ) -> Vec<Vec<ItemNo>> {
        let held = self.held(near, board, worn);
        let build = |(at, unit): (usize, &UnitNo)| {
            let first = !board[..at].contains(unit);
            match worn.iter().find(|w| first && w.by == *unit) {
                Some(worn) => [held[unit].build_beside(), vec![worn.emblem]].concat(),
                None => held[unit].build(),
            }
        };
        board.iter().enumerate().map(build).collect()
    }

    fn held(&self, near: &[Game], board: &[UnitNo], worn: &[WornEmblem]) -> BTreeMap<UnitNo, Held> {
        let mut held: BTreeMap<_, _> = board.iter().map(|&u| (u, Held::default())).collect();
        for g in near {
            for UnitCopy { unit, items, .. } in self.copies_of(g.board) {
                let Some(own) = held.get_mut(&unit) else {
                    continue;
                };
                own.copies += 1;
                if !self.finished(items) {
                    own.filled += items.len() as u32;
                    continue;
                }
                own.filled += SLOTS as u32;
                let mut build = items.to_vec();
                build.sort_unstable();
                let worn = worn.iter().find(|w| w.by == unit);
                let builds = match worn.and_then(|w| build.iter().position(|&i| i == w.emblem)) {
                    Some(at) => {
                        build.remove(at);
                        &mut own.beside
                    }
                    None => &mut own.whole,
                };
                if build.iter().all(|&i| self.about(i).completed) {
                    builds.add(build, g.finish);
                }
            }
        }
        held
    }

    /// The components a board uses, the most first.
    pub(super) fn components(&self, pool: &[&Game]) -> Vec<ComponentUse> {
        let mut made = [0u32; 256];
        for g in pool {
            for i in self.items_of(g.board) {
                made[usize::from(i.0)] += 1;
            }
        }
        let mut used: BTreeMap<&str, u32> = BTreeMap::new();
        for (item, components) in self.recipes() {
            if let Some(at) = self.item(&item.id) {
                for part in components {
                    *used.entry(part).or_default() += made[usize::from(at.0)];
                }
            }
        }
        let mut used: Vec<ComponentUse> = used
            .into_iter()
            .map(|(id, n)| ComponentUse {
                item_id: id.to_owned(),
                per_board: f64::from(n) / pool.len().max(1) as f64,
            })
            .filter(|c| c.per_board >= MIN_COMPONENTS)
            .collect();
        used.sort_by(|a, b| b.per_board.total_cmp(&a.per_board));
        used
    }
}
