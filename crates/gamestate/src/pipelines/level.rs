//! The player's level, "Lvl. 3", at the left end of the strip over the shop.
//!
//! A read counts only with its "Lvl." label, so a stray number from something drawn over the
//! strip isn't taken for the level. A label that won't read is read again at other sizes, then
//! brightened: the whole cut, then only the label's rows, cleared of brighter text hanging into
//! them from a tooltip, which would otherwise keep a faded label dim.

use std::borrow::Cow;
use std::iter;
use std::sync::Arc;

use buddy_vision::ocr::TextReader;
use image::{Rgba, RgbaImage};

use crate::cut::{Cut, Region, crop};
use crate::layout::Px;
use crate::mask::{Connect, components};
use crate::pipeline::Pipeline;
use crate::pixel::{Levels, Stretch, luma_int};
use crate::state::Reading;
use crate::text;

/// How much the cut is scaled up before it's read.
const SCALE: f32 = 3.0;

/// Scales to read again at when the first read gives no level. The OS engine now and then
/// reads nothing from a crisp "Lvl. 5" at one scale and reads it whole at another.
const RETRY_SCALES: [f32; 2] = [2.0, 4.0];

/// One in this many pixels at each end of the brightness range may clip in [`stretch`].
const CLIP: usize = 100;

pub struct LevelPipeline {
    pub ocr: Arc<dyn TextReader>,
}

/// The level in a read: the last word, read whole, so "S" counts as the 5 it is.
fn level(raw: &str) -> Option<u32> {
    raw.split_whitespace()
        .last()
        .and_then(text::number)
        .filter(|n| (1..=10).contains(n))
}

/// A read that shows the "Lvl." label before the number, so a read can't take a stray digit
/// from a frame with no level on it.
fn labelled(raw: &str) -> bool {
    raw.split_whitespace().count() >= 2 && raw.trim_start().to_lowercase().starts_with("lv")
}

/// The cut with the bright ink that runs off its edges painted out: text drawn over the label
/// (a tooltip's) hangs in from outside the cut, while the label sits inside it. Ink is what's
/// brighter than halfway from the cut's median to its brightest; a pixel or two of its edge
/// goes with it.
fn clear_edges(image: &RgbaImage) -> RgbaImage {
    let (w, h) = image.dimensions();
    let lumas: Vec<u32> = image.pixels().map(luma_int).collect();
    let Some(levels) = Levels::new(lumas.iter().copied()) else {
        return image.clone();
    };
    let (lo, hi) = (levels.median(), levels.max());
    let cut = (lo + hi) / 2;
    let (w, h) = (w as usize, h as usize);
    let mut gone = vec![false; w * h];
    for c in components(w as u32, h as u32, Connect::Four, |i| lumas[i] > cut) {
        if c.edge {
            c.pixels.into_iter().for_each(|i| gone[i] = true);
        }
    }
    let mut out = image.clone();
    let dark = Rgba([lo as u8, lo as u8, lo as u8, 255]);
    for y in 0..h {
        for x in 0..w {
            let (x0, y0) = (x.saturating_sub(EDGE_HALO), y.saturating_sub(EDGE_HALO));
            let (x1, y1) = ((x + EDGE_HALO).min(w - 1), (y + EDGE_HALO).min(h - 1));
            if (y0..=y1).any(|yy| (x0..=x1).any(|xx| gone[yy * w + xx])) {
                out.put_pixel(x as u32, y as u32, dark);
            }
        }
    }
    out
}

/// How far around ink running off the cut's edge is painted out with it: its soft edge.
const EDGE_HALO: usize = 2;

/// The rows the label sits in, as fractions of the cut's height, with a little room around it.
const LABEL_ROWS: (f32, f32) = (0.2, 0.85);

/// The cut's rows that hold the label.
fn label_rows(image: &RgbaImage) -> RgbaImage {
    let (w, h) = image.dimensions();
    let y0 = (h as f32 * LABEL_ROWS.0) as u32;
    let y1 = ((h as f32 * LABEL_ROWS.1) as u32).clamp(y0, h);
    let rows = Px {
        x: 0,
        y: y0,
        w,
        h: y1 - y0,
    };
    crop(image, rows)
}

/// The cut with its brightness stretched to the full range. While the screen fades, the
/// label sits dim on a dark strip and reads as nothing until it's brought back up.
fn stretch(image: &RgbaImage) -> RgbaImage {
    let Some(levels) = Levels::new(image.pixels().map(luma_int)) else {
        return image.clone();
    };
    let clip = levels.len() / CLIP;
    let s = Stretch::new(
        levels.from_bottom(clip) as f32,
        levels.from_top(clip) as f32,
    );
    let mut out = image.clone();
    for p in out.pixels_mut() {
        for c in &mut p.0[..3] {
            *c = s.channel(*c as f32);
        }
    }
    out
}

impl Pipeline for LevelPipeline {
    fn region(&self) -> Region {
        Region::Level
    }

    fn read(&mut self, cut: &Cut) -> Reading {
        let image = || Cow::Borrowed(&cut.image);
        let tries = iter::once((image(), SCALE))
            .chain(RETRY_SCALES.iter().map(|&scale| (image(), scale)))
            .chain(iter::once_with(|| (Cow::Owned(stretch(&cut.image)), SCALE)))
            // Brighter text over a dim label sets the stretch's top: the label's rows alone,
            // cleared of what runs into them, leave the label the brightest.
            .chain(iter::once_with(|| {
                let cleared = stretch(&clear_edges(&label_rows(&cut.image)));
                (Cow::Owned(cleared), SCALE)
            }));
        let reads = tries.map(|(image, scale)| {
            let raw = text::read_text(self.ocr.as_ref(), &image, scale);
            let value = level(&raw).filter(|_| labelled(&raw));
            (raw, value)
        });
        Reading::Level {
            level: text::first_value(reads, text::first),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_level_is_the_last_word() {
        assert_eq!(level("Lvi. 5"), Some(5));
        assert_eq!(level("Lvi. S"), Some(5));
        assert_eq!(level("Lvl. 10"), Some(10));
        assert_eq!(level("012"), None);
        assert_eq!(level(""), None);
    }

    #[test]
    fn a_retry_needs_the_label() {
        assert!(labelled("Lvi. 5"));
        assert!(labelled("lvl. 4"));
        assert!(!labelled("5"));
        assert!(!labelled("012"));
        assert!(!labelled("xyte"));
    }

    #[test]
    fn ink_running_off_the_edge_is_painted_out() {
        // A dim label in the middle and bright text hanging in from the top.
        let mut img = RgbaImage::from_pixel(20, 12, Rgba([10, 10, 10, 255]));
        for x in 6..14 {
            img.put_pixel(x, 8, Rgba([40, 40, 40, 255]));
        }
        for y in 0..4 {
            img.put_pixel(3, y, Rgba([240, 230, 210, 255]));
        }
        let out = clear_edges(&img);
        assert_eq!(out.get_pixel(3, 0).0, [10, 10, 10, 255]);
        assert_eq!(out.get_pixel(4, 2).0, [10, 10, 10, 255]);
        assert_eq!(out.get_pixel(8, 8).0, [40, 40, 40, 255]);
        // A bright label clear of the edges stays.
        let mut img = RgbaImage::from_pixel(20, 12, Rgba([10, 10, 10, 255]));
        for x in 6..14 {
            img.put_pixel(x, 6, Rgba([240, 230, 210, 255]));
        }
        assert_eq!(clear_edges(&img), img);
    }

    #[test]
    fn a_dim_cut_stretches_to_the_full_range() {
        let mut img = RgbaImage::from_pixel(10, 10, Rgba([20, 20, 20, 255]));
        for x in 0..10 {
            img.put_pixel(x, 0, Rgba([60, 60, 60, 255]));
        }
        let out = stretch(&img);
        assert_eq!(out.get_pixel(9, 9).0, [0, 0, 0, 255]);
        assert_eq!(out.get_pixel(5, 0).0, [255, 255, 255, 255]);
    }
}
