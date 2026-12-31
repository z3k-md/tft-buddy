//! The plan strip (`buddy_planner::strip`): what the player has in the live match beside the lit
//! plans, sent to its window (`crate::windows::strip`).

use std::collections::BTreeSet;

use buddy_match::MatchState;
use buddy_planner::api::events;
use buddy_planner::{FlagColor, HeldUnit, Holding, Plan, PlanStrip};
use tauri::Emitter;

use super::Planner;
use crate::locks::lock;
use crate::status::now_ms;
use crate::windows;

/// How often an unchanged strip is sent again, so an overlay page that loaded late catches up.
const REFRESH_MS: u64 = 2_000;
/// How recently the board must have been seen to say what the player has.
const BOARD_FRESH_MS: u64 = 1_000;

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
            || !next.rows.is_empty() && now.saturating_sub(self.sent_ms) >= REFRESH_MS
    }
}

impl Planner {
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
            .emit_to(windows::strip::LABEL, events::STRIP, &next);
        windows::strip::shows(&next);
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
        assert!(strip.needs_send(&shown, 10_000 + REFRESH_MS));
        assert!(strip.needs_send(&hidden, 10_200));
    }
}
