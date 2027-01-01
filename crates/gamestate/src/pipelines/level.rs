//! The player's level, "Lvl. 3", at the left end of the strip over the shop.
//!
//! A read counts only with its "Lvl." label, so a stray number from something drawn over the
//! strip isn't taken for the level. A label that won't read is read again at other sizes, then
//! brightened: the whole cut, then only the label's rows, cleared of brighter text hanging into
//! them from a tooltip, which would otherwise keep a faded label dim.

use std::iter;
use std::sync::Arc;

use buddy_vision::ocr::TextReader;
use image::{Rgba, RgbaImage};

use crate::cut::{Cut, Region, crop};
use crate::layout::Px;
use crate::mask::{Connect, components};
use crate::numbers;
use crate::pipeline::Pipeline;
use crate::pixel::{Levels, Stretch, luma_int};
use crate::state::Reading;
use crate::text;

/// The scales the cut is read at, in turn, until one gives a level: the OS engine now and then
/// reads nothing from a crisp "Lvl. 5" at one scale and reads it whole at another.
const SCALES: [f32; 3] = [3.0, 2.0, 4.0];

/// One in this many pixels at each end of the brightness range may clip in [`stretch`].
const CLIP: usize = 100;

/// How far around ink running off the cut's edge is painted out with it: its soft edge.
const EDGE_HALO: u32 = 2;

/// The rows the label sits in, as fractions of the cut's height, with a little room around it.
const LABEL_ROWS: (f32, f32) = (0.2, 0.85);

pub struct LevelPipeline {
    pub ocr: Arc<dyn TextReader>,
}

impl Pipeline for LevelPipeline {
    fn region(&self) -> Region {
        Region::Level
    }

    fn read(&mut self, cut: &Cut) -> Reading {
        let image = &cut.image;
        let read = |image: &RgbaImage, scale: f32| {
            let raw = text::read_text(self.ocr.as_ref(), image, scale);
            let value = level(&raw);
            (raw, value)
        };
        let reads = SCALES
            .iter()
            .map(|&scale| read(image, scale))
            .chain(iter::once_with(|| read(&stretch(image), SCALES[0])))
            // Brighter text over a dim label sets the stretch's top: the label's rows alone,
            // cleared of what runs into them, leave the label the brightest.
            .chain(iter::once_with(|| {
                let label = clear_edges(&label_rows(image));
                read(&stretch(&label), SCALES[0])
            }));
        Reading::Level {
            level: text::first_value(reads, text::first),
        }
    }
}

/// The level in a read: the last word after the "Lvl." label, which it may run into, read whole, so
/// "S" counts as the 5 it is.
fn level(raw: &str) -> Option<u32> {
    let (label, rest) = raw.split_once(['.', ' '])?;
    let level = numbers::number(rest.split_whitespace().last()?)?;
    (label.to_lowercase().starts_with("lv") && (1..=10).contains(&level)).then_some(level)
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
    let background = levels.median();
    let level = (background + levels.max()) / 2;
    let mut out = image.clone();
    let dark = Rgba([background as u8, background as u8, background as u8, 255]);
    let blobs = components(w, h, Connect::Four, |i| lumas[i] > level);
    for &i in blobs.iter().filter(|b| b.edge).flat_map(|b| &b.pixels) {
        let (x, y) = (i as u32 % w, i as u32 / w);
        for y in y.saturating_sub(EDGE_HALO)..=(y + EDGE_HALO).min(h - 1) {
            for x in x.saturating_sub(EDGE_HALO)..=(x + EDGE_HALO).min(w - 1) {
                out.put_pixel(x, y, dark);
            }
        }
    }
    out
}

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
    let (lo, hi) = (levels.bottom_past(CLIP), levels.top_past(CLIP));
    let s = Stretch::new(lo as f32, hi as f32);
    let mut out = image.clone();
    for p in out.pixels_mut() {
        for c in &mut p.0[..3] {
            *c = s.channel(*c as f32);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_level_is_the_last_word_after_its_label() {
        for (raw, read) in [
            ("Lvl. 10", Some(10)),
            ("lvi. S", Some(5)),
            ("Lvl.5", Some(5)),
            ("Lvl.10", Some(10)),
            ("Lvl. 12", None),
            ("Lvl.", None),
            ("5", None),
            ("xyte 5", None),
            ("", None),
        ] {
            assert_eq!(level(raw), read, "{raw}");
        }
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
