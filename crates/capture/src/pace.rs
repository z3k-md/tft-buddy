//! When a capture takes the next frame.

use std::time::{Duration, Instant};

/// Which of the frames that come are due, at a spacing that may change.
#[derive(Default)]
pub(crate) struct Pace {
    /// The spacing `next` was worked out with.
    interval: Duration,
    next: Option<Instant>,
    /// The last that was due.
    pub last: Option<Instant>,
}

impl Pace {
    /// Whether the frame that has come at `now` is due.
    ///
    /// The clock keeps its own cadence: a frame just early for one tick shouldn't cost a whole
    /// display frame, and one just late shouldn't push back every following tick. After a stall it
    /// starts over, without a burst of catch-up copies.
    pub fn due(&mut self, now: Instant, interval: Duration) -> bool {
        if std::mem::replace(&mut self.interval, interval) != interval {
            // Not a whole one of the old: that may be far longer.
            self.next = self.last.map(|last| last + interval);
        }
        let tick = self.next.unwrap_or(now);
        if tick.saturating_duration_since(now) > (interval / 4).min(Duration::from_millis(2)) {
            return false;
        }
        let stalled = now.saturating_duration_since(tick) >= interval;
        self.next = Some(if stalled { now } else { tick } + interval);
        self.last = Some(now);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jitter_and_non_dividing_refresh_rates_do_not_cost_ticks() {
        let start = Instant::now();
        for fps in [10, 20, 30, 60] {
            let interval = Duration::from_secs_f64(1.0 / fps as f64);
            for hz in [60, 72, 120, 144] {
                let mut pace = Pace::default();
                let count = (0..hz * 10)
                    .filter(|i| {
                        let at = start
                            + Duration::from_secs_f64(*i as f64 / hz as f64)
                            + Duration::from_millis((*i % 2) as u64);
                        pace.due(at, interval)
                    })
                    .count();
                assert_eq!(count, fps * 10, "{fps} fps at {hz} Hz");
            }
            let mut pace = Pace::default();
            assert!(pace.due(start, interval));
            let resumed = start + Duration::from_secs(2);
            assert!(pace.due(resumed, interval));
            assert!(!pace.due(resumed + interval / 2, interval));
        }
    }

    #[test]
    fn a_new_spacing_counts_from_the_last_frame_due() {
        let start = Instant::now();
        let mut pace = Pace::default();
        let mut due = |ms, every| {
            pace.due(
                start + Duration::from_millis(ms),
                Duration::from_millis(every),
            )
        };
        assert!(due(0, 1_000) && !due(500, 1_000) && due(1_000, 1_000));
        assert!(!due(1_050, 100));
        assert!(
            due(1_100, 100) && due(1_200, 100),
            "not a second after the last"
        );
        assert!(!due(1_300, 1_000) && !due(2_100, 1_000) && due(2_200, 1_000));
    }
}
