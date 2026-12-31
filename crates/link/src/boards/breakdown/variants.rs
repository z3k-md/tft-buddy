//! What would change a board: an emblem, a champion swapped for another, and one who joins.

use std::cmp::Reverse;
use std::collections::BTreeMap;

use super::super::items::distinct;
use super::super::numbers::{ItemNo, UnitNo};
use super::super::tally::{Delta, Tally};
use super::super::units::Units;
use super::super::{Boards, UnitCopy};
use super::{EmblemPick, Game, JoinPick, MIN_BOARDS, SwapPick};

/// How far an emblem or a champion usually moves a board's placement (a standard deviation).
const SPREAD: f64 = 0.4;
/// The best are among this many most played, and this many of them are listed: what few play and
/// did best with is mostly luck.
const PLAYED: usize = 8;
const LISTED: usize = 5;

struct Variant<K> {
    what: K,
    games: u32,
    delta: f64,
}

/// The best of those played most, best first. The ones that can't be compared are left out.
fn best<K: Copy>(
    found: BTreeMap<K, Tally>,
    compare: impl Fn(K, &Tally) -> Option<Delta>,
) -> Vec<Variant<K>> {
    let variant = |(what, tally): (K, Tally)| {
        let games = tally.boards();
        let delta = (games >= MIN_BOARDS).then(|| compare(what, &tally))??;
        Some(Variant {
            what,
            games,
            delta: delta.shrunk(SPREAD),
        })
    };
    let mut variants: Vec<_> = found.into_iter().filter_map(variant).collect();
    variants.sort_by_key(|v| Reverse(v.games));
    variants.truncate(PLAYED);
    variants.sort_by(|a, b| a.delta.total_cmp(&b.delta));
    variants.truncate(LISTED);
    variants
}

impl Boards {
    /// Emblems, against the boards without any.
    pub(super) fn emblem_picks(&self, near: &[Game], board: &[UnitNo]) -> Vec<EmblemPick> {
        let mut without = Tally::default();
        let mut with: BTreeMap<ItemNo, Tally> = BTreeMap::new();
        let mut on: BTreeMap<ItemNo, BTreeMap<UnitNo, u32>> = BTreeMap::new();
        for g in near {
            if !self.has_emblem(g.board) {
                without.add(g.finish);
                continue;
            }
            let mut held = Vec::new();
            for UnitCopy { unit, items, .. } in self.copies_of(g.board) {
                for &emblem in items.iter().filter(|&&i| self.kind(i).emblem) {
                    held.push(emblem);
                    if board.contains(&unit) {
                        *on.entry(emblem).or_default().entry(unit).or_default() += 1;
                    }
                }
            }
            for emblem in distinct(&held) {
                with.entry(emblem).or_default().add(g.finish);
            }
        }
        let holder = |emblem| {
            let most = on.get(&emblem)?.iter().max_by_key(|&(_, n)| n)?;
            Some(self.unit_id(*most.0).to_owned())
        };
        best(with, |_, t| t.against(&without))
            .into_iter()
            .map(|v| EmblemPick {
                item_id: self.item_id(v.what).to_owned(),
                games: v.games,
                delta: v.delta,
                holder: holder(v.what),
            })
            .collect()
    }

    /// Champions who join, against the team without them.
    pub(super) fn joins(&self, pool: &[&Game], team: Units) -> Vec<JoinPick> {
        let (whole, joined) = joined(pool, team);
        best(joined, |_, t| t.against_rest(&whole))
            .into_iter()
            .map(|v| JoinPick {
                unit_id: self.unit_id(v.what).to_owned(),
                games: v.games,
                delta: v.delta,
            })
            .collect()
    }

    /// Champions swapped in, against the team without them.
    pub(super) fn swaps(&self, pool: &[&Game], team: Units) -> Vec<SwapPick> {
        let (whole, joined) = joined(pool, team);
        let mut swapped: BTreeMap<(UnitNo, UnitNo), Tally> = BTreeMap::new();
        for g in pool {
            let Some(out) = g.missing.single() else {
                continue;
            };
            for into in g.units.without(team).iter() {
                swapped.entry((out, into)).or_default().add(g.finish);
            }
        }
        let without = |unit| joined.get(&unit).map_or(whole, |with| whole.less(with));
        best(swapped, |(_, into), t| t.against(&without(into)))
            .into_iter()
            .map(|v| SwapPick {
                out: self.unit_id(v.what.0).to_owned(),
                into: self.unit_id(v.what.1).to_owned(),
                games: v.games,
                delta: v.delta,
            })
            .collect()
    }
}

/// The boards with all of `team`, and those of them with each champion beside it.
fn joined(pool: &[&Game], team: Units) -> (Tally, BTreeMap<UnitNo, Tally>) {
    let mut whole = Tally::default();
    let mut joined: BTreeMap<UnitNo, Tally> = BTreeMap::new();
    for g in pool.iter().filter(|g| g.missing == Units::default()) {
        whole.add(g.finish);
        for unit in g.units.without(team).iter() {
            joined.entry(unit).or_default().add(g.finish);
        }
    }
    (whole, joined)
}
