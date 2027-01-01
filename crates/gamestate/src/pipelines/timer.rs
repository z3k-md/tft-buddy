//! The phase timer's seconds, at the right end of the round bar at the top.
//!
//! The number sits in a different place in each of the bar's layouts, and the cut is wide
//! enough for all three: expanded (a clock or combat icon, the number, a chevron), collapsed
//! (the progress bar's end, the number, a chevron), and stage 1's shorter expanded bar, where it
//! sits well left of the others. The number is cream while a phase counts down, white in its
//! last seconds and gray in others; on the collapsed bar the scene shows through behind it,
//! names and all.
//!
//! So the number is found first, by its shape ([`find_number`]): one to three digits side by
//! side with the chevron close on their right. The icons left of it aren't digit-shaped, and
//! scene art or text behind the bar has no chevron after it. Only the digits are read, as white
//! ink on black. The engine often reads a lone digit as nothing, so when that read isn't a clean
//! number the digits are read again set twice, then three times, side by side ("5" as "55",
//! "555"), which the engine reads; such a read counts only if its copies agree. Neither counts when
//! it isn't as many digits long as were found.

use std::sync::Arc;

use buddy_vision::ocr::TextReader;
use image::RgbaImage;

use super::glyph::{self, Shades, Size};
use crate::cut::{Cut, Region};
use crate::layout::Px;
use crate::pipeline::Pipeline;
use crate::pixel::{darkest, luma, luma_fast};
use crate::state::Reading;
use crate::text;

/// How much the number is scaled up before it's read.
const SCALE: f32 = 3.0;

/// How many times the digits are set side by side for the reads after the first, in turn.
/// Each read checks itself, so a wrong one passes on to the next.
const COPIES: [usize; 2] = [2, 3];

/// The longest a phase runs, in seconds.
const MAX_SECONDS: u32 = 120;

/// How far up the cut's range of shades a pixel must sit to be ink while the number is looked
/// for, tried in turn until one shows it. Scene art behind the collapsed bar can be lighter than
/// the number, which then sits lower in the range.
const INK: [f32; 5] = [0.7, 0.6, 0.5, 0.4, 0.3];

// The number's shape, in reference units.
/// About 20 tall in every layout; a "1" is about 6 wide.
const DIGIT: Size = Size {
    w: (3.0, 18.0),
    h: (13.0, 27.0),
};
/// About 14 wide and 8 tall.
const CHEVRON: Size = Size {
    w: (8.0, 22.0),
    h: (3.0, 13.0),
};
/// A digit is taller than it's wide by at least this much; the clock icon is as wide as it's
/// tall.
const DIGIT_ASPECT: f32 = 1.15;
/// The widest gap between two digits of the number.
const DIGIT_GAP: f32 = 10.0;
/// The widest gap between a run of digits and a chevron for the chevron to end the run.
const CHEVRON_GAP: f32 = 30.0;
/// How far right of the number's middle the chevron starts. Every layout centres the number in
/// its room, so this holds for one digit or three: 21 to 26 over every cut read. A number
/// missing a digit (joined to scenery running off the cut, and dropped with it) is off centre:
/// the "2" of a "23" sits about 7 too far left, the "3" about 7 too far right.
const CHEVRON_FROM_MIDDLE: (f32, f32) = (19.5, 27.5);

pub struct TimerPipeline {
    pub ocr: Arc<dyn TextReader>,
}

impl Pipeline for TimerPipeline {
    fn region(&self) -> Region {
        Region::Timer
    }

    fn read(&mut self, cut: &Cut) -> Reading {
        let Some(number) = find_number(&cut.image, cut.screen().scale) else {
            return Reading::Timer { timer: None };
        };
        // The digits split from what's behind them within their own box first, which keeps
        // their strokes full; then the ink the finder saw.
        let looks = [split(&cut.image, number.at), number.ink];
        let ocr = self.ocr.as_ref();
        let plain = looks.iter().map(|digits| {
            let raw = text::read_text(ocr, digits, SCALE);
            let n = whole(&raw, number.digits);
            (raw, n)
        });
        let repeated = looks.iter().flat_map(|digits| {
            COPIES.iter().map(move |&n| {
                // About a digit's gap apart.
                let row = text::tile(digits, n as u32, 0.25);
                let raw = text::read_text(ocr, &row, SCALE);
                let v = text::agreed(&raw, n, number.digits).filter(|s| *s <= MAX_SECONDS);
                (raw, v)
            })
        });
        Reading::Timer {
            timer: text::first_value(plain.chain(repeated), text::first),
        }
    }
}

/// A read that is one number so many digits long and nothing else, in range.
fn whole(raw: &str, digits: usize) -> Option<u32> {
    let read: String = raw.split_whitespace().collect();
    let clean = read.len() == digits && read.bytes().all(|b| b.is_ascii_digit());
    let seconds = read.parse().ok().filter(|_| clean);
    seconds.filter(|n| *n <= MAX_SECONDS)
}

/// The number found in a cut.
struct Number {
    /// How many digits it has, and their box in the cut.
    digits: usize,
    at: Px,
    /// The digits as white ink on black, trimmed to the box.
    ink: RgbaImage,
}

/// The number in a cut, or `None` when no run of digits with a chevron after it shows at any
/// [`INK`] level. `scale` is the frame's pixels per reference unit.
fn find_number(image: &RgbaImage, scale: f32) -> Option<Number> {
    let tallest = (DIGIT.h.1 * scale).round() as u32;
    let find = |shades: Shades| {
        INK.iter().find_map(|&share| {
            let level = shades.level(share);
            let glyphs = glyph::merge(&shades.blobs(level), tallest);
            let (digits, at) = number(&glyphs, scale)?;
            let ink = shades.ink(at, level, 0);
            Some(Number { digits, at, ink })
        })
    };
    // By whiteness, which leaves out coloured art. Then by brightness, which tells the number
    // from a pale scene behind the collapsed bar, as white but duller, and sees a chevron drawn
    // orange.
    Shades::of(image, darkest)
        .and_then(find)
        .or_else(|| Shades::of(image, |p| luma_fast(p) as u8).and_then(find))
}

/// The rightmost run of one to three digits among `glyphs` (left to right) that has the chevron
/// close on its right: how many, and their box.
fn number(glyphs: &[Px], scale: f32) -> Option<(usize, Px)> {
    let (mut best, mut rest) = (None, glyphs);
    while let [_, after @ ..] = rest {
        // A run's own digits don't start runs of their own.
        rest = match run(rest, scale) {
            Some((digits, after_them)) => {
                best = Some(digits);
                after_them
            }
            None => after,
        };
    }
    best
}

/// The digits these glyphs begin with, how many and their box, and the glyphs from the chevron on,
/// when they are a whole number with the chevron after it.
fn run(glyphs: &[Px], scale: f32) -> Option<((usize, Px), &[Px])> {
    let px = |u: f32| u * scale;
    let is_digit = |g: &Px| DIGIT.fits(g, scale) && g.h as f32 >= g.w as f32 * DIGIT_ASPECT;
    let (first, after) = glyphs.split_first().filter(|(g, _)| is_digit(g))?;
    let (mut digits, mut last, mut n) = (*first, first, 1);
    for (i, g) in after.iter().enumerate() {
        let is_chevron = CHEVRON.fits(g, scale) && g.w > g.h;
        if is_chevron && g.x >= digits.right() && (g.x - digits.right()) as f32 <= px(CHEVRON_GAP) {
            // Its middle is among the digits' rows, and it starts where it does after a whole
            // number.
            let mid = (g.y + g.bottom()) / 2;
            let from_middle = g.x as f32 - (digits.x + digits.right()) as f32 / 2.0;
            let (least, most) = CHEVRON_FROM_MIDDLE;
            let ends = mid > digits.y
                && mid < digits.bottom()
                && from_middle >= px(least)
                && from_middle <= px(most);
            return ends.then_some(((n, digits), &after[i..]));
        }
        // Another digit: close after the last and about the same size.
        let goes_on = n < 3
            && is_digit(g)
            && g.x >= last.right()
            && (g.x - last.right()) as f32 <= px(DIGIT_GAP)
            && g.h.abs_diff(last.h) as f32 <= 0.12 * g.h.max(last.h) as f32
            && g.y.abs_diff(digits.y) as f32 <= px(3.0);
        // Specks of glow between the digits, or past the last one, are passed over.
        let speck = (g.w as f32) < px(DIGIT.w.0) && (g.h as f32) < px(CHEVRON.h.0);
        if goes_on {
            (digits, last, n) = (digits.union(*g), g, n + 1);
        } else if !speck {
            return None;
        }
    }
    None
}

/// The pixels of box `b` of `image` split into the brighter and the darker by Otsu's method on
/// their brightness, the brighter white on black.
fn split(image: &RgbaImage, b: Px) -> RgbaImage {
    let bright = |x: u32, y: u32| luma(image.get_pixel(x, y));
    let values: Vec<f32> = (b.y..b.bottom())
        .flat_map(|y| (b.x..b.right()).map(move |x| (x, y)))
        .map(|(x, y)| bright(x, y))
        .collect();
    let cut = otsu(&values).unwrap_or(128.0);
    text::draw_ink(b.w, b.h, |x, y| bright(b.x + x, b.y + y) > cut)
}

/// The brightness that best splits `values` into two groups (Otsu's method): the top of the
/// darker group's last histogram step, so `> cut` is the brighter group. `None` when
/// they're all one brightness.
fn otsu(values: &[f32]) -> Option<f32> {
    let mut hist = [0u32; 256];
    for v in values {
        hist[v.clamp(0.0, 255.0) as usize] += 1;
    }
    let total = values.len() as f64;
    let sum: f64 = hist
        .iter()
        .enumerate()
        .map(|(i, n)| i as f64 * *n as f64)
        .sum();
    let (mut w0, mut sum0, mut best, mut at) = (0.0, 0.0, 0.0, None);
    for (i, n) in hist.iter().enumerate() {
        w0 += *n as f64;
        sum0 += i as f64 * *n as f64;
        let w1 = total - w0;
        if w0 == 0.0 || w1 == 0.0 {
            continue;
        }
        let between = w0 * w1 * (sum0 / w0 - (sum - sum0) / w1).powi(2);
        if between > best {
            best = between;
            at = Some(i as f32 + 1.0);
        }
    }
    at
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{self, SaysEach, cut};
    use image::Rgba;

    #[test]
    fn a_first_read_counts_only_as_a_clean_number() {
        assert_eq!(whole("27", 2), Some(27));
        assert_eq!(whole(" 3 0 ", 2), Some(30));
        assert_eq!(whole("27 •A", 2), None);
        assert_eq!(whole("999", 3), None);
        assert_eq!(whole("", 1), None);
    }

    /// Fills a box of a cut with cream.
    fn fill(img: &mut RgbaImage, x: u32, y: u32, w: u32, h: u32) {
        testing::fill(img, x, y, w, h, [225, 210, 160]);
    }

    /// A cut of the bar's dark art.
    fn bar() -> RgbaImage {
        RgbaImage::from_pixel(185, 42, Rgba([25, 40, 45, 255]))
    }

    /// A clock as wide as it's tall, then two digits and the chevron.
    fn two_digits() -> RgbaImage {
        let mut img = bar();
        fill(&mut img, 98, 14, 14, 14);
        fill(&mut img, 118, 11, 13, 20);
        fill(&mut img, 133, 11, 13, 20);
        fill(&mut img, 152, 16, 14, 8);
        img
    }

    #[test]
    fn a_read_of_fewer_digits_than_there_are_is_no_number() {
        let read = |reads: &[&'static str]| {
            let ocr = Arc::new(SaysEach::of(reads));
            match (TimerPipeline { ocr }).read(&cut(Region::Timer, two_digits())) {
                Reading::Timer { timer } => timer.and_then(|t| t.value),
                r => panic!("{r:?}"),
            }
        };
        assert_eq!(read(&["11"]), Some(11));
        assert_eq!(read(&["1", "1"]), None, "read plainly");
        // The third read is the first of copies, two of them.
        assert_eq!(read(&["", "", "11"]), None);
        assert_eq!(read(&["", "", "11", "111111"]), Some(11));
    }

    #[test]
    fn the_number_is_the_digits_before_the_chevron() {
        let img = two_digits();
        let number = find_number(&img, 1.0).expect("a number");
        // The two digits alone.
        assert_eq!(
            (number.digits, number.at.x, number.at.right()),
            (2, 118, 146)
        );
        assert_eq!(number.ink.dimensions(), (28, 20));
        assert_eq!(number.ink.get_pixel(0, 0)[0], 255);
        assert_eq!(number.ink.get_pixel(13, 0)[0], 0);
    }

    #[test]
    fn a_lone_digit_is_found_well_short_of_the_chevron() {
        let mut img = bar();
        fill(&mut img, 50, 11, 12, 20);
        fill(&mut img, 77, 16, 14, 8);
        let number = find_number(&img, 1.0).expect("a number");
        assert_eq!((number.at.x, number.at.right()), (50, 62));
    }

    #[test]
    fn digit_shapes_without_a_chevron_are_no_number() {
        // Scene text behind the collapsed bar, with nothing after it.
        let mut img = bar();
        fill(&mut img, 50, 11, 12, 20);
        fill(&mut img, 64, 11, 12, 20);
        assert!(find_number(&img, 1.0).is_none());
        // A clock alone before the chevron.
        let mut img = bar();
        fill(&mut img, 98, 14, 14, 14);
        fill(&mut img, 120, 16, 14, 8);
        assert!(find_number(&img, 1.0).is_none());
    }

    #[test]
    fn a_number_missing_a_digit_is_no_number() {
        // "23" with its chevron 23 right of its middle reads; with the "3" gone (dropped with
        // scenery it touched) the "2" sits off centre and doesn't.
        let mut img = bar();
        fill(&mut img, 118, 11, 13, 20);
        fill(&mut img, 133, 11, 13, 20);
        fill(&mut img, 155, 16, 14, 8);
        assert!(find_number(&img, 1.0).is_some());
        let mut img = bar();
        fill(&mut img, 118, 11, 13, 20);
        fill(&mut img, 155, 16, 14, 8);
        assert!(find_number(&img, 1.0).is_none());
    }
}
