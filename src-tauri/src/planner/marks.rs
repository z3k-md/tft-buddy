//! The shop marks: each shop read matched against the plan and sent to the overlay, and a watchdog
//! that clears them when reads stop arriving.
//!
//! Each frame marks the champions the plan wants (`buddy_planner::Wanted`): every one in it, less
//! those the player ticked off this match (a marked card's tick box, `crate::windows::ticks`), which every
//! window hears of as `planner://done`.

use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use buddy_planner::api::events;
use buddy_planner::{MarkHold, ShopFrame, ShopMarks, ShopMatcher, Wanted};
use buddy_set::ShopNames;
use buddy_vision::shop::ShopRead;
use serde::Serialize;
use tauri::Emitter;

use super::{Notify, Planner, wanted};
use crate::live::service::{FrameInfo, ShopSink};
use crate::locks::lock;
use crate::status::{Shared, now_ms};
use crate::threads;

/// Refresh unchanged marks well within their 250 ms lifetime without waking the webview on
/// every capture. Changes always go out immediately.
const REFRESH_MS: u64 = 100;

/// The reader, watchdog and Settings send under the same lock, in decision order.
#[derive(Default)]
pub(super) struct Marks {
    matcher: ShopMatcher,
    hold: MarkHold,
    sent: Option<ShopMarks>,
    /// When the first frame of the cards changing now was captured, for the performance log.
    changing: Option<SystemTime>,
}

/// The marks as the overlay gets them.
#[derive(Serialize)]
struct Sent<'a> {
    #[serde(flatten)]
    marks: &'a ShopMarks,
    /// Only while the performance log is open, and only on marks that changed.
    #[serde(skip_serializing_if = "Option::is_none")]
    timing: Option<Timing>,
}

/// What the overlay times the painting of marks from (src/perf.ts).
#[derive(Serialize)]
struct Timing {
    /// "shown" when they have a mark the last ones hadn't, or else "cleared".
    what: &'static str,
    /// When the frame they're for was captured, Unix ms.
    captured_ms: f64,
}

/// Times marks that are about to be sent in answer to a frame captured at `captured_at`.
fn timing(before: Option<&ShopMarks>, next: &ShopMarks, captured_at: SystemTime) -> Option<Timing> {
    let before = before.map_or(&[][..], |b| &b.marks);
    if !buddy_perf::on() || before == next.marks {
        return None;
    }
    let shown = next.marks.iter().any(|m| !before.contains(m));
    Some(Timing {
        what: if shown { "shown" } else { "cleared" },
        captured_ms: captured_at.duration_since(UNIX_EPOCH).ok()?.as_secs_f64() * 1000.0,
    })
}

impl Marks {
    fn for_frame(
        &mut self,
        frame: &ShopFrame,
        wanted: &Wanted,
        marks_on: bool,
        superseded: bool,
        now: u64,
    ) -> Option<ShopMarks> {
        if !marks_on {
            self.hold.clear();
            return Some(ShopMarks::none(now));
        }
        // A newer capture is waiting. Let its signatures verify the names first.
        if superseded {
            return None;
        }
        let fresh = self.matcher.accept(wanted, frame, now)?;
        Some(self.hold.apply(wanted, frame, fresh, now))
    }

    fn needs_send(&self, next: &ShopMarks) -> bool {
        let Some(sent) = &self.sent else {
            return !next.marks.is_empty();
        };
        next.marks != sent.marks
            || next.expires_ms < sent.expires_ms
            || next.expires_ms - sent.expires_ms >= REFRESH_MS
    }
}

impl Planner {
    /// Matches one shop frame against the active plan's marked champions, and sends the marks
    /// to the overlay.
    fn shop_frame(&self, frame: &ShopFrame, marks_on: bool, info: FrameInfo) {
        let wanted = {
            let store = lock(&self.store);
            let mut this_match = lock(&self.this_match);
            let new_game = this_match.known.new_game(Some(info.run.pid));
            let away_ms = this_match.known.shop_read(frame);
            if let Some(ms) = away_ms {
                log::info!("planner: a new match (the shop was away {}s)", ms / 1000);
            }
            if new_game || away_ms.is_some() {
                // The cleared status first, so the windows see the new match start empty.
                self.match_began(&mut this_match, frame.t_ms);
            }
            // The status is worked out again only when the evidence changed.
            if let Some(groups) = &self.collab_groups
                && this_match.known.note_collab(groups, &self.catalog, frame)
            {
                self.sync_collab(&mut this_match, Notify::IfChanged);
            }
            let wanted = wanted(&store, &this_match.known);
            drop(this_match);
            if let Some(log) = &self.star_log {
                let _span = buddy_perf::span("star_log.shop");
                lock(log).shop(frame);
            }
            wanted
        };
        // The match and star log above need even a read overtaken by a newer frame.
        {
            let mut marks = lock(&self.marks);
            let next = marks.for_frame(frame, &wanted, marks_on, info.superseded, now_ms());
            if let Some(next) = next {
                self.send_marks(&mut marks, next, Some(info.captured_at));
                // Still, and answered: the next change is another.
                if !frame.slots.iter().any(|s| s.changed) {
                    marks.changing = None;
                }
            }
        }
        self.follow_match();
    }

    fn send_marks(&self, marks: &mut Marks, next: ShopMarks, captured_at: Option<SystemTime>) {
        if !marks.needs_send(&next) {
            return;
        }
        let _span = buddy_perf::span("marks.send");
        let sent = Sent {
            marks: &next,
            timing: captured_at.and_then(|at| timing(marks.sent.as_ref(), &next, at)),
        };
        let _ = self
            .app
            .emit_to(crate::windows::overlay::LABEL, events::MARKS, &sent);
        if let (Some(at), Some(timing)) = (captured_at, &sent.timing) {
            let since = |at: SystemTime| at.elapsed().unwrap_or_default();
            buddy_perf::took("marks.capture_to_sent", timing.what, since(at));
            if timing.what == "shown"
                && let Some(began) = marks.changing
            {
                buddy_perf::took("marks.change_to_shown", "", since(began));
            }
        }
        crate::windows::ticks::marks(&self.app, &next);
        marks.sent = (!next.marks.is_empty()).then_some(next);
    }

    /// Clears the overlay's marks now (marks turned off, reads stopped).
    pub fn clear_marks(&self) {
        let mut marks = lock(&self.marks);
        marks.hold.clear();
        marks.changing = None;
        self.send_marks(&mut marks, ShopMarks::none(now_ms()), None);
    }

    pub(super) fn start_watchdog(self: &Arc<Self>) {
        let planner = Arc::downgrade(self);
        threads::spawn("buddy-marks-watchdog", "the marks watchdog", move || {
            loop {
                std::thread::sleep(Duration::from_millis(100));
                let Some(planner) = planner.upgrade() else {
                    return;
                };
                let mut marks = lock(&planner.marks);
                let now = now_ms();
                if marks.sent.as_ref().is_some_and(|s| now > s.expires_ms) {
                    marks.hold.clear();
                    planner.send_marks(&mut marks, ShopMarks::none(now), None);
                }
            }
        });
    }
}

/// The capture service's sink: shop reads become frames, ordered by epoch and seq.
pub struct MarksFeed {
    planner: Arc<Planner>,
    shared: Arc<Shared>,
    names: ShopNames,
    keys: FrameKeys,
}

/// The `(epoch, seq)` of each frame the feed sends: each run of capture, and each client size
/// within one, is a new epoch, its reads counted from 0, so the [`ShopMatcher`] takes a run that
/// follows a restart or a resize.
#[derive(Debug, Default)]
struct FrameKeys {
    epoch: u64,
    seq: u64,
    /// The run under way, and its frames' size: the next read of the same continues it.
    running: Option<(u64, (u32, u32))>,
}

impl FrameKeys {
    fn next(&mut self, frame: &FrameInfo) -> (u64, u64) {
        let run = (frame.run.generation, frame.size);
        if self.running == Some(run) {
            self.seq += 1;
        } else {
            self.epoch += 1;
            self.seq = 0;
            self.running = Some(run);
        }
        (self.epoch, self.seq)
    }

    /// Capture stopped or restarted: the next read starts a new run.
    fn restart(&mut self) {
        self.running = None;
    }
}

impl MarksFeed {
    pub fn new(planner: Arc<Planner>, shared: Arc<Shared>) -> Self {
        let names = ShopNames::new(planner.catalog());
        Self {
            planner,
            shared,
            names,
            keys: FrameKeys::default(),
        }
    }
}

impl ShopSink for MarksFeed {
    fn changed(
        &mut self,
        changed: [bool; buddy_planner::SHOP_SLOTS],
        t_ms: u64,
        captured_at: SystemTime,
    ) {
        let mut marks = lock(&self.planner.marks);
        marks.changing.get_or_insert(captured_at);
        if let Some(next) = marks.hold.invalidate(changed, t_ms) {
            self.planner.send_marks(&mut marks, next, Some(captured_at));
        }
    }

    fn read(&mut self, read: &ShopRead, info: FrameInfo) {
        let _span = buddy_perf::span("marks");
        let (epoch, seq) = self.keys.next(&info);
        let frame = {
            let _span = buddy_perf::span("marks.names");
            crate::live::shop::frame(&self.names, read, epoch, seq, info.t_ms)
        };
        if frame.visible {
            crate::windows::collab_badge::dock_seen(frame.t_ms);
        }
        let settings = self.shared.settings();
        // Marks while the game is in front or the planner panel is open over it; none while
        // alt-tabbed. The window as it is now; the game the frame came from, as it was then.
        let game_seen = self.shared.game().is_some_and(|g| {
            g.pid == info.run.pid
                && !g.minimized
                && (g.foreground || crate::windows::panel::is_over_game())
        });
        self.planner
            .shop_frame(&frame, settings.shop_marks && game_seen, info);
    }

    /// Only the Collab group comes from the trait lines, and once it's known it stays.
    fn wants_traits(&self) -> bool {
        self.planner.collab_groups.is_some()
            && !lock(&self.planner.this_match).known.collab_settled()
    }

    fn restart(&mut self) {
        self.keys.restart();
        self.planner.clear_marks();
    }
}

#[cfg(test)]
mod tests {
    use buddy_planner::{NormRect, ShopSlot, SlotKind};

    use super::*;

    /// A shop of five Jinx cards.
    fn jinx_shop((epoch, seq): (u64, u64), t_ms: u64) -> ShopFrame {
        ShopFrame {
            epoch,
            seq,
            t_ms,
            visible: true,
            slots: std::array::from_fn(|i| ShopSlot {
                kind: SlotKind::Resolved,
                candidate_ids: vec!["DA_Jinx19".into()],
                confidence: 1.0,
                changed: false,
                rect: NormRect {
                    x: 0.25 + i as f32 * 0.1,
                    y: 0.86,
                    w: 0.09,
                    h: 0.12,
                },
                traits: None,
                confirmed: false,
            }),
        }
    }

    fn wants_jinx() -> Wanted {
        Wanted::all(
            &buddy_planner::Plan {
                id: "p1".into(),
                name: "P".into(),
                source: buddy_planner::PlanSource::Mine,
                saved: true,
                units: vec![buddy_planner::PlanUnit::new("DA_Jinx19", None)],
                summons: vec![],
                bonus_traits: vec![],
                updated_ms: 0,
                schema: buddy_planner::PLAN_SCHEMA,
            },
            1,
        )
    }

    #[test]
    fn marks_skip_overtaken_reads_and_only_throttle_unchanged_refreshes() {
        let wanted = wants_jinx();
        let mut marks = Marks::default();
        assert!(
            marks
                .for_frame(&jinx_shop((1, 0), 1000), &wanted, true, true, 1020)
                .is_none()
        );
        let mut next = marks
            .for_frame(&jinx_shop((1, 0), 1017), &wanted, true, false, 1021)
            .unwrap();
        assert!(marks.needs_send(&next));
        marks.sent = Some(next.clone());
        next.expires_ms += 17;
        assert!(!marks.needs_send(&next));
        next.expires_ms += REFRESH_MS;
        assert!(marks.needs_send(&next));
        next.expires_ms -= REFRESH_MS;
        next.marks.pop();
        assert!(marks.needs_send(&next));
        assert!(marks.needs_send(&ShopMarks::none(1034)));
    }

    #[test]
    fn a_capture_restart_starts_a_run_the_matcher_takes() {
        let wanted = wants_jinx();
        let mut matcher = ShopMatcher::new();
        let mut keys = FrameKeys::default();
        let info = |generation: u64, size: (u32, u32)| FrameInfo {
            run: crate::live::service::Run { generation, pid: 7 },
            t_ms: 0,
            captured_at: UNIX_EPOCH,
            size,
            superseded: false,
        };
        let mut send = |keys: &mut FrameKeys, at: FrameInfo| {
            let key = keys.next(&at);
            let taken = matcher.accept(&wanted, &jinx_shop(key, 0), 0);
            (key, taken.is_some())
        };
        let big = (3440, 1440);
        assert_eq!(send(&mut keys, info(1, big)), ((1, 0), true));
        assert_eq!(send(&mut keys, info(1, big)), ((1, 1), true));
        // Without a new epoch the next run's frames would be older than these, and dropped.
        keys.restart();
        assert_eq!(send(&mut keys, info(1, big)), ((2, 0), true));
        assert_eq!(send(&mut keys, info(1, big)), ((2, 1), true));
        // A new run, even with no restart between (a late one), or a resize: a new epoch.
        assert_eq!(send(&mut keys, info(2, big)), ((3, 0), true));
        assert_eq!(send(&mut keys, info(2, (1920, 1080))), ((4, 0), true));
        assert_eq!(send(&mut keys, info(2, (1920, 1080))), ((4, 1), true));
    }
}
