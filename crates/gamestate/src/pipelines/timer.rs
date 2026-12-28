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
//! "555"), which the engine reads; such a read counts only if its parts agree.

use std::sync::Arc;

use buddy_vision::ocr::TextReader;
use image::RgbaImage;

use super::glyph::{self, Glyph, Whiteness};
use crate::cut::{Cut, Region};
use crate::pipeline::Pipeline;
use crate::pixel::luma;
use crate::state::Reading;
use crate::text;

/// How much the number is scaled up before it's read.
const SCALE: f32 = 3.0;

/// How many times the digits are set side by side for the reads after the first, in turn.
/// Each read checks itself, so a wrong one passes on to the next.
const COPIES: [usize; 2] = [2, 3];

/// The longest a phase runs, in seconds.
const MAX_SECONDS: u32 = 120;

/// How far up the cut's range of whiteness a pixel must sit to be ink while the number is looked
/// for, tried in turn until one shows it. Scene art behind the collapsed bar can be whiter than
/// the number, which then sits lower in the range.
const INK: [f32; 5] = [0.7, 0.6, 0.5, 0.4, 0.3];

/// The least spread of whiteness in a cut for it to hold a number at all.
const MIN_CONTRAST: u8 = 40;

// The number's shape, in reference units. Its digits are about 20 tall in every layout; the
// chevron is about 14 wide and 8 tall.
/// A digit's height.
const DIGIT_H: (f32, f32) = (13.0, 27.0);
/// A digit's width: a "1" is about 6 wide.
const DIGIT_W: (f32, f32) = (3.0, 18.0);
/// A digit is taller than it's wide by at least this much; the clock icon is as wide as it's
/// tall.
const DIGIT_ASPECT: f32 = 1.15;
/// The widest gap between two digits of the number.
const DIGIT_GAP: f32 = 10.0;
/// The chevron's width and height.
const CHEVRON_W: (f32, f32) = (8.0, 22.0);
const CHEVRON_H: (f32, f32) = (3.0, 13.0);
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
            let n = whole(&raw);
            (raw, n)
        });
        let repeated = looks.iter().flat_map(|digits| {
            COPIES.iter().map(move |&n| {
                let raw = text::read_text(ocr, &repeat(digits, n), SCALE);
                let v = parts(&raw, n);
                (raw, v)
            })
        });
        Reading::Timer {
            timer: text::first_value(plain.chain(repeated), text::first),
        }
    }
}

/// A read that is one number and nothing else, in range.
fn whole(raw: &str) -> Option<u32> {
    let t: String = raw.chars().filter(|c| !c.is_whitespace()).collect();
    (!t.is_empty() && t.chars().all(|c| c.is_ascii_digit()))
        .then(|| t.parse().ok())
        .flatten()
        .filter(|n| *n <= MAX_SECONDS)
}

/// The number in a read of the digits set `n` times: the read cut in `n` equal parts, all the
/// same number. A part may hold a letter the engine mistakes for a digit ("ooo" is three 0s).
fn parts(raw: &str, n: usize) -> Option<u32> {
    let t: Vec<char> = raw.chars().filter(|c| !c.is_whitespace()).collect();
    if t.is_empty() || !t.len().is_multiple_of(n) {
        return None;
    }
    let mut chunks = t.chunks(t.len() / n);
    let first = chunks.next()?;
    if !chunks.all(|c| c == first) {
        return None;
    }
    text::number(&first.iter().collect::<String>()).filter(|v| *v <= MAX_SECONDS)
}

/// The number found in a cut.
struct Number {
    /// Its digits' box in the cut.
    at: Glyph,
    /// The digits as white ink on black, trimmed to the box.
    ink: RgbaImage,
}

/// The number in a cut, or `None` when no run of digits with a chevron after it shows at any
/// [`INK`] level. It's looked for by whiteness first, then by brightness, which tells the
/// number from a pale scene behind the collapsed bar and sees a chevron drawn orange.
/// `scale` is the frame's pixels per reference unit.
fn find_number(image: &RgbaImage, scale: f32) -> Option<Number> {
    let px = |u: f32| (u * scale).round() as u32;
    [Whiteness::of(image), Whiteness::luma(image)]
        .iter()
        .filter(|m| m.hi.saturating_sub(m.lo) >= MIN_CONTRAST)
        .find_map(|m| {
            INK.iter().find_map(|&ink| {
                let cut = m.level(ink);
                let glyphs = glyph::merge(&m.blobs(cut), px(DIGIT_H.1));
                let at = number(&glyphs, scale)?;
                Some(Number {
                    at,
                    ink: m.ink(at, cut, 0),
                })
            })
        })
}

/// The box of the rightmost run of one to three digits among `glyphs` (left to right) that has
/// the chevron close on its right.
fn number(glyphs: &[Glyph], scale: f32) -> Option<Glyph> {
    let px = |u: f32| u * scale;
    let digit = |g: &Glyph| {
        let (w, h) = (g.w() as f32, g.h() as f32);
        h >= px(DIGIT_H.0)
            && h <= px(DIGIT_H.1)
            && w >= px(DIGIT_W.0)
            && w <= px(DIGIT_W.1)
            && h >= w * DIGIT_ASPECT
    };
    let chevron = |g: &Glyph| {
        let (w, h) = (g.w() as f32, g.h() as f32);
        w >= px(CHEVRON_W.0)
            && w <= px(CHEVRON_W.1)
            && h >= px(CHEVRON_H.0)
            && h <= px(CHEVRON_H.1)
            && w > h
    };
    // A digit that goes on a run: close after its last digit and about the same size.
    let goes_on = |run: &Glyph, last: &Glyph, g: &Glyph| {
        g.x0 >= last.x1
            && (g.x0 - last.x1) as f32 <= px(DIGIT_GAP)
            && g.h().abs_diff(last.h()) as f32 <= 0.12 * g.h().max(last.h()) as f32
            && g.y0.abs_diff(run.y0) as f32 <= px(3.0)
    };
    let (mut best, mut next) = (None, 0);
    for (i, first) in glyphs.iter().enumerate() {
        // A run's own digits don't start runs of their own.
        if i < next || !digit(first) {
            continue;
        }
        let (mut run, mut last, mut n) = (*first, *first, 1);
        for (j, g) in glyphs.iter().enumerate().skip(i + 1) {
            // The chevron ends the run. It's the number when the chevron's middle is among the
            // digits' rows and it starts where it does after a whole number.
            if chevron(g) && g.x0 >= run.x1 && (g.x0 - run.x1) as f32 <= px(CHEVRON_GAP) {
                let mid = (g.y0 + g.y1) / 2;
                let from_middle = g.x0 as f32 - (run.x0 + run.x1) as f32 / 2.0;
                let centred = from_middle >= px(CHEVRON_FROM_MIDDLE.0)
                    && from_middle <= px(CHEVRON_FROM_MIDDLE.1);
                if mid > run.y0 && mid < run.y1 && centred {
                    best = Some(run);
                    next = j;
                }
                break;
            }
            if n < 3 && digit(g) && goes_on(&run, &last, g) {
                run = run.union(g);
                last = *g;
                n += 1;
                continue;
            }
            // Specks of glow between the digits, or past the last one, are passed over.
            let speck = (g.w() as f32) < px(DIGIT_W.0) && (g.h() as f32) < px(CHEVRON_H.0);
            if speck && j + 1 < glyphs.len() {
                continue;
            }
            break;
        }
    }
    best
}

/// The pixels of box `b` of `image` split into the brighter and the darker by Otsu's method on
/// their brightness, the brighter white on black.
fn split(image: &RgbaImage, b: Glyph) -> RgbaImage {
    let bright = |x: u32, y: u32| luma(image.get_pixel(x, y));
    let values: Vec<f32> = (b.y0..b.y1)
        .flat_map(|y| (b.x0..b.x1).map(move |x| (x, y)))
        .map(|(x, y)| bright(x, y))
        .collect();
    let cut = otsu(&values).unwrap_or(128.0);
    text::draw_ink(b.w(), b.h(), |x, y| bright(b.x0 + x, b.y0 + y) > cut)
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

/// The digits set `n` times side by side, about a digit's gap apart.
fn repeat(digits: &RgbaImage, n: usize) -> RgbaImage {
    text::tile(digits, n.max(1) as u32, (digits.height() / 4).max(2))
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;

    #[test]
    fn a_first_read_counts_only_as_a_clean_number() {
        assert_eq!(whole("27"), Some(27));
        assert_eq!(whole(" 3 0 "), Some(30));
        assert_eq!(whole("27 •A"), None);
        assert_eq!(whole("999"), None);
        assert_eq!(whole(""), None);
    }

    #[test]
    fn a_repeated_read_counts_only_when_its_parts_agree() {
        assert_eq!(parts("55", 2), Some(5));
        assert_eq!(parts("111", 3), Some(1));
        assert_eq!(parts("ooo", 3), Some(0));
        assert_eq!(parts("2121", 2), Some(21));
        assert_eq!(parts("1 1 1", 3), Some(1));
        assert_eq!(parts("111", 2), None);
        assert_eq!(parts("2122", 2), None);
        assert_eq!(parts("", 2), None);
    }

    /// Fills a box of a cut with cream.
    fn fill(img: &mut RgbaImage, x: u32, y: u32, w: u32, h: u32) {
        for yy in y..y + h {
            for xx in x..x + w {
                img.put_pixel(xx, yy, Rgba([225, 210, 160, 255]));
            }
        }
    }

    /// A cut of the bar's dark art.
    fn bar() -> RgbaImage {
        RgbaImage::from_pixel(185, 42, Rgba([25, 40, 45, 255]))
    }

    #[test]
    fn the_number_is_the_digits_before_the_chevron() {
        let mut img = bar();
        // A clock as wide as it's tall, then "27" and the chevron.
        fill(&mut img, 98, 14, 14, 14);
        fill(&mut img, 118, 11, 13, 20);
        fill(&mut img, 133, 11, 13, 20);
        fill(&mut img, 152, 16, 14, 8);
        let number = find_number(&img, 1.0).expect("a number");
        // The two digits alone.
        assert_eq!((number.at.x0, number.at.x1), (118, 146));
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
        assert_eq!((number.at.x0, number.at.x1), (50, 62));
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
