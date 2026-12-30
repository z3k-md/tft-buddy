//! A capture's [`Watcher`]: when it's due a frame, and handing it one.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::pace::due;
use crate::{RawFrame, Watcher};

/// The watcher and its place in time. What it does wrong never stops the capture, which others
/// need.
pub(crate) struct Watching {
    watcher: Arc<dyn Watcher>,
    /// The spacing `next` was worked out with.
    interval: Duration,
    next: Option<Instant>,
    /// When it was last due one.
    last: Option<Instant>,
    /// A panic of its was reported: once is enough.
    warned: bool,
}

impl Watching {
    pub fn new(watcher: Arc<dyn Watcher>) -> Self {
        Self {
            watcher,
            interval: Duration::ZERO,
            next: None,
            last: None,
            warned: false,
        }
    }

    /// Whether to show it the frame that has come at `now`.
    pub fn due(&mut self, now: Instant) -> bool {
        let interval = self.watcher.interval();
        if std::mem::replace(&mut self.interval, interval) != interval {
            // Not a whole one of the old: that may be far longer.
            self.next = self.last.map(|last| last + interval);
        }
        let due = due(&mut self.next, now, interval);
        if due && let Some(last) = self.last.replace(now) {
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
    #[cfg_attr(target_os = "macos", allow(dead_code))]
    pub fn interval(&self) -> Duration {
        self.watcher.interval()
    }

    pub fn show(&mut self, frame: RawFrame<'_>) {
        let seen = catch_unwind(AssertUnwindSafe(|| self.watcher.see(frame)));
        if seen.is_err() && !std::mem::replace(&mut self.warned, true) {
            log::warn!("what watches the capture panicked on a frame");
        }
    }
}

/// How far apart the frames handed to the consumer are, for the performance log: those after a look
/// of the watcher's, which holds the capture up, apart from the rest.
#[derive(Default)]
pub(crate) struct Gaps {
    last: Option<Instant>,
    looked: bool,
}

impl Gaps {
    pub fn handed_on(&mut self, now: Instant) {
        let after = if std::mem::take(&mut self.looked) {
            "after a look"
        } else {
            "alone"
        };
        if let Some(last) = self.last.replace(now) {
            buddy_perf::took("capture.gap", after, now.saturating_duration_since(last));
        }
    }

    pub fn looked(&mut self) {
        self.looked = true;
    }

    /// None are being handed on: the time until the next says nothing.
    pub fn rested(&mut self) {
        *self = Self::default();
    }
}

/// How much of a frame is read to tell whether the CPU keeps it in its cache, and how often.
#[cfg_attr(target_os = "macos", allow(dead_code))]
const TRIED: usize = 64 * 1024;
#[cfg_attr(target_os = "macos", allow(dead_code))]
const TRIES: usize = 4;
/// Bytes a nanosecond copied the second time over, under which the memory isn't cached: that's
/// several times what uncached memory gives, and a tenth of what a cache does.
#[cfg_attr(target_os = "macos", allow(dead_code))]
const CACHED: f64 = 1.0;

/// Whether a mapped frame can be looked at in place. Some drivers map it as memory the CPU doesn't
/// cache, where each look at a pixel is a trip to it: there, a copy comes first.
#[cfg_attr(target_os = "macos", allow(dead_code))]
pub(crate) fn quick_to_read(pixels: &[u8]) -> bool {
    let some = &pixels[..pixels.len().min(TRIED)];
    // Nothing to read, and any tick of the clock would be too long for it.
    if some.is_empty() {
        return true;
    }
    let mut copy = vec![0; some.len()];
    let mut read = || {
        let started = Instant::now();
        copy.copy_from_slice(some);
        std::hint::black_box(&copy);
        started.elapsed()
    };
    read();
    // The quickest: another thread may take the CPU during any of them.
    let best = (0..TRIES).map(|_| read()).min().unwrap_or_default();
    some.len() as f64 >= CACHED * best.as_nanos() as f64
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::SystemTime;

    use super::*;

    /// Wants a frame every 100 ms, and panics on narrow ones.
    #[derive(Default)]
    struct Seen(Mutex<Vec<u32>>);

    impl Watcher for Seen {
        fn interval(&self) -> Duration {
            Duration::from_millis(100)
        }
        fn see(&self, frame: RawFrame<'_>) {
            assert!(frame.width > 1);
            self.0.lock().unwrap().push(frame.width);
        }
    }

    fn frame(width: u32) -> RawFrame<'static> {
        RawFrame {
            pixels: &[],
            pitch: 0,
            width,
            height: 0,
            captured_at: SystemTime::now(),
        }
    }

    #[test]
    fn a_watcher_keeps_its_own_pace() {
        let mut watching = Watching::new(Arc::new(Seen::default()));
        let start = Instant::now();
        let times = (0..20).map(|i| start + Duration::from_millis(50 * i));
        assert_eq!(times.filter(|&at| watching.due(at)).count(), 10);
    }

    /// Wants a frame a second until it's woken, then every 100 ms.
    struct Sleeper(AtomicBool);

    impl Watcher for Sleeper {
        fn interval(&self) -> Duration {
            Duration::from_millis(if self.resting() { 1_000 } else { 100 })
        }
        fn resting(&self) -> bool {
            self.0.load(Ordering::Relaxed)
        }
        fn see(&self, _: RawFrame<'_>) {}
    }

    #[test]
    fn a_new_pace_counts_from_the_last_look() {
        let sleeper = Arc::new(Sleeper(AtomicBool::new(true)));
        let mut watching = Watching::new(sleeper.clone());
        let start = Instant::now();
        let mut due = |ms| watching.due(start + Duration::from_millis(ms));
        assert!(due(0) && !due(500) && due(1_000));
        sleeper.0.store(false, Ordering::Relaxed);
        assert!(!due(1_050));
        assert!(due(1_100) && due(1_200), "not a second after the last");
        sleeper.0.store(true, Ordering::Relaxed);
        assert!(!due(1_300) && !due(2_100) && due(2_200));
    }

    #[test]
    fn a_watcher_that_panics_sees_the_next_frame() {
        let seen = Arc::new(Seen::default());
        let mut watching = Watching::new(seen.clone());
        watching.show(frame(1));
        watching.show(frame(2));
        assert_eq!(*seen.0.lock().unwrap(), [2]);
    }

    #[test]
    fn ordinary_memory_is_quick() {
        assert!(quick_to_read(&vec![1; 1 << 20]));
        assert!(quick_to_read(&[]));
    }
}
