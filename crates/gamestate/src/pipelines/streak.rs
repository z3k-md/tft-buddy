//! The win or loss streak, right of the flame over the shop.

use std::sync::Arc;

use buddy_vision::ocr::TextReader;
use image::{Rgba, RgbaImage};

use crate::cut::{Cut, Region};
use crate::mask::{Connect, components, labels};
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
            let raw = text::read_text(self.ocr.as_ref(), &repeat(&digits, n), scale);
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
    let blobs = components(w, h, Connect::Eight, |i| ink[i] > 128);

    // The blobs clear of the edges, by index; then clusters of the tall ones whose columns
    // overlap or nearly touch.
    let kept: Vec<usize> = (0..blobs.len()).filter(|&i| !blobs[i].edge).collect();
    let tallest = kept.iter().map(|&i| blobs[i].h()).max()?;
    let mut tall: Vec<usize> = kept
        .into_iter()
        .filter(|&i| blobs[i].h() * 5 >= tallest * 3)
        .collect();
    tall.sort_by_key(|&i| blobs[i].x0);
    let join = (tallest / 3).max(2);
    let mut clusters: Vec<Vec<usize>> = Vec::new();
    for b in tall {
        match clusters.last_mut() {
            Some(c) if blobs[b].x0 <= c.iter().map(|&j| blobs[j].x1).max().unwrap_or(0) + join => {
                c.push(b)
            }
            _ => clusters.push(vec![b]),
        }
    }
    let number = clusters.pop()?;
    let x0 = number.iter().map(|&i| blobs[i].x0).min()?;
    let x1 = number.iter().map(|&i| blobs[i].x1).max()?;
    let y0 = number.iter().map(|&i| blobs[i].y0).min()?;
    let y1 = number.iter().map(|&i| blobs[i].y1).max()?;

    // The number is crisp ink on a dark plate: between its strokes there's next to none. A
    // wash of light (a lens flare, a spell) leaves ink everywhere, and is no number.
    let label = labels(&blobs, ink.len());
    let between: Vec<u32> = (y0..=y1)
        .flat_map(|y| (x0..=x1).map(move |x| (y * w + x) as usize))
        .filter(|&i| label[i].is_none())
        .map(|i| ink[i] as u32)
        .collect();
    if between.iter().sum::<u32>() > MAX_BETWEEN * between.len() as u32 {
        return None;
    }

    // Faint edges of the kept blobs stay; other blobs' ink inside the bounds goes.
    let pad = 2;
    let (x0, y0) = (x0.saturating_sub(pad), y0.saturating_sub(pad));
    let (x1, y1) = ((x1 + pad).min(w - 1), (y1 + pad).min(h - 1));
    Some(RgbaImage::from_fn(x1 - x0 + 1, y1 - y0 + 1, |x, y| {
        let i = ((y0 + y) * w + x0 + x) as usize;
        let v = match label[i] {
            Some(id) if !number.contains(&id) => 0,
            _ => ink[i],
        };
        Rgba([v, v, v, 255])
    }))
}

/// `n` copies of `digits` side by side, a word's gap apart.
fn repeat(digits: &RgbaImage, n: usize) -> RgbaImage {
    text::tile(digits, n as u32, digits.height() * 3 / 4)
}

/// The number a read of `n` copies agrees on: `n` words that read the same, or one run that is
/// the same digits `n` times over (the gaps read as nothing).
fn agreed(raw: &str, n: usize) -> Option<u32> {
    let words: Vec<&str> = raw.split_whitespace().collect();
    let parts: Vec<String> = if words.len() == n {
        words.iter().map(|w| w.to_string()).collect()
    } else {
        let chars: Vec<char> = words.concat().chars().collect();
        if chars.is_empty() || !chars.len().is_multiple_of(n) {
            return None;
        }
        chars
            .chunks(chars.len() / n)
            .map(|c| c.iter().collect())
            .collect()
    };
    let first = text::number(&parts[0])?;
    parts[1..]
        .iter()
        .all(|p| text::number(p) == Some(first))
        .then_some(first)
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
