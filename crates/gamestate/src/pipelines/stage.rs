//! The stage and round, "2-1", at the left end of the round bar at the top.
//!
//! The bar has two layouts, and the cut is wide enough for the label in both: expanded (a
//! person icon, the label, the round icons, the timer) and collapsed (the label, a progress bar,
//! the timer), where the label sits further left and smaller. Stage 1's expanded bar is shorter,
//! so its label sits further right. The label is found first, by its shape: a digit, a short
//! dash at mid height, a digit, close together ([`find_label`]). Only that part is read, so the
//! person icon and the round icons beside it can't be read into it, and a cut with no label in
//! it costs no read.
//!
//! The OS engine often returns nothing for these three short glyphs as they come: their soft
//! glow and the bar's texture behind them put it off, and the collapsed bar is see-through, so
//! the scene shows behind it. So the label is first read as the ink the finder saw, white on
//! black and a pixel bolder: the collapsed bar's strokes are a pixel or two thin, and read thin
//! they come back as other digits ("4-7" as "44"). Then as the ink as it is; then as its bright
//! cores, measured against its own brightness range so a dimmed bar (between rounds) reads like
//! a lit one; then as it comes, at a few sizes, until one gives a stage. Some labels ("5-5") come
//! back as nothing every way, and then each digit is read on its own, as a row of itself.

use std::sync::Arc;

use buddy_vision::ocr::TextReader;
use image::RgbaImage;

use super::glyph::{self, Glyph, Whiteness};

use crate::cut::{Cut, Region};
use crate::layout::Px;
use crate::pipeline::Pipeline;
use crate::state::{Reading, Stage};
use crate::text;

/// The scales the label's ink is read at, first.
const INK_SCALES: [f32; 2] = [2.0, 3.0];

/// The black margin set around the label's ink, reference units.
const INK_PAD: f32 = 4.0;

/// The scales the cores are read at, in order, until one gives a stage.
const CORE_SCALES: [f32; 2] = [2.0, 3.0];

/// The scale the label is read at as it comes, the last try.
const PLAIN_SCALE: f32 = 3.0;

/// How many copies of a digit make the row it's read as on its own.
const DIGIT_COPIES: u32 = 3;

/// How far up the label's brightness range a pixel must sit to count as a glyph's core, out of
/// 255. The glyphs are the brightest thing in the label; their glow and the bar sit below this.
const CORE: u8 = 192;

/// How far up the cut's range of whiteness a pixel must sit to be ink while the label is looked
/// for, tried in turn until one shows it. Background art beside the bar can be whiter than the
/// label, which then sits lower in the range.
const INK: [f32; 5] = [0.8, 0.7, 0.6, 0.45, 0.3];

/// The least spread of whiteness in a cut for it to hold a label at all.
const MIN_CONTRAST: u8 = 40;

// The label's shape, in reference units. The expanded bar's digits are about 19 tall and its
// dash 3; the collapsed bar's 16 and 2.
/// A digit's height.
const DIGIT_H: (f32, f32) = (10.0, 26.0);
/// A digit's width: a "1" is about 7 wide.
const DIGIT_W: (f32, f32) = (4.0, 18.0);
/// A dash's height at most, and its width.
const DASH_H: f32 = 5.0;
const DASH_W: (f32, f32) = (3.0, 11.0);
/// The widest gap between the dash and a digit.
const GAP: f32 = 8.0;
/// The margin kept either side of the label when it's cut out to be read. The engine reads a
/// "2-4" cut this close and misses it with more room.
const PAD: f32 = 3.0;

pub struct StagePipeline {
    pub ocr: Arc<dyn TextReader>,
}

impl Pipeline for StagePipeline {
    fn region(&self) -> Region {
        Region::Stage
    }

    fn read(&mut self, cut: &Cut) -> Reading {
        let Some(label) = find_label(&cut.image, cut.screen().scale) else {
            return Reading::Stage { stage: None };
        };
        let photo = cut.crop(label.at);
        let cores = cores(&photo);
        let bold = glyph::bold(&label.ink);
        let tries = INK_SCALES
            .iter()
            .map(|&s| (&bold, s))
            .chain(INK_SCALES.iter().map(|&s| (&label.ink, s)))
            .chain(CORE_SCALES.iter().map(|&s| (&cores, s)))
            .chain([(&photo, PLAIN_SCALE)]);
        let reads = tries
            .map(|(image, scale)| text::read_text(self.ocr.as_ref(), image, scale))
            .chain(std::iter::once_with(|| self.by_digit(&label)).flatten())
            .map(|raw| {
                let stage = text::stage(&raw).map(|(stage, round)| Stage { stage, round });
                (raw, stage)
            });
        Reading::Stage {
            stage: text::first_value(reads, text::first_seen),
        }
    }
}

impl StagePipeline {
    /// The label from its digits read one at a time.
    fn by_digit(&self, label: &Label) -> Option<String> {
        let [stage, round] = label.digits.each_ref().map(|d| self.digit(d));
        Some(format!("{}-{}", stage?, round?))
    }

    /// The digit drawn in `ink`, read as a row of copies which must all agree.
    fn digit(&self, ink: &RgbaImage) -> Option<char> {
        let row = text::tile(ink, DIGIT_COPIES, ink.height() / 2);
        INK_SCALES.iter().find_map(|&scale| {
            let raw = text::read_text(self.ocr.as_ref(), &row, scale);
            let mut seen = raw.chars().filter(|c| !c.is_whitespace());
            let first = seen.next().filter(|c| ('1'..='9').contains(c))?;
            let more = seen.clone().count() as u32 + 1;
            (more == DIGIT_COPIES && seen.all(|c| c == first)).then_some(first)
        })
    }
}

/// The label found in a cut.
#[derive(Debug, Clone, PartialEq)]
struct Label {
    /// Where it is in the cut: its columns with a margin, and the cut's full height.
    at: Px,
    /// Its glyphs as white ink on black, with a margin: the label without the bar or the scene
    /// showing through it.
    ink: RgbaImage,
    /// Its two digits, each the same way.
    digits: [RgbaImage; 2],
}

/// The "N-M" label in a cut, or `None` when no digit-dash-digit group shows at any [`INK`]
/// level. `scale` is the frame's pixels per reference unit.
fn find_label(image: &RgbaImage, scale: f32) -> Option<Label> {
    // Whiteness: the label is cream, the round icons and the progress bar are coloured.
    let white = Whiteness::of(image);
    if white.hi.saturating_sub(white.lo) < MIN_CONTRAST {
        return None;
    }
    let px = |u: f32| (u * scale).round() as u32;
    INK.iter().find_map(|&ink| {
        let cut = white.level(ink);
        let blobs = white.blobs(cut);
        let glyphs = glyph::merge(&blobs, px(DIGIT_H.1));
        // Merged, a digit broken by its glow is whole again; unmerged, a dash with scene art
        // just below it in the same columns stays a dash.
        let (l, r) =
            digit_dash_digit(&glyphs, scale).or_else(|| digit_dash_digit(&blobs, scale))?;
        let b = l.union(&r);
        let pad = px(PAD);
        let (x0, x1) = (b.x0.saturating_sub(pad), (b.x1 + pad).min(white.w));
        Some(Label {
            at: Px {
                x: x0,
                y: 0,
                w: x1 - x0,
                h: white.h,
            },
            ink: white.ink(b, cut, px(INK_PAD)),
            digits: [l, r].map(|d| white.ink(d, cut, px(INK_PAD))),
        })
    })
}

/// The two digits of the first digit-dash-digit group among `glyphs` (left to right): a short
/// dash at mid height with a digit of about the same size close on each side. Whatever else shows
/// in their columns, above or below the label, is the scene behind a see-through bar.
fn digit_dash_digit(glyphs: &[Glyph], scale: f32) -> Option<(Glyph, Glyph)> {
    let px = |u: f32| u * scale;
    let digit = |g: &Glyph| {
        let h = g.h() as f32;
        let w = g.w() as f32;
        h >= px(DIGIT_H.0) && h <= px(DIGIT_H.1) && w >= px(DIGIT_W.0) && w <= px(DIGIT_W.1)
    };
    let dash = |g: &Glyph| {
        let w = g.w() as f32;
        g.h() as f32 <= px(DASH_H) && w >= px(DASH_W.0) && w <= px(DASH_W.1)
    };
    glyphs.iter().filter(|d| dash(d)).find_map(|d| {
        // The dash sits between a third and four fifths of the way down the digits.
        let mid = (d.y0 + d.y1) as f32 / 2.0;
        let beside = |g: &&Glyph| {
            let (top, h) = (g.y0 as f32, g.h() as f32);
            digit(g) && mid >= top + h / 3.0 && mid <= top + h * 0.8
        };
        let near = |gap: u32| gap as f32 <= px(GAP);
        let l = glyphs
            .iter()
            .filter(|g| g.x1 <= d.x0 && near(d.x0 - g.x1))
            .filter(beside)
            .max_by_key(|g| g.x1)?;
        let r = glyphs
            .iter()
            .filter(|g| g.x0 >= d.x1 && near(g.x0 - d.x1))
            .filter(beside)
            .min_by_key(|g| g.x0)?;
        let alike = l.h().abs_diff(r.h()) as f32 <= 0.25 * l.h().max(r.h()) as f32
            && l.y0.abs_diff(r.y0) as f32 <= px(3.0);
        alike.then_some((*l, *r))
    })
}

/// The label as white glyph cores on black: each pixel's brightness stretched over the label's
/// own range, then cut at `CORE`.
fn cores(image: &RgbaImage) -> RgbaImage {
    let gray = image::imageops::grayscale(image);
    let (lo, hi) = gray.pixels().fold((u8::MAX, u8::MIN), |(lo, hi), p| {
        (lo.min(p[0]), hi.max(p[0]))
    });
    let span = u32::from(hi.saturating_sub(lo)).max(1);
    text::draw_ink(gray.width(), gray.height(), |x, y| {
        u32::from(gray.get_pixel(x, y)[0] - lo) * 255 / span > u32::from(CORE)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;

    #[test]
    fn cores_keep_only_the_brightest_pixels_of_the_cut() {
        // A dim cut: background 20, glow 60, glyph 80. Only the glyph is a core.
        let mut img = RgbaImage::from_pixel(3, 1, Rgba([20, 20, 20, 255]));
        img.put_pixel(1, 0, Rgba([60, 60, 60, 255]));
        img.put_pixel(2, 0, Rgba([80, 80, 80, 255]));
        let c = cores(&img);
        assert_eq!(c.get_pixel(0, 0)[0], 0);
        assert_eq!(c.get_pixel(1, 0)[0], 0);
        assert_eq!(c.get_pixel(2, 0)[0], 255);
    }

    #[test]
    fn a_flat_cut_has_no_cores() {
        let c = cores(&RgbaImage::from_pixel(4, 2, Rgba([90, 90, 90, 255])));
        assert!(c.pixels().all(|p| p[0] == 0));
    }

    /// Fills a box of a cut with cream.
    fn fill(img: &mut RgbaImage, x: u32, y: u32, w: u32, h: u32) {
        for yy in y..y + h {
            for xx in x..x + w {
                img.put_pixel(xx, yy, Rgba([230, 220, 200, 255]));
            }
        }
    }

    #[test]
    fn the_label_is_found_by_its_dash_and_not_by_an_icon_beside_it() {
        let mut img = RgbaImage::from_pixel(180, 42, Rgba([25, 35, 35, 255]));
        // An icon as tall as a digit, then "2-5" past a gap.
        fill(&mut img, 20, 3, 23, 30);
        fill(&mut img, 56, 10, 13, 19);
        fill(&mut img, 73, 21, 6, 3);
        fill(&mut img, 83, 10, 13, 19);
        let label = find_label(&img, 1.0).expect("a label");
        assert_eq!((label.at.x, label.at.w), (53, 46));
        // The ink is the three glyphs alone, in a black margin.
        assert_eq!(label.ink.dimensions(), (40 + 8, 19 + 8));
        assert_eq!(label.ink.get_pixel(4, 4)[0], 255);
        assert_eq!(label.ink.get_pixel(4 + 13, 4)[0], 0);
    }

    #[test]
    fn scenery_below_a_see_through_bar_does_not_hide_the_label() {
        let mut img = RgbaImage::from_pixel(180, 42, Rgba([25, 35, 35, 255]));
        fill(&mut img, 14, 7, 11, 17);
        fill(&mut img, 28, 17, 7, 2);
        fill(&mut img, 37, 7, 12, 17);
        // Bright ground under the dash, between the digits left to right.
        fill(&mut img, 30, 33, 7, 5);
        let label = find_label(&img, 1.0).expect("a label");
        assert_eq!((label.at.x, label.at.w), (11, 41));
        assert_eq!(label.digits[0].dimensions(), (11 + 8, 17 + 8));
        assert_eq!(label.digits[1].dimensions(), (12 + 8, 17 + 8));
    }

    #[test]
    fn a_cut_with_no_dash_has_no_label() {
        let mut img = RgbaImage::from_pixel(180, 42, Rgba([25, 35, 35, 255]));
        fill(&mut img, 56, 10, 13, 19);
        fill(&mut img, 83, 10, 13, 19);
        assert_eq!(find_label(&img, 1.0), None);
        // A dash too high up the digits is a hyphen of something else.
        fill(&mut img, 73, 11, 6, 3);
        assert_eq!(find_label(&img, 1.0), None);
    }
}
