//! What the player has in the live match (`crate::live::live_match`), beside the lit plans.
//!
//! The units go beside the plans as the plan strip (`buddy_planner::strip`), sent to its window
//! (`crate::windows::strip`) as `planner://strip`, and the last board they stood on this match is what
//! Snapshot copies into a plan (`buddy_planner::snapshot`), once it stands still;
//! `planner://board` says whether there is one.

use std::collections::BTreeSet;
use std::sync::{Condvar, Mutex};
use std::time::{Duration, Instant};

use buddy_match::{MatchState, Spot};
use buddy_planner::api::events;
use buddy_planner::{
    BoardNow, BoardSeen, EditError, EditErrorCode, FieldedUnit, FlagColor, HeldUnit, Hex, Holding,
    LastBoard, Plan, PlanStrip, SnapshotOutcome, ToCopy,
};
use tauri::Emitter;

use super::Planner;
use crate::locks::{lock, wait};
use crate::status::now_ms;

/// How often an unchanged strip is sent again, so an overlay page that loaded late catches up.
const STRIP_REFRESH_MS: u64 = 2_000;
/// How recently the board must have been seen to say what the player has.
const BOARD_FRESH_MS: u64 = 1_000;

/// How long Snapshot waits for a board that's changing to stand still.
const STILL_WITHIN: Duration = Duration::from_secs(2);

/// What the player has, and the strip last sent.
#[derive(Default)]
pub(super) struct Strip {
    pub(super) holding: Holding,
    sent: PlanStrip,
    sent_ms: u64,
}

impl Strip {
    /// Whether `next` should go out now: it changed, or the one showing is due again.
    fn needs_send(&self, next: &PlanStrip, now: u64) -> bool {
        *next != self.sent
            || !next.rows.is_empty() && now.saturating_sub(self.sent_ms) >= STRIP_REFRESH_MS
    }
}

/// The board Snapshot copies.
#[derive(Default)]
pub(super) struct Board {
    /// Taken after the match's lock, and none is taken under it.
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

    /// Notes the units on the player's board, and shows the lit plans beside them or hides the strip.
    pub(super) fn sync_strip(&self, state: &MatchState, show: bool) {
        let _span = buddy_perf::span("strip.sync");
        let now = now_ms();
        let lit: Vec<(Plan, FlagColor)> = if show {
            let store = lock(&self.store);
            let lit = store.lit().into_iter();
            lit.map(|(plan, color)| (plan.clone(), color)).collect()
        } else {
            Vec::new()
        };
        // Held until the strip is out, so one with old ticks never lands after a newer.
        let this_match = lock(&self.this_match);
        let mut strip = lock(&self.strip);
        if let Some(known) = &state.units
            && let Some(units) = known.since(now.saturating_sub(BOARD_FRESH_MS))
        {
            let units = units.iter().map(|u| HeldUnit {
                unit_id: u.unit_id.as_deref(),
                star: u.star,
            });
            strip.holding.board(units, known.as_of_ms);
        }
        let next = PlanStrip::of(&lit, &self.catalog, &strip.holding, this_match.known.done());
        self.send_strip(&mut strip, next, now);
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
        let (copied, state, pending) = {
            let mut store = lock(&self.store);
            let copied = store.snapshot(&units, emblems.clone().unwrap_or_default(), now_ms())?;
            (copied, store.state(), store.pending_write())
        };
        let held = lock(&self.strip).holding.champions(&self.catalog);
        log::info!(
            "planner: snapshot of {}{}: {copied:?}, emblems {emblems:?}",
            round.as_deref().unwrap_or("?"),
            if changing { ", still changing" } else { "" }
        );
        Ok(SnapshotOutcome {
            state: self.publish(state, pending),
            added: copied.added,
            unread: copied.unread,
            extra: copied.extra,
            round,
            changing,
            emblems_read: emblems.is_some(),
            held,
        })
    }

    /// Shows a tick on the strip at once, not at the next sight of the match. Called with the
    /// match's lock held.
    pub(super) fn tick_strip(&self, done: &BTreeSet<String>) {
        let mut strip = lock(&self.strip);
        let next = strip.sent.clone().ticked(done);
        self.send_strip(&mut strip, next, now_ms());
    }

    pub fn hide_strip(&self) {
        self.send_strip(&mut lock(&self.strip), PlanStrip::default(), now_ms());
    }

    fn send_strip(&self, strip: &mut Strip, next: PlanStrip, now: u64) {
        if !strip.needs_send(&next, now) {
            return;
        }
        let _ = self
            .app
            .emit_to(crate::windows::strip::LABEL, events::STRIP, &next);
        crate::windows::strip::shows(&next);
        strip.sent = next;
        strip.sent_ms = now;
    }
}

#[cfg(test)]
mod tests {
    use buddy_planner::{StripRow, StripUnit};

    use super::*;

    #[test]
    fn the_strip_goes_out_when_it_changes_and_now_and_then_while_it_shows() {
        let shown = PlanStrip {
            rows: vec![StripRow {
                flag: None,
                units: vec![StripUnit {
                    unit_id: "DA_Jinx19".into(),
                    name: "Jinx".into(),
                    cost: 1,
                    star: None,
                    done: false,
                }],
            }],
        };
        let hidden = PlanStrip::default();
        let mut strip = Strip::default();
        assert!(!strip.needs_send(&hidden, 10_000), "hidden from the start");
        assert!(strip.needs_send(&shown, 10_000));
        strip.sent = shown.clone();
        strip.sent_ms = 10_000;
        assert!(!strip.needs_send(&shown, 10_200));
        assert!(strip.needs_send(&shown, 10_000 + STRIP_REFRESH_MS));
        assert!(strip.needs_send(&hidden, 10_200));
    }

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
