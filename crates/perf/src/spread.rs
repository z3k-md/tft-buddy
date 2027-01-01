//! How a span's times are spread: a histogram whose slots are the same in every log, so windows,
//! games and logs add up to true percentiles. Averaging each window's own wouldn't.

use std::time::Duration;

/// Slots to each doubling, so one is an eighth as wide as where it starts, or less. A percentile
/// taken as a slot's middle is within 7% of the truth.
const PARTS: u64 = 8;

/// Counts by slot. Slot `i` starts at `i` µs under 8, then at `(8 + i % 8) << (i / 8 - 1)` µs
/// (`slotStart` in scripts/perf/calls.ts).
#[derive(Debug, Default)]
pub struct Spread {
    counts: Vec<u32>,
    n: usize,
}

impl Spread {
    pub fn add(&mut self, time: Duration) {
        let slot = slot(time);
        if self.counts.len() <= slot {
            self.counts.resize(slot + 1, 0);
        }
        self.counts[slot] += 1;
        self.n += 1;
    }

    pub fn n(&self) -> usize {
        self.n
    }

    /// Where the middle one lies, the lower of two: of two calls, the slow one isn't its own usual.
    pub fn median(&self) -> Duration {
        let mut left = self.n.saturating_sub(1) / 2;
        for (slot, &n) in self.counts.iter().enumerate() {
            if left < n as usize {
                return Duration::from_micros(start(slot));
            }
            left -= n as usize;
        }
        Duration::ZERO
    }

    /// The slots that have any, each followed by how many: `[slot, n, slot, n…]`.
    pub fn pairs(&self) -> Vec<u32> {
        let some = self.counts.iter().enumerate().filter(|(_, n)| **n > 0);
        some.flat_map(|(slot, n)| [slot as u32, *n]).collect()
    }
}

fn slot(time: Duration) -> usize {
    let us = time.as_micros() as u64;
    if us < PARTS {
        return us as usize;
    }
    let doublings = u64::from(us.ilog2() - PARTS.ilog2());
    ((doublings + 1) * PARTS + (us >> doublings) % PARTS) as usize
}

/// The first microsecond of a slot.
fn start(slot: usize) -> u64 {
    let slot = slot as u64;
    match slot / PARTS {
        0 => slot,
        doublings => (PARTS + slot % PARTS) << (doublings - 1),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_time_falls_in_a_slot_an_eighth_as_wide_as_its_start() {
        for us in (0..5000).chain([16_667, 1_000_000, 90_000_000]) {
            let slot = slot(Duration::from_micros(us));
            let (from, to) = (start(slot), start(slot + 1));
            assert!((from..to).contains(&us), "{us} in {from}..{to}");
            assert!(to - from <= (from / PARTS).max(1), "{from}..{to}");
        }
    }

    #[test]
    fn it_tells_the_middle_and_the_slots_that_have_any() {
        let mut spread = Spread::default();
        for us in [3, 3, 9, 1000, 1001] {
            spread.add(Duration::from_micros(us));
        }
        assert_eq!((spread.n(), spread.median()), (5, Duration::from_micros(9)));
        assert_eq!(spread.pairs(), [3, 2, 9, 1, 63, 2]);
        assert_eq!(Spread::default().median(), Duration::ZERO);
    }
}
