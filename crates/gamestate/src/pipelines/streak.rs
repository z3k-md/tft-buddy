//! The win or loss streak, right of the flame over the shop.

use std::sync::Arc;

use buddy_vision::ocr::TextReader;
use image::{Rgba, RgbaImage};

use crate::cut::{Cut, Region};
use crate::mask::{Component, Connect, bounds, components, with_room};
use crate::numbers;
use crate::pipeline::Pipeline;
use crate::pixel::{brightest, darkest};
use crate::state::Reading;
use crate::text;

/// How the number is set out to be read: so many copies in a row, scaled up so much. The OS
/// engine reads a lone glyph ("4") as nothing but reads a row of them, and which digits it
/// misses shifts with the size; so each is tried in turn until the copies read the same.
const TRIES: [(usize, f32); 4] = [(3, 3.0), (3, 2.0), (3, 5.0), (4, 2.0)];

pub struct StreakPipeline {
    pub ocr: Arc<dyn TextReader>,
}

impl Pipeline for StreakPipeline {
    fn region(&self) -> Region {
        Region::Streak
    }

    fn read(&mut self, cut: &Cut) -> Reading {
        let Some(digits) = digits(&cut.image) else {
            return Reading::Streak { streak: None };
        };
        let reads = TRIES.iter().map(|&(n, scale)| {
            // A word's gap apart.
            let row = text::tile(&digits, n as u32, 0.75);
            let raw = text::read_text(self.ocr.as_ref(), &row, scale);
            let value = agreed(&raw, n).filter(|v| *v < 30);
            (raw, value)
        });
        Reading::Streak {
            streak: text::first_value(reads, text::first_seen),
        }
    }
}

/// How grey a pixel is: its darkest channel when it's nearly colourless, else 0. The number's
/// cream ink is bright and grey, unlike the flame's orange and the ice's blue.
fn grey(p: &Rgba<u8>) -> f32 {
    let (lo, hi) = (darkest(p) as f32, brightest(p) as f32);
    if hi < 1.0 || (hi - lo) / hi > 0.35 {
        0.0
    } else {
        lo
    }
}

/// The least the greyest pixel may be for a number to be there: just clear of a black cut's
/// noise. Ink is measured against the cut's own greyest, and a number faded out with the whole
/// screen is about 18 on a plate that's 0 (the plate is tinted, the ink grey), so the floor is
/// far below a lit number's 200; the blob checks below tell a number from anything else.
const MIN_PEAK: f32 = 12.0;

/// More than this of 255 is a stroke, and less its faint edge.
const INK: u8 = 128;

/// The most ink, on average out of 255, between the number's strokes.
const MAX_BETWEEN: u32 = 48;

/// The number alone: its ink as light on black, cut to the ink's bounds, or `None` when the
/// cut holds no ink (no streak is shown).
///
/// Ink is measured against the cut's brightest grey, so a darkened HUD reads like a lit one. The
/// number sits clear of the cut's edges, so blobs of ink that touch an edge (the grey plate's
/// point at the right, a sliver of the flame) are dropped. Of what's left, the number is the
/// rightmost cluster of tall blobs: the flame's white core sits to its left.
fn digits(image: &RgbaImage) -> Option<RgbaImage> {
    let (w, h) = image.dimensions();
    let peak = image.pixels().map(grey).fold(0.0, f32::max);
    if peak < MIN_PEAK {
        return None;
    }
    let (lo, hi) = (peak * 0.4, peak * 0.85);
    let ink: Vec<u8> = image
        .pixels()
        .map(|p| ((grey(p) - lo) / (hi - lo) * 255.0).clamp(0.0, 255.0) as u8)
        .collect();
    let blobs = components(w, h, Connect::Eight, |i| ink[i] > INK);

    // The tall blobs clear of the edges; then the last of them whose columns overlap or nearly
    // touch.
    let clear = blobs.iter().filter(|b| !b.edge);
    let tallest = clear.clone().map(Component::h).max()?;
    let mut tall: Vec<&Component> = clear.filter(|b| b.h() * 5 >= tallest * 3).collect();
    tall.sort_by_key(|b| b.x0);
    let gap = (tallest / 3).max(2);
    let mut number: Vec<&Component> = Vec::new();
    for b in tall {
        if number.iter().all(|n| b.x0 > n.x1 + gap) {
            number.clear();
        }
        number.push(b);
    }
    let at = bounds(number.iter().copied())?;

    // The number is crisp ink on a dark plate: between its strokes there's next to none. A
    // wash of light (a lens flare, a spell) leaves ink everywhere, and is no number.
    let between: Vec<u32> = (at.y..at.y + at.h)
        .flat_map(|y| (at.x..at.x + at.w).map(move |x| (y * w + x) as usize))
        .filter(|&i| ink[i] <= INK)
        .map(|i| u32::from(ink[i]))
        .collect();
    if between.iter().sum::<u32>() > MAX_BETWEEN * between.len() as u32 {
        return None;
    }

    // The strokes' faint edges stay; other blobs' ink inside the bounds goes.
    let mut own = vec![false; ink.len()];
    number
        .iter()
        .flat_map(|b| &b.pixels)
        .for_each(|&i| own[i] = true);
    let at = with_room(at, 2, w, h);
    Some(RgbaImage::from_fn(at.w, at.h, |x, y| {
        let i = ((at.y + y) * w + at.x + x) as usize;
        let v = if own[i] || ink[i] <= INK { ink[i] } else { 0 };
        Rgba([v, v, v, 255])
    }))
}

/// The number a read of `n` copies agrees on: `n` words that read the same, or one run that is
/// the same digits `n` times over (the gaps read as nothing).
fn agreed(raw: &str, n: usize) -> Option<u32> {
    let words: Vec<String> = raw.split_whitespace().map(String::from).collect();
    let copies = if words.len() == n {
        words
    } else {
        text::copies(raw, n)?
    };
    let mut numbers = copies.iter().map(|c| numbers::number(c));
    let first = numbers.next()??;
    numbers.all(|n| n == Some(first)).then_some(first)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copies_must_agree() {
        assert_eq!(agreed("4 4 4", 3), Some(4));
        assert_eq!(agreed("444", 3), Some(4));
        assert_eq!(agreed("10 10 10", 3), Some(10));
        assert_eq!(agreed("101010", 3), Some(10));
        assert_eq!(agreed("O O O", 3), Some(0));
        assert_eq!(agreed("4 4", 3), None);
        assert_eq!(agreed("4 9 4", 3), None);
        assert_eq!(agreed("4444", 3), None);
        assert_eq!(agreed("", 3), None);
    }

    /// A 70 by 48 cut: a dark plate, a cream bar for a digit in the middle, an orange flame at
    /// the left and the plate's grey point touching the right edge, all lit to `light`.
    fn plate(light: f32) -> RgbaImage {
        let l = |v: u8| (v as f32 * light) as u8;
        RgbaImage::from_fn(70, 48, |x, y| match (x, y) {
            (30..=37, 14..=34) => Rgba([l(235), l(235), l(215), 255]),
            (2..=12, 10..=38) => Rgba([l(240), l(120), l(30), 255]),
            (62..=69, 10..=38) => Rgba([l(170), l(170), l(170), 255]),
            _ => Rgba([l(30), l(28), l(32), 255]),
        })
    }

    #[test]
    fn the_number_is_cut_clear_of_flame_and_plate() {
        let d = digits(&plate(1.0)).unwrap();
        assert_eq!(d.dimensions(), (8 + 4, 21 + 4));
        assert!(d.get_pixel(0, 0).0[0] < 20);
        assert!(d.get_pixel(5, 10).0[0] > 200);
    }

    #[test]
    fn a_dimmed_number_still_cuts() {
        assert!(digits(&plate(0.45)).is_some());
    }

    #[test]
    fn a_number_faded_with_the_screen_still_cuts() {
        let faded = RgbaImage::from_fn(70, 48, |x, y| match (x, y) {
            (30..=33, 14..=34) => Rgba([18, 25, 27, 255]),
            _ => Rgba([5, 14, 17, 255]),
        });
        assert!(digits(&faded).is_some());
    }

    #[test]
    fn a_plain_plate_or_a_wash_of_light_is_no_number() {
        assert!(digits(&RgbaImage::from_pixel(70, 48, Rgba([30, 28, 32, 255]))).is_none());
        let wash = RgbaImage::from_fn(70, 48, |x, y| {
            let v = if (x + y) % 3 == 0 { 250 } else { 160 };
            Rgba([v, v, v, 255])
        });
        assert!(digits(&wash).is_none());
    }
}
