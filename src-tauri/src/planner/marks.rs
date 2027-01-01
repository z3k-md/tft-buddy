//! The shop marks: each shop read matched against the lit plans and sent to the overlay, and a
//! watchdog that clears them when reads stop arriving.

use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use buddy_link::now_ms;
use buddy_match::SHOP_SLOTS;
use buddy_planner::{ShopFrame, ShopMarker, ShopMarks, Wanted};
use serde::Serialize;
use ts_rs::TS;

use super::Planner;
use crate::events;
use crate::live::shop_worker::FrameInfo;
use crate::locks::lock;
use crate::threads;
use crate::windows::{overlay, ticks};

/// Refresh unchanged marks well within their 250 ms lifetime without waking the webview on
/// every capture. Changes always go out immediately.
const REFRESH_MS: u64 = 100;

/// The reader, watchdog and Settings send under the same lock, in decision order.
#[derive(Default)]
pub(super) struct Marks {
    marker: ShopMarker,
    sent: Option<ShopMarks>,
    /// When the first frame of the cards changing now was captured, for the performance log.
    changing: Option<SystemTime>,
}

/// The marks as the overlay gets them.
#[derive(Serialize, TS)]
pub struct SentMarks<'a> {
    #[serde(flatten)]
    marks: &'a ShopMarks,
    /// Only while the performance log is open, and only on marks that changed.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    timing: Option<Timing>,
}

/// What the overlay times the painting of marks from (src/perf.ts).
#[derive(Serialize, TS)]
pub struct Timing {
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
            self.marker.clear();
            return Some(ShopMarks::none(now));
        }
        // A newer capture is waiting. Let its signatures verify the names first.
        if superseded {
            return None;
        }
        self.marker.read(wanted, frame, now)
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
    /// Marks one shop frame's cards on the overlay, once the match has heard of it.
    pub(super) fn shop_frame(&self, frame: &ShopFrame, marks_on: bool, info: FrameInfo) {
        // Even a read overtaken by a newer frame counts here.
        self.note_shop(frame, info.run.pid);
        let wanted = self.wanted();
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

    /// Takes down the marks of cards that changed, before their new names are read.
    pub(super) fn cards_changed(
        &self,
        changed: [bool; SHOP_SLOTS],
        t_ms: u64,
        captured_at: SystemTime,
    ) {
        let mut marks = lock(&self.marks);
        marks.changing.get_or_insert(captured_at);
        if let Some(next) = marks.marker.cards_changed(changed, t_ms) {
            self.send_marks(&mut marks, next, Some(captured_at));
        }
    }

    fn send_marks(&self, marks: &mut Marks, next: ShopMarks, captured_at: Option<SystemTime>) {
        if !marks.needs_send(&next) {
            return;
        }
        let _span = buddy_perf::span("marks.send");
        let sent = SentMarks {
            marks: &next,
            timing: captured_at.and_then(|at| timing(marks.sent.as_ref(), &next, at)),
        };
        events::PLANNER_MARKS.send_to(&self.app, overlay::LABEL, &sent);
        if let (Some(at), Some(timing)) = (captured_at, &sent.timing) {
            let since = |at: SystemTime| at.elapsed().unwrap_or_default();
            buddy_perf::took("marks.capture_to_sent", timing.what, since(at));
            if timing.what == "shown"
                && let Some(began) = marks.changing
            {
                buddy_perf::took("marks.change_to_shown", "", since(began));
            }
        }
        ticks::marks(&self.app, &next);
        marks.sent = (!next.marks.is_empty()).then_some(next);
    }

    /// Clears the overlay's marks now (marks turned off, reads stopped).
    pub fn clear_marks(&self) {
        let mut marks = lock(&self.marks);
        marks.marker.clear();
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
                    marks.marker.clear();
                    planner.send_marks(&mut marks, ShopMarks::none(now), None);
                }
            }
        });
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
        let plan = buddy_planner::Plan {
            id: "p1".into(),
            name: "P".into(),
            source: buddy_planner::PlanSource::Mine,
            saved: true,
            units: vec![buddy_planner::PlanUnit::new("DA_Jinx19", None)],
            summons: vec![],
            bonus_traits: vec![],
            updated_ms: 0,
            schema: buddy_planner::PLAN_SCHEMA,
        };
        Wanted::lit(&[(&plan, buddy_planner::FlagColor::Green)], 1)
    }

    /// The newer frame waiting verifies the names first.
    #[test]
    fn an_overtaken_read_makes_no_marks() {
        let (wanted, shop) = (wants_jinx(), jinx_shop((1, 0), 1000));
        let mut marks = Marks::default();
        let mut read = |overtaken| marks.for_frame(&shop, &wanted, true, overtaken, 1020);
        assert!(read(true).is_none());
        assert_eq!(read(false).unwrap().marks.len(), 5);
    }

    #[test]
    fn only_a_refresh_of_unchanged_marks_waits() {
        let shop = jinx_shop((1, 0), 1000);
        let mut marks = Marks::default();
        let sent = marks.for_frame(&shop, &wants_jinx(), true, false, 1020);
        let sent = sent.unwrap();
        assert!(marks.needs_send(&sent));
        marks.sent = Some(sent.clone());
        let later = |ms| ShopMarks {
            expires_ms: sent.expires_ms + ms,
            ..sent.clone()
        };
        assert!(!marks.needs_send(&later(17)));
        assert!(marks.needs_send(&later(REFRESH_MS)));
        let mut fewer = later(17);
        fewer.marks.pop();
        assert!(marks.needs_send(&fewer));
        assert!(marks.needs_send(&ShopMarks::none(1034)));
    }
}
