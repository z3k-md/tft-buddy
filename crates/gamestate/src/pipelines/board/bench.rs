//! Where the bench stands, which isn't the same place in every arena: up to an eighth of a slot to
//! the left of most, and up to 0.55 of one to the right. Read by the usual place, a unit there would
//! seem to stand now on one slot and now on the next.
//!
//! In a recorded match it moved a third of a slot for five minutes, and back.
//!
//! So the bars over the bench say where it is ([`Bench::seen`]). Each hangs near the middle of a slot,
//! so how far they all are past the usual middles is how far the bench is moved, and as no arena moves
//! it as much as three quarters of a slot, one unit is enough to tell which slot it's on.

use std::sync::OnceLock;

use image::RgbaImage;

use super::bars;
use crate::cut::Cut;
use crate::layout::Px;
use crate::panel;
use crate::pixel::luma;
use crate::sight::{Sight, USUAL_SIZE};

// Reference units: x from the window's centre, y from its top.

pub const SLOTS: usize = 9;
/// Feet y of the bench, as its units' bars put them.
pub const FEET_Y: f32 = 1080.0;
/// A bar whose feet are below this is a bench unit's. The nearest row's reach 945; the bench's
/// mostly start at 1020, but at 960 for the tallest at three stars (Sona, Dr. Mundo).
pub const FEET_FROM: f32 = 953.0;
/// The first (leftmost) slot in most arenas, and the pitch between slots.
const FIRST_X: f32 = -748.0;
const PITCH: f32 = 163.0;

/// Where a benched unit's model stands around its slot's x: half its width, and its top and bottom
/// (feet differ by up to 60 from arena to arena).
const MODEL_HALF_W: f32 = 40.0;
const MODEL_Y: (f32, f32) = (985.0, 1070.0);
/// A slot whose mean edge strength (luma steps to the left and above, per pixel, at 1440 tall)
/// reaches this has a model on it: empty slots measure 0 to 5 on plain floor, models 5 to 15.
const BUSY: f32 = 8.0;
/// A slot with this share of its pixels in a panel's shade is under one, whose text would pass for a
/// model.
const COVERED: f32 = 0.25;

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

static USUAL_X: OnceLock<f32> = OnceLock::new();

/// Reads every board from here on with the first bench slot at `x`, in reference units from the
/// window's centre: for a recording made before a patch moved the bench. Call it before anything is
/// read. Says whether it was in time.
pub fn use_bench(x: f32) -> bool {
    USUAL_X.set(x).is_ok()
}

/// x of slot `k` (0 to 8, left to right) in most arenas.
pub fn usual_x(k: usize) -> f32 {
    USUAL_X.get_or_init(|| FIRST_X) + PITCH * k as f32
}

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
            x0: usual_x(0),
            toward: (0.0, 0.0),
            stood: 0.0,
            last: Vec::new(),
            last_ms: 0,
        }
    }
}

impl Bench {
    fn x(&self, k: usize) -> f32 {
        self.x0 + PITCH * k as f32
    }

    /// The slot nearest to `x`.
    pub fn slot(&self, x: f32) -> u8 {
        let slot = ((x - self.x0) / PITCH).round();
        slot.clamp(0.0, (SLOTS - 1) as f32) as u8
    }

    /// Takes in where the bars over the bench of a planning board captured at `t_ms` were. Says
    /// whether the bench turned out to be somewhere else than it was thought to be.
    pub fn seen(&mut self, bars: Vec<f32>, t_ms: u64) -> bool {
        let look_ms = t_ms.saturating_sub(self.last_ms).min(LOOK_MS) as f32;
        let stands = |x: &&f32| self.last.iter().any(|was| (was - **x).abs() <= STILL);
        for x in bars.iter().filter(stands) {
            let (sin, cos) = ((x - usual_x(0)) / PITCH * std::f32::consts::TAU).sin_cos();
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
        let x0 = usual_x(0) + PITCH * ((slots - FROM).rem_euclid(1.0) + FROM);
        let elsewhere = (x0 - self.x0).abs() > ELSEWHERE * PITCH;
        if elsewhere {
            self.x0 = x0;
        }
        elsewhere
    }

    /// Whether a champion stands on the bench, by the slots' pixels: a model is busy with edges where
    /// an empty slot's floor is plain, and sight knows a champion's from a little legend's or an item
    /// anvil's, which have no bar at any time. Slots under a panel say nothing.
    pub fn holds_a_champion(&self, cut: &Cut) -> bool {
        let sight = Sight::shared();
        let s = cut.screen().scale;
        let pixel = |point: (f32, f32)| {
            let (x, y) = cut.at(point);
            // A negative one is 0 in a u32.
            (x as u32, y as u32)
        };
        (0..SLOTS).map(|k| self.x(k)).any(|x| {
            let (x0, y0) = pixel((x - MODEL_HALF_W, MODEL_Y.0));
            let (x1, y1) = pixel((x + MODEL_HALF_W, MODEL_Y.1));
            let model = Px::span(x0, y0, x1, y1);
            // Edges grow denser per pixel as the frame shrinks.
            edge_strength(&cut.image, model) * s >= BUSY
                && panel::share((&cut.image).into(), model) < COVERED
                && sight.shows_a_champion(&sight.look(cut, bar_over(x, cut), USUAL_SIZE))
        })
    }
}

/// Where the bar of a unit on the slot at `x` would be, in frame pixels.
pub fn bar_over(x: f32, cut: &Cut) -> Px {
    let screen = cut.screen();
    let s = screen.scale;
    Px {
        x: (screen.centre_x() + (x - bars::WIDTH / 2.0) * s) as u32,
        y: ((FEET_Y - bars::TO_FEET) * s) as u32,
        w: (bars::WIDTH * s) as u32,
        h: (9.0 * s) as u32,
    }
}

/// Mean luma step to the left and above, per pixel, over a box of the image (clipped to it).
fn edge_strength(img: &RgbaImage, area: Px) -> f32 {
    let at = |x: u32, y: u32| luma(img.get_pixel(x, y));
    let (x1, y1) = (
        area.right().min(img.width()),
        area.bottom().min(img.height()),
    );
    let (mut sum, mut n) = (0.0f32, 0u32);
    for y in area.y.max(1)..y1 {
        for x in area.x.max(1)..x1 {
            let l = at(x, y);
            sum += (l - at(x - 1, y)).abs() + (l - at(x, y - 1)).abs();
            n += 1;
        }
    }
    if n == 0 { 0.0 } else { sum / n as f32 }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Units on these slots of a bench this many slots off the usual place, read for three seconds:
    /// the slots they seem to stand on.
    fn slots_on(off: f32, slots: &[usize]) -> Vec<u8> {
        let mut bench = Bench::default();
        let bars: Vec<f32> = slots.iter().map(|&k| usual_x(k) + off * PITCH).collect();
        for t_ms in (0..=3_000).step_by(100) {
            bench.seen(bars.clone(), t_ms);
        }
        bars.iter().map(|&x| bench.slot(x)).collect()
    }

    #[test]
    fn a_unit_stands_on_its_slot_wherever_the_arena_has_its_bench() {
        for off in [-0.12, 0.0, 0.1, 0.24, 0.3, 0.55, 0.63] {
            for k in 0..SLOTS {
                assert_eq!(slots_on(off, &[k]), [k as u8], "{off}");
            }
            assert_eq!(slots_on(off, &[0, 3, 8]), [0, 3, 8], "{off}");
        }
    }

    #[test]
    fn the_bench_is_where_most_bars_say_and_stays_while_they_hardly_differ() {
        let mut bench = Bench::default();
        // A bar can hang off to a side of its unit.
        let bars = vec![usual_x(1) + 25.0, usual_x(4) - 10.0];
        assert!((0..100).all(|n| !bench.seen(bars.clone(), n * 100)));
        assert_eq!(bench.x(0), usual_x(0));
    }

    #[test]
    fn a_bench_that_moves_is_found_again() {
        let mut bench = Bench::default();
        let bars = |off: f32| [2, 5, 7].map(|k| usual_x(k) + off * PITCH).to_vec();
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
        let held = |n: u64| vec![usual_x(0) + 7.0 * n as f32];
        assert!((0..100).all(|n| !bench.seen(held(n), n * 100)));
        assert_eq!(bench.x(0), usual_x(0));
    }
}
