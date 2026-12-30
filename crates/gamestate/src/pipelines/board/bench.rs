//! Where the bench stands, which isn't the same place in every arena: up to an eighth of a slot to
//! the left of most, and up to 0.55 of one to the right. Read by the usual place, a unit there would
//! seem to stand now on one slot and now on the next.
//!
//! In a recorded match it moved a third of a slot for five minutes, and back.
//!
//! So the bars over the bench say where it is ([`Bench::seen`]). Each hangs near the middle of a slot,
//! so how far they all are past the usual middles is how far the bench is moved, and as no arena moves
//! it as much as three quarters of a slot, one unit is enough to tell which slot it's on.

use super::geometry::{BENCH_PITCH, BENCH_SLOTS, bench_x};

/// The furthest to the left of the usual place a bench is looked for, in slots. Every slot looks like
/// the next, so it's looked for over one slot's width from there.
const FROM: f32 = -0.25;
/// How far off the bars must be, in slots, for the bench to be somewhere else: a champion's bar can
/// hang off to a side of it by some of that.
const ELSEWHERE: f32 = 0.2;
/// How long units must have stood still on the bench before they say where it is, each for itself, ms.
/// One held over it hardly rests that long.
const ENOUGH_MS: f32 = 2_000.0;
/// Past this much, what was seen counts half: a bench that moves mustn't be outweighed by all that was
/// seen before.
const MOST_MS: f32 = 20_000.0;
/// The most that one look counts for, ms.
const LOOK_MS: u64 = 1_000;
/// How well the bars must agree, as the length of their mean direction around a slot.
const AGREE: f32 = 0.8;
/// How far a bar over a unit that stands still may seem to move, reference units.
const STILL: f32 = 2.0;

/// Where the bench of this match's arena is, as far as the bars over it have said.
pub struct Bench {
    /// The x of its first slot, reference units from the window's centre.
    x0: f32,
    /// The bars' places in their slots, as directions around a circle one slot long, each counted by
    /// how long it stood there, and all those times together, ms.
    toward: (f32, f32),
    stood: f32,
    /// Where the last board's bars were, and when, Unix ms.
    last: Vec<f32>,
    last_ms: u64,
}

impl Default for Bench {
    fn default() -> Self {
        Self {
            x0: bench_x(0),
            toward: (0.0, 0.0),
            stood: 0.0,
            last: Vec::new(),
            last_ms: 0,
        }
    }
}

impl Bench {
    /// The x of slot `k` (0 to 8, left to right).
    pub fn x(&self, k: usize) -> f32 {
        self.x0 + BENCH_PITCH * k as f32
    }

    /// The slot nearest to `x`.
    pub fn slot(&self, x: f32) -> u8 {
        let slot = ((x - self.x0) / BENCH_PITCH).round();
        slot.clamp(0.0, (BENCH_SLOTS - 1) as f32) as u8
    }

    /// Takes in where the bars over the bench of a planning board captured at `t_ms` were. Says
    /// whether the bench turned out to be somewhere else than it was thought to be.
    pub fn seen(&mut self, bars: Vec<f32>, t_ms: u64) -> bool {
        let look_ms = t_ms.saturating_sub(self.last_ms).min(LOOK_MS) as f32;
        let stands = |x: &&f32| self.last.iter().any(|was| (was - **x).abs() <= STILL);
        for x in bars.iter().filter(stands) {
            let (sin, cos) = ((x - bench_x(0)) / BENCH_PITCH * std::f32::consts::TAU).sin_cos();
            self.toward.0 += cos * look_ms;
            self.toward.1 += sin * look_ms;
            self.stood += look_ms;
        }
        (self.last, self.last_ms) = (bars, t_ms);
        if self.stood < ENOUGH_MS {
            return false;
        }
        if self.stood > MOST_MS {
            self.toward = (self.toward.0 / 2.0, self.toward.1 / 2.0);
            self.stood /= 2.0;
        }
        let (cos, sin) = self.toward;
        if cos.hypot(sin) < AGREE * self.stood {
            return false;
        }
        let slots = sin.atan2(cos) / std::f32::consts::TAU;
        let x0 = bench_x(0) + BENCH_PITCH * ((slots - FROM).rem_euclid(1.0) + FROM);
        let elsewhere = (x0 - self.x0).abs() > ELSEWHERE * BENCH_PITCH;
        if elsewhere {
            self.x0 = x0;
        }
        elsewhere
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Units on these slots of a bench this many slots off the usual place, read for three seconds:
    /// the slots they seem to stand on.
    fn slots_on(off: f32, slots: &[usize]) -> Vec<u8> {
        let mut bench = Bench::default();
        let bars: Vec<f32> = slots
            .iter()
            .map(|&k| bench_x(k) + off * BENCH_PITCH)
            .collect();
        for t_ms in (0..=3_000).step_by(100) {
            bench.seen(bars.clone(), t_ms);
        }
        bars.iter().map(|&x| bench.slot(x)).collect()
    }

    #[test]
    fn a_unit_stands_on_its_slot_wherever_the_arena_has_its_bench() {
        for off in [-0.12, 0.0, 0.1, 0.24, 0.3, 0.55, 0.63] {
            for k in 0..BENCH_SLOTS {
                assert_eq!(slots_on(off, &[k]), [k as u8], "{off}");
            }
            assert_eq!(slots_on(off, &[0, 3, 8]), [0, 3, 8], "{off}");
        }
    }

    #[test]
    fn the_bench_is_where_most_bars_say_and_stays_while_they_hardly_differ() {
        let mut bench = Bench::default();
        // A bar can hang off to a side of its unit.
        let bars = vec![bench_x(1) + 25.0, bench_x(4) - 10.0];
        assert!((0..100).all(|n| !bench.seen(bars.clone(), n * 100)));
        assert_eq!(bench.x(0), bench_x(0));
    }

    #[test]
    fn a_bench_that_moves_is_found_again() {
        let mut bench = Bench::default();
        let bars = |off: f32| [2, 5, 7].map(|k| bench_x(k) + off * BENCH_PITCH).to_vec();
        for t_ms in (0..300_000).step_by(100) {
            bench.seen(bars(0.0), t_ms);
        }
        let moved = (300_000..)
            .step_by(100)
            .find(|&t| bench.seen(bars(0.55), t));
        assert!(moved.unwrap() < 315_000, "{moved:?}");
        assert_eq!(
            bars(0.55)
                .iter()
                .map(|&x| bench.slot(x))
                .collect::<Vec<_>>(),
            [2, 5, 7]
        );
    }

    #[test]
    fn a_unit_held_over_the_bench_doesnt_say_where_it_is() {
        let mut bench = Bench::default();
        let held = |n: u64| vec![bench_x(0) + 7.0 * n as f32];
        assert!((0..100).all(|n| !bench.seen(held(n), n * 100)));
        assert_eq!(bench.x(0), bench_x(0));
    }
}
