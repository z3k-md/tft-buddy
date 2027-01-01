//! What would change a board: an emblem, a champion swapped for another, and one who joins.

use std::cmp::Reverse;
use std::collections::BTreeMap;

use super::super::Boards;
use super::super::fit::{Change, Close};
use super::super::items::distinct;
use super::super::numbers::{ItemNo, UnitNo};
use super::super::tally::Tally;
use super::super::units::Units;
use super::{EmblemHolders, EmblemPick, Game, JoinPick, SwapPick, usual_holder};

/// The best are among this many most played, and this many of them are listed: what few play and
/// did best with is mostly luck.
const PLAYED: usize = 8;
const LISTED: usize = 5;

/// The best of those played most, best first.
fn best<K>(changes: impl Iterator<Item = (K, Change)>) -> Vec<(K, Change)> {
    let mut changes: Vec<_> = changes.collect();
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
        let against_none = |(&emblem, with)| Some((emblem, Change::between(with, &without)?));
        best(with.iter().filter_map(against_none))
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
        let mut close = Close::default();
        for g in pool {
            close.add(g.missing, g.units.without(team), g.finish);
        }
        let swaps = best(close.swaps())
            .into_iter()
            .map(|((out, into), change)| SwapPick {
                out: self.unit_id(out).to_owned(),
                into: self.unit_id(into).to_owned(),
                change,
            })
            .collect();
        let joins = best(close.joins())
            .into_iter()
            .map(|(unit, change)| JoinPick {
                unit_id: self.unit_id(unit).to_owned(),
                change,
            })
            .collect();
        (joins, swaps)
    }
}
