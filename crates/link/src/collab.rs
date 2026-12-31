//! Collab in the stats pack: how the boards that got late placed in the games that rolled a group,
//! and the boards players end on with the champion Collab unlocks at level 10 (Sona).

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::stats::StatsPack;

/// Boards by placement, 1st to 8th.
pub type Places<T> = [T; 8];

/// One of the set's Collab groups.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StatsCollab {
    /// The group's champions, sorted, without the ones that have Collab every game.
    pub unit_ids: Vec<String>,
    /// Its games' boards that ended at level 9 or above; none from a server that doesn't say.
    #[serde(default)]
    pub late: LateBoards,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LateBoards {
    /// Those with Collab on, or Sona.
    pub collab: Places<u32>,
    pub others: Places<u32>,
}

/// The share of late boards that came in each place.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, TS)]
pub struct Late {
    pub collab: Places<f64>,
    pub others: Places<f64>,
}

/// A lineup many boards ended on with Sona, whatever the group.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StatsFinish {
    /// Sorted, with her.
    pub unit_ids: Vec<String>,
    /// Boards that ended on it or shared at least seven more champions with it; then those that came
    /// first, and first or second.
    pub count: u32,
    pub wins: u32,
    pub top2: u32,
}

/// A finish as it suits a match.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
pub struct Finish {
    pub unit_ids: Vec<String>,
    /// How many of the match's Collab group are in it.
    pub kept: usize,
    /// The share of its boards that came first or second, and first.
    pub top2: f64,
    pub win: f64,
}

impl LateBoards {
    /// Boards mixed in with the group's own that placed as the others did: some groups are seldom
    /// played late, and a dozen boards alone say more about luck than about the group.
    const PRIOR: f64 = 20.0;

    /// `None` without boards of both kinds: the prior alone says nothing of the group.
    fn shares(&self) -> Option<Late> {
        let total = |places: &Places<u32>| f64::from(places.iter().sum::<u32>());
        let (collab, others) = (total(&self.collab), total(&self.others));
        if collab == 0.0 || others == 0.0 {
            return None;
        }
        let par = self.others.map(|n| f64::from(n) / others);
        Some(Late {
            collab: std::array::from_fn(|i| {
                (f64::from(self.collab[i]) + par[i] * Self::PRIOR) / (collab + Self::PRIOR)
            }),
            others: par,
        })
    }
}

impl StatsPack {
    /// How the boards that got late placed with this group; `None` when the pack doesn't say.
    /// `group` is sorted, as the pack's are.
    pub fn late_collab(&self, group: &[String]) -> Option<Late> {
        self.collab
            .iter()
            .flatten()
            .find(|c| c.unit_ids == group)?
            .late
            .shares()
    }

    /// The boards to end on with Sona, the best for this group first; for no group, the best.
    ///
    /// Players with Collab end on the same few boards whatever the group, on those with two of its
    /// champions far more often than on those with none: they're already there. So those come first,
    /// then the ones with one. A third makes no more difference.
    pub fn finishes_for(&self, group: &[String]) -> Vec<Finish> {
        const ENOUGH: usize = 2;
        let mut finishes: Vec<Finish> = self
            .finishes
            .iter()
            .flatten()
            .filter(|f| f.count > 0)
            .map(|f| Finish {
                kept: f.unit_ids.iter().filter(|id| group.contains(id)).count(),
                top2: f64::from(f.top2) / f64::from(f.count),
                win: f64::from(f.wins) / f64::from(f.count),
                unit_ids: f.unit_ids.clone(),
            })
            .collect();
        finishes.sort_by(|a, b| {
            let kept = |f: &Finish| f.kept.min(ENOUGH);
            kept(b).cmp(&kept(a)).then(b.top2.total_cmp(&a.top2))
        });
        finishes
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_groups_late_boards_say_more_the_more_of_them_there_are() {
        // Half of the others came 1st and half 8th.
        let others = [100, 0, 0, 0, 0, 0, 0, 100];
        let first = |boards| {
            let collab = [boards, 0, 0, 0, 0, 0, 0, 0];
            LateBoards { collab, others }.shares().unwrap().collab[0]
        };
        assert!((0.5..0.55).contains(&first(1)));
        assert_eq!(first(20), 0.75);
        assert!(first(2000) > 0.99);
        let shares = LateBoards {
            collab: [7, 3, 2, 0, 1, 0, 0, 4],
            others,
        }
        .shares()
        .unwrap();
        assert!((shares.collab.iter().sum::<f64>() - 1.0).abs() < 1e-9);
    }

    #[test]
    fn a_group_nobody_played_late_has_no_shares() {
        let (some, none) = ([5; 8], [0; 8]);
        let shares = |collab, others| LateBoards { collab, others }.shares();
        assert!(shares(some, some).is_some());
        assert_eq!(shares(none, some), None);
        assert_eq!(shares(some, none), None);
        assert_eq!(shares(none, none), None);
    }
}
