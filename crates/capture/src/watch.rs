//! A capture's [`Watcher`]: when it's due a frame, and handing it one.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::pace::Pace;
use crate::{Pixels, Watcher};

/// The watcher and its place in time. What it does wrong never stops the capture, which others
/// need.
pub(crate) struct Watching {
    watcher: Arc<dyn Watcher>,
    pace: Pace,
    /// A panic of its was reported: once is enough.
    warned: bool,
}

impl Watching {
    pub fn new(watcher: Arc<dyn Watcher>) -> Self {
        Self {
            watcher,
            pace: Pace::default(),
            warned: false,
        }
    }

    /// Whether to show it the frame that has come at `now`.
    pub fn due(&mut self, now: Instant) -> bool {
        let last = self.pace.last;
        let due = self.pace.due(now, self.interval());
        if due && let Some(last) = last {
            let name = if self.resting() {
                "capture.rest"
            } else {
                "capture.look_gap"
            };
            buddy_perf::took(name, "", now.saturating_duration_since(last));
        }
        due
    }

    /// Whether the consumer goes without.
    pub fn resting(&self) -> bool {
        self.watcher.resting()
    }

    /// How far apart the frames it wants are.
    pub fn interval(&self) -> Duration {
        self.watcher.interval()
    }

    pub fn show(&mut self, frame: Pixels<'_>, t_ms: u64) {
        let seen = catch_unwind(AssertUnwindSafe(|| self.watcher.see(frame, t_ms)));
        if seen.is_err() && !std::mem::replace(&mut self.warned, true) {
            log::warn!("what watches the capture panicked on a frame");
        }
    }
}
