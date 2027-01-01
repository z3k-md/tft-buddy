//! The board Snapshot copies into a plan (`buddy_planner::snapshot`): the last one seen this match,
//! once it stands still. `planner://board` says whether there is one.

use std::sync::{Condvar, Mutex};
use std::time::{Duration, Instant};

use buddy_match::MatchState;
use buddy_planner::{BoardSeen, EditError, EditErrorCode, LastBoard, SnapshotOutcome, ToCopy};
use buddy_system::now_ms;

use super::Planner;
use super::news::News;
use crate::locks::{lock, wait};

/// How long Snapshot waits for a board that's changing to stand still.
const STILL_WITHIN: Duration = Duration::from_secs(2);

/// The board Snapshot copies.
#[derive(Default)]
pub(super) struct Board {
    last: Mutex<LastBoard>,
    /// The live match was heard from.
    heard: Condvar,
}

impl Board {
    /// Takes the board there is now, and has `tell` tell of it when its size changed.
    fn see(&self, state: &MatchState, tell: impl FnOnce(BoardSeen)) {
        let mut last = lock(&self.last);
        let changed = last.see(state);
        self.heard.notify_all();
        if changed {
            tell(last.seen());
        }
    }

    /// The board to copy: at once in a fight, else when it stands still, or as it is `within` that
    /// long.
    fn to_copy(&self, within: Duration) -> ToCopy {
        let until = Instant::now() + within;
        let mut last = lock(&self.last);
        loop {
            let to_copy = last.to_copy(now_ms());
            let left = until.saturating_duration_since(Instant::now());
            if !to_copy.changing || left.is_zero() {
                return to_copy;
            }
            last = wait(&self.heard, last, left);
        }
    }
}

impl Planner {
    /// The match is over, and so is the board Snapshot copies: none seen before `t_ms` is this one's.
    pub(super) fn forget_board(&self, t_ms: u64) {
        let mut last = lock(&self.board.last);
        if last.forget(t_ms) {
            (self.tell)(News::Board(BoardSeen::default()));
        }
    }

    /// Keeps the board Snapshot copies up to date, and tells the windows when its size changes.
    pub(super) fn sync_board(&self, state: &MatchState) {
        self.board.see(state, |seen| (self.tell)(News::Board(seen)));
    }

    /// The board Snapshot would copy.
    pub fn board(&self) -> BoardSeen {
        lock(&self.board.last).seen()
    }

    /// Copies the last board seen this match over the active plan. Blocks for up to
    /// [`STILL_WITHIN`] while the board is changing.
    pub fn snapshot(&self) -> Result<SnapshotOutcome, EditError> {
        let _span = buddy_perf::span("planner.snapshot");
        let ToCopy {
            units,
            traits,
            round,
            changing,
        } = self.board.to_copy(STILL_WITHIN);
        if units.is_empty() {
            return Err(EditError::new(
                EditErrorCode::NoKnownUnits,
                "No board seen yet this match",
            ));
        }
        let round = round.map(|round| round.to_string());
        let emblems = buddy_planner::emblems(&self.catalog, &units, &traits);
        let (copied, state) = self.change(|store| {
            store.snapshot(&units, emblems.clone().unwrap_or_default(), now_ms())
        })?;
        let held = lock(&self.strip).holding.champions(&self.catalog);
        log::debug!(
            "planner: snapshot of {}{}: {copied:?}, emblems {emblems:?}",
            round.as_deref().unwrap_or("?"),
            if changing { ", still changing" } else { "" }
        );
        Ok(SnapshotOutcome {
            state,
            added: copied.added,
            unread: copied.unread,
            extra: copied.extra,
            round,
            changing,
            emblems_read: emblems.is_some(),
            held,
        })
    }
}

#[cfg(test)]
mod tests {
    use buddy_match::{Latest, Spot, Unit};

    use super::*;

    #[test]
    fn a_snapshot_waits_for_the_board_to_stand_still() {
        let shown = |as_of_ms| MatchState {
            units: Some(Latest {
                value: vec![Unit {
                    unit_id: Some("DA_Jinx19".into()),
                    star: Some(1),
                    spot: Spot::Hex { row: 3, column: 6 },
                }],
                as_of_ms,
            }),
            ..MatchState::default()
        };
        let board = Board::default();
        let long = Duration::from_secs(30);
        assert!(!board.to_copy(long).changing, "there's none to wait for");
        let start = now_ms();
        board.see(&shown(start), |seen| assert_eq!(seen.units, 1));
        assert!(board.to_copy(Duration::ZERO).changing);
        std::thread::scope(|s| {
            let copied = s.spawn(|| board.to_copy(long));
            for t in 1..=4 {
                board.see(&shown(start + 300 * t), |_| panic!("the same board"));
            }
            assert!(!copied.join().unwrap().changing);
        });
    }
}
