//! What changes a comp's board: an emblem, a champion swapped for another, and who joins.

use std::cmp::Reverse;
use std::collections::BTreeMap;

use super::super::items::distinct;
use super::super::numbers::{ItemNo, UnitNo};
use super::super::tally::{Delta, Tally};
use super::super::units::Units;
use super::super::{Boards, UnitCopy};
use super::{
    AddList, AddPick, EmblemHolderShare, EmblemPick, Game, LARGEST_TEAM, MIN_BOARDS, SwapPick,
};

/// How far an emblem or a champion usually moves a comp's placement (a standard deviation).
const SPREAD: f64 = 0.4;
/// Fewest boards with the picked emblem for who joins to be worked out from those alone.
const MIN_EMBLEM_BOARDS: usize = 200;

/// The share of the boards a variant is among that it needs to be listed, and the most listed.
struct Listing {
    share: f64,
    most: usize,
}

/// Among all the comp's boards.
const EMBLEMS: Listing = Listing {
    share: 0.01,
    most: 8,
};
/// Among the boards of the size it makes.
const ADDS: Listing = Listing {
    share: 0.015,
    most: 5,
};
/// Among the boards of the same size.
const SWAPS: Listing = Listing {
    share: 0.01,
    most: 4,
};

struct Variant<K> {
    what: K,
    games: u32,
    delta: Option<f64>,
}

impl Listing {
    /// The most played of those `found`, best first and what can't be compared last. The picked one
    /// is among them however few boards it has.
    fn rank<K: Copy + Ord>(
        &self,
        mut found: BTreeMap<K, Tally>,
        among: usize,
        picked: Option<K>,
        compare: impl Fn(&Tally) -> Option<Delta>,
    ) -> Vec<Variant<K>> {
        if let Some(picked) = picked {
            found.entry(picked).or_default();
        }
        let fewest = among as f64 * self.share;
        let enough = |boards| boards >= MIN_BOARDS && f64::from(boards) >= fewest;
        let mut rows: Vec<(K, Tally)> = found
            .into_iter()
            .filter(|(what, t)| Some(*what) == picked || enough(t.boards()))
            .collect();
        rows.sort_by_key(|(what, t)| (Some(*what) != picked, Reverse(t.boards())));
        rows.truncate(self.most);
        let variant = |(what, tally): (K, Tally)| Variant {
            what,
            games: tally.boards(),
            delta: compare(&tally).map(|d| d.shrunk(SPREAD)),
        };
        let mut variants: Vec<_> = rows.into_iter().map(variant).collect();
        let delta = |v: &Variant<K>| v.delta.unwrap_or(f64::INFINITY);
        variants.sort_by(|a, b| delta(a).total_cmp(&delta(b)));
        variants
    }
}

/// One champion for another.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Swapped {
    pub out: UnitNo,
    pub into: UnitNo,
}

impl Swapped {
    pub fn on(self, board: &[UnitNo]) -> Vec<UnitNo> {
        let swapped = |&unit: &UnitNo| if unit == self.out { self.into } else { unit };
        board.iter().map(swapped).collect()
    }
}

impl Boards {
    /// Emblems, against the comp's boards without any.
    pub(super) fn emblem_picks(&self, games: &[Game], picked: Option<ItemNo>) -> Vec<EmblemPick> {
        let mut without = Tally::default();
        let mut with: BTreeMap<ItemNo, Tally> = BTreeMap::new();
        let mut on: BTreeMap<ItemNo, BTreeMap<UnitNo, u32>> = BTreeMap::new();
        for g in games {
            if !g.emblem {
                without.add(g.finish);
                continue;
            }
            let mut held = Vec::new();
            for UnitCopy { unit, items, .. } in self.copies_of(g.board) {
                for &emblem in items.iter().filter(|&&i| self.kind(i).emblem) {
                    *on.entry(emblem).or_default().entry(unit).or_default() += 1;
                    held.push(emblem);
                }
            }
            for emblem in distinct(&held) {
                with.entry(emblem).or_default().add(g.finish);
            }
        }
        let holders = |emblem| {
            let on = on.get(&emblem).into_iter().flatten();
            let mut on: Vec<(UnitNo, u32)> = on.map(|(&unit, &n)| (unit, n)).collect();
            let held: u32 = on.iter().map(|(_, n)| n).sum();
            on.sort_by_key(|&(_, n)| Reverse(n));
            let holder = |(unit, n)| EmblemHolderShare {
                unit_id: self.unit_id(unit).to_owned(),
                share: f64::from(n) / f64::from(held),
            };
            on.into_iter().take(2).map(holder).collect()
        };
        EMBLEMS
            .rank(with, games.len(), picked, |t| t.against(&without))
            .into_iter()
            .map(|v| EmblemPick {
                item_id: self.item_id(v.what).to_owned(),
                games: v.games,
                delta: v.delta,
                holders: holders(v.what),
            })
            .collect()
    }

    /// Champions swapped in, against the board as it was.
    pub(super) fn swaps(
        &self,
        pool: &[&Game],
        base: &[UnitNo],
        picked: Option<Swapped>,
    ) -> Vec<SwapPick> {
        let own = Units::of(base);
        let mut kept = Tally::default();
        let mut swapped: BTreeMap<Swapped, Tally> = BTreeMap::new();
        let mut boards = 0;
        for g in pool.iter().filter(|g| g.distinct && g.size == base.len()) {
            boards += 1;
            let (out, into) = (own.without(g.units), g.units.without(own));
            if g.units == own {
                kept.add(g.finish);
            } else if let (Some(out), Some(into)) = (out.single(), into.single()) {
                let swap = Swapped { out, into };
                swapped.entry(swap).or_default().add(g.finish);
            }
        }
        SWAPS
            .rank(swapped, boards, picked, |t| t.against(&kept))
            .into_iter()
            .map(|v| SwapPick {
                out: self.unit_id(v.what.out).to_owned(),
                into: self.unit_id(v.what.into).to_owned(),
                games: v.games,
                delta: v.delta,
            })
            .collect()
    }

    /// Who joins `team`, against the others who do. `None` when it's full or nobody does.
    pub(super) fn joining(
        &self,
        pool: &[&Game],
        team: &[UnitNo],
        picked: Option<UnitNo>,
        emblem: Option<ItemNo>,
    ) -> Option<AddList> {
        let size = team.len() + 1;
        if size > LARGEST_TEAM {
            return None;
        }
        let team = Units::of(team);
        let joined_by = |g: &&Game| g.distinct && g.size == size && g.units.holds(team);
        let mut on: Vec<&Game> = pool.iter().copied().filter(joined_by).collect();
        if let Some(emblem) = emblem {
            let with = |g: &&Game| self.holds_item(g.board, emblem);
            if on.iter().copied().filter(with).count() >= MIN_EMBLEM_BOARDS {
                on.retain(with);
            }
        }
        let whole: Tally = on.iter().map(|g| g.finish).collect();
        let mut joined: BTreeMap<UnitNo, Tally> = BTreeMap::new();
        for g in &on {
            if let Some(unit) = g.units.without(team).single() {
                joined.entry(unit).or_default().add(g.finish);
            }
        }
        let units: Vec<AddPick> = ADDS
            .rank(joined, on.len(), picked, |t| t.against_rest(&whole))
            .into_iter()
            .map(|v| AddPick {
                unit_id: self.unit_id(v.what).to_owned(),
                games: v.games,
                share: f64::from(v.games) / on.len().max(1) as f64,
                delta: v.delta,
            })
            .collect();
        (!units.is_empty()).then(|| AddList {
            size: size as u8,
            picked: picked.map(|u| self.unit_id(u).to_owned()),
            units,
        })
    }
}
