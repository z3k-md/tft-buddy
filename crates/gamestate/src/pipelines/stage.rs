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
//! the scene shows behind it. So they're drawn clean in one way after another until one gives a
//! stage. Some labels ("5-5") come back as nothing every way, and then each digit is read alone.

use std::sync::Arc;

use buddy_vision::ocr::TextReader;
use image::RgbaImage;

use super::glyph::{self, Shades, Size};
use crate::cut::{Cut, Region};
use crate::layout::Px;
use crate::numbers;
use crate::pipeline::Pipeline;
use crate::pixel::{Stretch, darkest};
use crate::state::{Reading, Stage};
use crate::text;

/// The scales the label's ink is read at.
const INK_SCALES: [f32; 2] = [2.0, 3.0];

/// The black margin set around the label's ink, reference units.
const INK_PAD: f32 = 4.0;

/// How many copies of a digit make the row it's read as on its own.
const DIGIT_COPIES: usize = 3;

/// How far up the label's brightness range a pixel must sit to count as a glyph's core, out of
/// 255. The glyphs are the brightest thing in the label; their glow and the bar sit below this.
const CORE: u8 = 192;

/// How far up the cut's range of whiteness a pixel must sit to be ink while the label is looked
/// for, tried in turn until one shows it. Background art beside the bar can be whiter than the
/// label, which then sits lower in the range.
const INK: [f32; 5] = [0.8, 0.7, 0.6, 0.45, 0.3];

// The label's shape, in reference units.
/// The expanded bar's digits are about 19 tall and the collapsed bar's 16; a "1" is about 7 wide.
const DIGIT: Size = Size {
    w: (4.0, 18.0),
    h: (10.0, 26.0),
};
/// 3 tall on the expanded bar, 2 on the collapsed.
const DASH: Size = Size {
    w: (3.0, 11.0),
    h: (0.0, 5.0),
};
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
        let [small, large] = INK_SCALES;
        let tries = [
            // First, as thin strokes come back as other digits.
            (&bold, small),
            (&bold, large),
            (&label.ink, small),
            (&label.ink, large),
            (&cores, small),
            (&cores, large),
            (&photo, large),
        ];
        let reads = tries
            .into_iter()
            .map(|(image, scale)| text::read_text(self.ocr.as_ref(), image, scale))
            .chain(std::iter::once_with(|| self.by_digit(&label)).flatten())
            .map(|raw| {
                let stage = numbers::stage(&raw).map(|(stage, round)| Stage { stage, round });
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
    fn digit(&self, ink: &RgbaImage) -> Option<u32> {
        let row = text::tile(ink, DIGIT_COPIES as u32, 0.5);
        INK_SCALES.iter().find_map(|&scale| {
            let raw = text::read_text(self.ocr.as_ref(), &row, scale);
            text::agreed(&raw, DIGIT_COPIES, 1).filter(|digit| (1..=9).contains(digit))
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
    // By whiteness: the label is cream, the round icons and the progress bar are coloured.
    let white = Shades::of(image, darkest)?;
    let px = |u: f32| (u * scale).round() as u32;
    INK.iter().find_map(|&share| {
        let level = white.level(share);
        let blobs = white.blobs(level);
        let glyphs = glyph::merge(&blobs, px(DIGIT.h.1));
        // Merged, a digit broken by its glow is whole again; unmerged, a dash with scene art
        // just below it in the same columns stays a dash.
        let (l, r) =
            digit_dash_digit(&glyphs, scale).or_else(|| digit_dash_digit(&blobs, scale))?;
        let (label, pad) = (l.union(r), px(PAD));
        Some(Label {
            at: Px::span(
                label.x.saturating_sub(pad),
                0,
                (label.right() + pad).min(image.width()),
                image.height(),
            ),
            ink: white.ink(label, level, px(INK_PAD)),
            digits: [l, r].map(|d| white.ink(d, level, px(INK_PAD))),
        })
    })
}

/// The two digits of the first digit-dash-digit group among `glyphs` (left to right): a short
/// dash at mid height with a digit of about the same size close on each side. Whatever else shows
/// in their columns, above or below the label, is the scene behind a see-through bar.
fn digit_dash_digit(glyphs: &[Px], scale: f32) -> Option<(Px, Px)> {
    let px = |u: f32| u * scale;
    let near = |gap: u32| gap as f32 <= px(GAP);
    glyphs.iter().filter(|d| DASH.fits(d, scale)).find_map(|d| {
        // The dash sits between a third and four fifths of the way down the digits.
        let mid = (d.y + d.bottom()) as f32 / 2.0;
        let beside = |g: &&Px| {
            let (top, h) = (g.y as f32, g.h as f32);
            DIGIT.fits(g, scale) && mid >= top + h / 3.0 && mid <= top + h * 0.8
        };
        let l = glyphs
            .iter()
            .filter(|g| g.right() <= d.x && near(d.x - g.right()))
            .filter(beside)
            .max_by_key(|g| g.right())?;
        let r = glyphs
            .iter()
            .filter(|g| g.x >= d.right() && near(g.x - d.right()))
            .filter(beside)
            .min_by_key(|g| g.x)?;
        let alike = l.h.abs_diff(r.h) as f32 <= 0.25 * l.h.max(r.h) as f32
            && l.y.abs_diff(r.y) as f32 <= px(3.0);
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
    let s = Stretch::new(f32::from(lo), f32::from(hi));
    text::draw_ink(gray.width(), gray.height(), |x, y| {
        s.channel(f32::from(gray.get_pixel(x, y)[0])) > CORE
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{self, SaysEach, cut};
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

    #[test]
    fn a_label_is_read_every_way_it_is_drawn_and_then_digit_by_digit() {
        let mut image = RgbaImage::from_pixel(180, 42, Rgba([25, 35, 35, 255]));
        fill(&mut image, 56, 10, 13, 19);
        fill(&mut image, 73, 21, 6, 3);
        fill(&mut image, 83, 10, 13, 19);
        let read = |misses: usize, reads: &[&'static str]| {
            let ocr = Arc::new(SaysEach::of(&[&vec![""; misses], reads].concat()));
            match (StagePipeline { ocr }).read(&cut(Region::Stage, image.clone())) {
                Reading::Stage { stage } => stage.and_then(|s| s.value),
                r => panic!("{r:?}"),
            }
        };
        let stage = Some(Stage { stage: 2, round: 5 });
        for misses in 0..7 {
            assert_eq!(read(misses, &["2-5"]), stage, "after {misses}");
        }
        assert_eq!(read(7, &["2-5"]), None);
        assert_eq!(read(7, &["2 2 2", "5 5 5"]), stage);
        // Copies that differ are read again, larger.
        assert_eq!(read(7, &["2 2 7", "222", "5 5 5"]), stage);
        assert_eq!(read(7, &["2 2 2", "5 5", "5 S"]), None);
    }

    /// Fills a box of a cut with cream.
    fn fill(img: &mut RgbaImage, x: u32, y: u32, w: u32, h: u32) {
        testing::fill(img, x, y, w, h, [230, 220, 200]);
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
