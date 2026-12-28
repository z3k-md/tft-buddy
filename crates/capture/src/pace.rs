//! When a capture takes the next frame.

use std::time::{Duration, Instant};

/// Keep the sampling clock on its own cadence. A callback just early for one tick shouldn't
/// cost a whole display frame, and one just late shouldn't push back every following tick.
/// After a stall start over, without a burst of catch-up copies.
pub(crate) fn due(next: &mut Option<Instant>, now: Instant, interval: Duration) -> bool {
    let tick = next.unwrap_or(now);
    if tick.saturating_duration_since(now) > (interval / 4).min(Duration::from_millis(2)) {
        return false;
    }
    *next = Some(if now.saturating_duration_since(tick) >= interval {
        now + interval
    } else {
        tick + interval
    });
    true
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
                let mut next = None;
                let count = (0..hz * 10)
                    .filter(|i| {
                        let at = start
                            + Duration::from_secs_f64(*i as f64 / hz as f64)
                            + Duration::from_millis((*i % 2) as u64);
                        due(&mut next, at, interval)
                    })
                    .count();
                assert_eq!(count, fps * 10, "{fps} fps at {hz} Hz");
            }
            let mut next = Some(start);
            let resumed = start + Duration::from_secs(2);
            assert!(due(&mut next, resumed, interval));
            assert!(!due(&mut next, resumed + interval / 2, interval));
        }
    }
}
