//! The player's gold, right of the coin over the shop.
//!
//! The digits are picked out of the cut by colour (pale, unsaturated) and shape (glyph-sized
//! blobs on one line, just right of the gold coin), drawn clean on black, and read as a row of
//! copies, which must agree. A digit a tooltip clips is no longer glyph-sized: a number with such
//! a stump beside it is taken for covered, not read as the digits left whole ("45" as 5), and so is
//! one that ends too soon for where the coin and number are centred ("45" as 4).

use std::sync::Arc;

use buddy_vision::ocr::TextReader;
use image::{Rgba, RgbaImage};

use crate::cut::{Cut, Region};
use crate::layout::Px;
use crate::mask::{Component, Connect, bounds, components};
use crate::pipeline::Pipeline;
use crate::pixel::{brightest, chroma};
use crate::state::Reading;
use crate::text;

/// How much the clean digits are scaled up before they're read.
const SCALE: f32 = 3.0;
/// Copies of the number drawn side by side: the OS engine reads a lone glyph as nothing.
const COPIES: usize = 3;
/// The gap between copies, in glyph heights: tried in turn until the copies agree, since the
/// engine splits or drops runs of narrow digits ("11 11 11") at some spacings and not others.
const GAPS: [f32; 3] = [1.0, 0.6, 1.5];

/// How far apart the digits stand, in their heights: 17 pixels where they're 21 tall and up to 16
/// wide. In a small window they may touch.
const PITCH: f32 = 0.8;

/// The least that the number's middle is from the cut's left, reference units. The coin and the number
/// are centred together ([`crate::layout::GOLD`]), so it hardly moves: it was 50 or more in 1,547
/// recorded cuts, and under 48.5 in all of them with the last digit covered.
const MIDDLE: f32 = 49.25;

/// The digits are at least this bright, however dimmed the screen.
const MIN_PEAK: u8 = 80;

pub struct GoldPipeline {
    pub ocr: Arc<dyn TextReader>,
}

impl Pipeline for GoldPipeline {
    fn region(&self) -> Region {
        Region::Gold
    }

    fn read(&mut self, cut: &Cut) -> Reading {
        let Some(digits) = digits(&cut.image, cut.screen().scale) else {
            return Reading::Gold { gold: None };
        };
        let reads = GAPS.iter().map(|&gap| {
            let row = text::tile(&digits.ink, COPIES as u32, gap);
            let raw = text::read_text(self.ocr.as_ref(), &row, SCALE);
            let value = text::agreed(&raw, COPIES, digits.count).filter(|n| *n < 1000);
            (raw, value)
        });
        // Unread: what every read saw, for the debug panel.
        let gold = text::first_value(reads, |raws| {
            let seen: Vec<String> = raws.into_iter().filter(|r| !r.is_empty()).collect();
            (!seen.is_empty()).then(|| seen.join(" | "))
        });
        Reading::Gold { gold }
    }
}

/// How far from grey a pixel is, as a share of its brightest channel, so a dimmed HUD keeps its
/// colours apart.
fn saturation(p: &Rgba<u8>) -> f32 {
    chroma(p) as f32 / brightest(p).max(1) as f32
}

/// Pale enough for the digits' cream.
fn is_pale(p: &Rgba<u8>) -> bool {
    saturation(p) < 0.3
}

/// The coin's gold: warm, saturated, red over green over blue.
fn is_coin(p: &Rgba<u8>, peak: u8) -> bool {
    let [r, g, b, _] = p.0;
    !is_pale(p) && r >= g && g >= b && r as f32 >= 0.35 * peak as f32
}

struct Digits {
    /// White on black, and cropped close.
    ink: RgbaImage,
    count: usize,
}

/// The gold's digits, or `None` when the cut, `scale` pixels to the reference unit, holds no whole
/// number beside a coin.
fn digits(image: &RgbaImage, scale: f32) -> Option<Digits> {
    let (w, h) = image.dimensions();
    // Lit or dimmed, the digits are the brightest pale thing in the cut.
    let pale = image.pixels().filter(|p| is_pale(p));
    let peak = pale.map(brightest).max().filter(|p| *p >= MIN_PEAK)?;
    // Down to the digits' faint edges.
    let is_ink = |p: &Rgba<u8>| is_pale(p) && brightest(p) as f32 >= 0.55 * peak as f32;
    let inked: Vec<bool> = image.pixels().map(is_ink).collect();

    // Glyph-sized blobs: the digits stand about half the cut's height.
    let (mut glyphs, rest): (Vec<Component>, Vec<Component>) =
        components(w, h, Connect::Eight, |i| inked[i])
            .into_iter()
            .partition(|b| {
                let share = b.at.h as f32 / h as f32;
                (0.3..=0.75).contains(&share) && b.at.w <= 3 * b.at.h
            });
    glyphs.sort_by_key(|b| b.at.x);

    let number = number(image, &glyphs, peak)?;
    let at = bounds(number.iter().copied())?;
    let ends_early = at.x as f32 + at.w as f32 / 2.0 < MIDDLE * scale;
    if ends_early || rest.iter().any(|b| is_stump(b, at, number[0])) {
        return None;
    }
    let mut ink = RgbaImage::from_pixel(at.w, at.h, Rgba([0, 0, 0, 255]));
    for &i in number.iter().flat_map(|b| &b.pixels) {
        let (x, y) = (i as u32 % w, i as u32 / w);
        ink.put_pixel(x - at.x, y - at.y, Rgba([255; 4]));
    }
    let digits = |b: &&Component| (b.at.w as f32 / (PITCH * b.at.h as f32)).round().max(1.0);
    let count = number.iter().map(digits).sum::<f32>() as usize;
    Some(Digits { ink, count })
}

/// The number among `glyphs` (left to right): it starts just right of the coin, and its digits
/// follow close by on one line.
fn number<'a>(image: &RgbaImage, glyphs: &'a [Component], peak: u8) -> Option<Vec<&'a Component>> {
    let mut glyphs = glyphs
        .iter()
        .skip_while(|b| !coin_left_of(image, b.at.x, b.at.h, peak));
    let lead = glyphs.next()?;
    let mut number = vec![lead];
    for b in glyphs {
        let near = b.at.x < number[number.len() - 1].at.right() + lead.at.h;
        let shared =
            b.at.bottom()
                .min(lead.at.bottom())
                .saturating_sub(b.at.y.max(lead.at.y));
        if !near || (shared as f32) < 0.6 * b.at.h.max(lead.at.h) as f32 {
            break;
        }
        number.push(b);
    }
    Some(number)
}

/// What's left of a digit clipped from above: a blob standing on the number's line, right beside
/// it. `number` is where the digits read are, and `lead` one of them.
fn is_stump(b: &Component, number: Px, lead: &Component) -> bool {
    let (b, lead) = (b.at, lead.at);
    let near = lead.h / 3;
    let beside = (b.right() <= number.x && number.x - b.right() < near)
        || (b.x >= number.right() && b.x - number.right() < near);
    beside && b.h * 4 >= lead.h && b.bottom().abs_diff(lead.bottom()) <= lead.h / 6
}

/// The coin fills a good part of the stretch, about a glyph and a half wide, left of `x`.
fn coin_left_of(image: &RgbaImage, x: u32, glyph_h: u32, peak: u8) -> bool {
    let columns = x.saturating_sub(glyph_h * 3 / 2)..x;
    let coin = (0..image.height())
        .flat_map(|y| columns.clone().map(move |x| (x, y)))
        .filter(|&(x, y)| is_coin(image.get_pixel(x, y), peak))
        .count();
    coin as u32 * 5 >= glyph_h * glyph_h
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{SaysEach, cut, fill};

    /// The coin, then two digits on one line, the top of the first at `first_top`.
    fn two_digits(first_top: u32) -> RgbaImage {
        let mut img = RgbaImage::from_pixel(135, 48, Rgba([10, 25, 30, 255]));
        let pale = [240, 235, 225];
        fill(&mut img, 6, 18, 22, 18, [200, 150, 60]);
        fill(&mut img, 38, first_top, 14, 36 - first_top, pale);
        fill(&mut img, 56, 17, 12, 19, pale);
        img
    }

    fn read(image: RgbaImage, reads: &[&'static str]) -> Option<u32> {
        let ocr = Arc::new(SaysEach::of(reads));
        match (GoldPipeline { ocr }).read(&cut(Region::Gold, image)) {
            Reading::Gold { gold } => gold.and_then(|g| g.value),
            r => panic!("{r:?}"),
        }
    }

    #[test]
    fn a_read_of_fewer_digits_than_there_are_is_no_number() {
        assert_eq!(read(two_digits(17), &["1 1 1"]), None);
        assert_eq!(read(two_digits(17), &["1 1 1", "11 11 11"]), Some(11));
    }

    #[test]
    fn digits_that_touch_are_counted_apart() {
        let mut touching = two_digits(17);
        fill(&mut touching, 52, 20, 4, 3, [240, 235, 225]);
        assert_eq!(read(touching.clone(), &["4 4 4"]), None);
        assert_eq!(read(touching, &["40 40 40"]), Some(40));
    }

    #[test]
    fn a_number_with_a_clipped_digit_is_no_number() {
        let cut = |first_top: u32| digits(&two_digits(first_top), 1.0).map(|d| d.ink.dimensions());
        assert_eq!(cut(17), Some((30, 19)));
        // A tooltip over the top of the first: not the second alone.
        assert_eq!(cut(28), None);
    }

    #[test]
    fn a_number_with_its_last_digit_covered_is_no_number() {
        let mut covered = two_digits(17);
        fill(&mut covered, 54, 0, 81, 48, [10, 25, 30]);
        assert_eq!(read(covered, &["1 1 1"]), None);
    }
}
