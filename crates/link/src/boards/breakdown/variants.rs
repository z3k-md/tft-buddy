//! What would change a board: an emblem, a champion swapped for another, and one who joins.

use std::cmp::Reverse;
use std::collections::BTreeMap;

use super::super::Boards;
use super::super::fit::Change;
use super::super::items::distinct;
use super::super::numbers::{ItemNo, UnitNo};
use super::super::tally::Tally;
use super::super::units::Units;
use super::{EmblemHolders, EmblemPick, Game, JoinPick, SwapPick, usual_holder};

/// The best are among this many most played, and this many of them are listed: what few play and
/// did best with is mostly luck.
const PLAYED: usize = 8;
const LISTED: usize = 5;

/// The best of those played most, best first, each against the boards `without` has for it. The
/// ones that can't be compared are left out.
fn best<K: Copy>(
    found: BTreeMap<K, Tally>,
    without: impl Fn(K, &Tally) -> Tally,
) -> Vec<(K, Change)> {
    let change = |(what, with): (K, Tally)| {
        let change = Change::between(&with, &without(what, &with))?;
        Some((what, change))
    };
    let mut changes: Vec<_> = found.into_iter().filter_map(change).collect();
    changes.sort_by_key(|(_, c)| Reverse(c.games));
    changes.truncate(PLAYED);
    changes.sort_by(|(_, a), (_, b)| a.delta.total_cmp(&b.delta));
    changes.truncate(LISTED);
    changes
}

impl Boards {
    /// Emblems, against the boards without any.
    pub(super) fn emblem_picks(
        &self,
        near: &[Game],
        holders: &EmblemHolders,
        board: &[UnitNo],
    ) -> Vec<EmblemPick> {
        let mut without = Tally::default();
        let mut with: BTreeMap<ItemNo, Tally> = BTreeMap::new();
        for g in near {
            let items = self.items_of(g.board).iter().copied();
            let held: Vec<ItemNo> = items.filter(|&i| self.about(i).emblem).collect();
            if held.is_empty() {
                without.add(g.finish);
            }
            for emblem in distinct(&held) {
                with.entry(emblem).or_default().add(g.finish);
            }
        }
        let holder = |emblem| usual_holder(holders, emblem, board.iter().copied());
        best(with, |_, _| without)
            .into_iter()
            .map(|(emblem, change)| EmblemPick {
                item_id: self.item_id(emblem).to_owned(),
                change,
                holder: holder(emblem).map(|unit| self.unit_id(unit).to_owned()),
            })
            .collect()
    }

    /// Champions who join, and ones swapped in, against the team without them.
    pub(super) fn joins_and_swaps(
        &self,
        pool: &[&Game],
        team: Units,
    ) -> (Vec<JoinPick>, Vec<SwapPick>) {
        // The boards with all of the team, and those of them with each champion beside it.
        let mut whole = Tally::default();
        let mut joined: BTreeMap<UnitNo, Tally> = BTreeMap::new();
        // Those with all but one of it, by who's out and who's in.
        let mut swapped: BTreeMap<(UnitNo, UnitNo), Tally> = BTreeMap::new();
        for g in pool {
            let others = g.units.without(team);
            if g.missing == Units::default() {
                whole.add(g.finish);
                for unit in others.iter() {
                    joined.entry(unit).or_default().add(g.finish);
                }
            } else if let Some(out) = g.missing.single() {
                for into in others.iter() {
                    swapped.entry((out, into)).or_default().add(g.finish);
                }
            }
        }
        let without = |unit| joined.get(&unit).map_or(whole, |with| whole.less(with));
        let swaps = best(swapped, |(_, into), _| without(into))
            .into_iter()
            .map(|((out, into), change)| SwapPick {
                out: self.unit_id(out).to_owned(),
                into: self.unit_id(into).to_owned(),
                change,
            })
            .collect();
        let joins = best(joined, |_, with| whole.less(with))
            .into_iter()
            .map(|(unit, change)| JoinPick {
                unit_id: self.unit_id(unit).to_owned(),
                change,
            })
            .collect();
        (joins, swaps)
    }
}
