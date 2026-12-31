//! The board Snapshot copies into a plan (`buddy_planner::snapshot`): the last one seen this match,
//! once it stands still. `planner://board` says whether there is one.

use std::sync::{Condvar, Mutex};
use std::time::{Duration, Instant};

use buddy_match::{MatchState, Spot};
use buddy_planner::api::events;
use buddy_planner::{
    BoardNow, BoardSeen, EditError, EditErrorCode, FieldedUnit, Hex, LastBoard, SnapshotOutcome,
    ToCopy,
};
use tauri::Emitter;

use super::Planner;
use crate::locks::{lock, wait};
use crate::status::now_ms;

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
    /// Takes the board there is now. Returns what the windows are to hear, if anything.
    fn see(&self, now: BoardNow) -> Option<BoardSeen> {
        let mut last = lock(&self.last);
        let changed = last.see(now);
        self.heard.notify_all();
        changed.then(|| last.seen())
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

/// The board `state` shows, as Snapshot follows it.
fn board_now(state: &MatchState) -> BoardNow {
    BoardNow {
        run: state.id,
        round: state.stage.map(|s| (s.value.stage, s.value.round)),
        units: state.units.as_ref().map(|known| {
            let units = known.value.iter().filter_map(fielded).collect();
            (units, known.as_of_ms)
        }),
        traits: state.traits.as_ref().map(|known| {
            let listed = known.value.iter().map(|t| (t.trait_id.clone(), t.count));
            (listed.collect(), known.as_of_ms)
        }),
    }
}

/// The unit as Snapshot copies it, `None` on the bench. The reader counts hexes as the planner
/// does: rows from the middle of the board, columns from the left.
fn fielded(unit: &buddy_match::Unit) -> Option<FieldedUnit> {
    let Spot::Hex { row, column } = unit.spot else {
        return None;
    };
    Some(FieldedUnit {
        unit_id: unit.unit_id.clone(),
        star: unit.star,
        hex: Hex { row, col: column },
    })
}

impl Planner {
    /// The match is over, and so is the board Snapshot copies: none seen before `t_ms` is this one's.
    pub(super) fn forget_board(&self, t_ms: u64) {
        if lock(&self.board.last).forget(t_ms) {
            let _ = self.app.emit(events::BOARD, BoardSeen::default());
        }
    }

    /// Keeps the board Snapshot copies up to date, and tells the windows when its size changes.
    pub(super) fn sync_board(&self, state: &MatchState) {
        if let Some(seen) = self.board.see(board_now(state)) {
            let _ = self.app.emit(events::BOARD, seen);
        }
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
        let emblems = buddy_planner::emblems(&self.catalog, &units, &traits);
        let (copied, state) = self.change(|store| {
            store.snapshot(&units, emblems.clone().unwrap_or_default(), now_ms())
        })?;
        let held = lock(&self.strip).holding.champions(&self.catalog);
        log::info!(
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
    use super::*;

    #[test]
    fn snapshot_follows_the_units_on_their_hexes_and_not_the_bench() {
        use buddy_match::{Latest, Stage, Unit};
        let unit = |id: &str, spot| Unit {
            unit_id: Some(id.into()),
            star: Some(1),
            spot,
        };
        let d7 = Spot::Hex { row: 3, column: 6 };
        let state = MatchState {
            id: 4,
            stage: Some(Latest {
                value: Stage { stage: 3, round: 2 },
                as_of_ms: 900,
            }),
            units: Some(Latest {
                value: vec![unit("DA_Olaf19", Spot::Bench(0)), unit("DA_Jinx19", d7)],
                as_of_ms: 1_000,
            }),
            traits: Some(Latest {
                value: vec![buddy_match::TraitCount {
                    trait_id: "DA_Encore19".into(),
                    count: 2,
                    active: true,
                }],
                as_of_ms: 1_200,
            }),
            ..MatchState::default()
        };
        let jinx = FieldedUnit {
            unit_id: Some("DA_Jinx19".into()),
            star: Some(1),
            hex: Hex { row: 3, col: 6 },
        };
        assert_eq!(
            board_now(&state),
            BoardNow {
                run: 4,
                round: Some((3, 2)),
                units: Some((vec![jinx], 1_000)),
                traits: Some((vec![("DA_Encore19".into(), 2)], 1_200)),
            }
        );
        assert_eq!(board_now(&MatchState::default()), BoardNow::default());
    }

    #[test]
    fn a_snapshot_waits_for_the_board_to_stand_still() {
        let shown = |as_of_ms| BoardNow {
            run: 1,
            round: Some((3, 2)),
            units: Some((
                vec![FieldedUnit {
                    unit_id: Some("DA_Jinx19".into()),
                    star: Some(1),
                    hex: Hex { row: 3, col: 6 },
                }],
                as_of_ms,
            )),
            traits: None,
        };
        let board = Board::default();
        let long = Duration::from_secs(30);
        assert!(!board.to_copy(long).changing, "there's none to wait for");
        let start = now_ms();
        assert_eq!(board.see(shown(start)), Some(BoardSeen { units: 1 }));
        assert!(board.to_copy(Duration::ZERO).changing);
        std::thread::scope(|s| {
            let copied = s.spawn(|| board.to_copy(long));
            for t in 1..=4 {
                assert_eq!(board.see(shown(start + 300 * t)), None);
            }
            assert!(!copied.join().unwrap().changing);
        });
    }
}
