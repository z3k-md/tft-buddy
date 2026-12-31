//! The player's gold, right of the coin over the shop.
//!
//! The digits are picked out of the cut by colour (pale, unsaturated) and shape (glyph-sized
//! blobs on one line, just right of the gold coin), drawn clean on black, and read. The OS
//! engine reads a lone glyph as nothing, so the number is drawn three times over and read as
//! three words, most of which must agree; a cut whose copies disagree is read again with the
//! copies spaced differently. A digit a tooltip clips is no longer glyph-sized: a number with such
//! a stump beside it is taken for covered, not read as the digits left whole ("45" as 5).

use std::sync::Arc;

use buddy_vision::ocr::TextReader;
use image::{Rgba, RgbaImage};

use crate::cut::{Cut, Region};
use crate::layout::Px;
use crate::mask::{Component, Connect, bounds, components};
use crate::numbers;
use crate::pipeline::Pipeline;
use crate::pixel::{brightest, chroma};
use crate::state::Reading;
use crate::text;

/// How much the clean digits are scaled up before they're read.
const SCALE: f32 = 3.0;
/// Copies of the number drawn side by side, so a single digit reads.
const COPIES: usize = 3;
/// The gap between copies, in glyph heights: tried in turn until the copies agree, since the
/// engine splits or drops runs of narrow digits ("11 11 11") at some spacings and not others.
const GAPS: [f32; 3] = [1.0, 0.6, 1.5];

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
        let Some(digits) = digits(&cut.image) else {
            return Reading::Gold { gold: None };
        };
        let reads = GAPS.iter().map(|&gap| {
            let row = text::tile(&digits, COPIES as u32, gap);
            let raw = text::read_text(self.ocr.as_ref(), &row, SCALE);
            let value = agreed(&raw);
            (raw, value)
        });
        // Unread: what every read saw, for the stats window.
        let gold = text::first_value(reads, |raws| {
            let seen: Vec<String> = raws.into_iter().filter(|r| !r.is_empty()).collect();
            (!seen.is_empty()).then(|| seen.join(" | "))
        });
        Reading::Gold { gold }
    }
}

/// The number most copies read as, if most of them agree. The copies may come back as one word
/// each ("5 5 5"), with one lost ("16 16"), or partly run together ("17 1717", "111").
fn agreed(raw: &str) -> Option<u32> {
    let words: Vec<&str> = raw.split_whitespace().collect();
    let apart = (words.len() <= COPIES).then(|| majority(&words)).flatten();
    apart.or_else(|| majority(&text::copies(raw, COPIES)?))
}

/// The number more than half the copies read as, under 1000.
fn majority(copies: &[impl AsRef<str>]) -> Option<u32> {
    let reads = copies.iter().filter_map(|c| numbers::number(c.as_ref()));
    let reads: Vec<u32> = reads.filter(|n| *n < 1000).collect();
    let votes = |n: u32| reads.iter().filter(|&&r| r == n).count();
    reads.iter().copied().find(|&n| 2 * votes(n) > COPIES)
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

/// The gold's digits, white on black and cropped close, or `None` when the cut holds no number
/// beside a coin.
fn digits(image: &RgbaImage) -> Option<RgbaImage> {
    let (w, h) = image.dimensions();
    // Lit or dimmed, the digits are the brightest pale thing in the cut.
    let pale = image.pixels().filter(|p| is_pale(p));
    let peak = pale.map(brightest).max().filter(|p| *p >= MIN_PEAK)?;
    // Down to the digits' faint edges.
    let is_ink = |p: &Rgba<u8>| is_pale(p) && brightest(p) as f32 >= 0.55 * peak as f32;
    let ink: Vec<bool> = image.pixels().map(is_ink).collect();

    // Glyph-sized blobs: the digits stand about half the cut's height.
    let (mut glyphs, rest): (Vec<Component>, Vec<Component>) =
        components(w, h, Connect::Eight, |i| ink[i])
            .into_iter()
            .partition(|b| {
                let share = b.h() as f32 / h as f32;
                (0.3..=0.75).contains(&share) && b.w() <= 3 * b.h()
            });
    glyphs.sort_by_key(|b| b.x0);

    let number = number(image, &glyphs, peak)?;
    let at = bounds(number.iter().copied())?;
    if rest.iter().any(|b| is_stump(b, at, number[0])) {
        return None;
    }
    let mut out = RgbaImage::from_pixel(at.w, at.h, Rgba([0, 0, 0, 255]));
    for &i in number.iter().flat_map(|b| &b.pixels) {
        let (x, y) = (i as u32 % w, i as u32 / w);
        out.put_pixel(x - at.x, y - at.y, Rgba([255; 4]));
    }
    Some(out)
}

/// The number among `glyphs` (left to right): it starts just right of the coin, and its digits
/// follow close by on one line.
fn number<'a>(image: &RgbaImage, glyphs: &'a [Component], peak: u8) -> Option<Vec<&'a Component>> {
    let mut glyphs = glyphs
        .iter()
        .skip_while(|b| !coin_left_of(image, b.x0, b.h(), peak));
    let lead = glyphs.next()?;
    let mut number = vec![lead];
    for b in glyphs {
        let near = b.x0 <= number[number.len() - 1].x1 + lead.h();
        let shared = (b.y1.min(lead.y1) + 1).saturating_sub(b.y0.max(lead.y0));
        if !near || (shared as f32) < 0.6 * b.h().max(lead.h()) as f32 {
            break;
        }
        number.push(b);
    }
    Some(number)
}

/// What's left of a digit clipped from above: a blob standing on the number's line, right beside
/// it. `number` is where the digits read are, and `lead` one of them.
fn is_stump(b: &Component, number: Px, lead: &Component) -> bool {
    let near = lead.h() / 3;
    let end = number.x + number.w;
    let beside = (b.x1 < number.x && number.x - b.x1 <= near) || (b.x0 >= end && b.x0 - end < near);
    beside && b.h() * 4 >= lead.h() && b.y1.abs_diff(lead.y1) <= lead.h() / 6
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
    use crate::testing::fill;

    #[test]
    fn a_number_with_a_clipped_digit_is_no_number() {
        // The coin, then two digits on one line.
        let cut = |first_top: u32| {
            let mut img = RgbaImage::from_pixel(135, 48, Rgba([10, 25, 30, 255]));
            let pale = [240, 235, 225];
            fill(&mut img, 6, 18, 22, 18, [200, 150, 60]);
            fill(&mut img, 38, first_top, 14, 36 - first_top, pale);
            fill(&mut img, 56, 17, 12, 19, pale);
            digits(&img).map(|d| d.dimensions())
        };
        assert_eq!(cut(17), Some((30, 19)));
        // A tooltip over the top of the first: not the second alone.
        assert_eq!(cut(28), None);
    }

    #[test]
    fn copies_agree_by_majority() {
        for (raw, gold) in [
            ("5 5 5", Some(5)),
            ("O o O", Some(0)),
            ("50 SO 50", Some(50)),
            ("555", Some(5)),
            ("121212", Some(12)),
            ("16 16", Some(16)),
            ("17 1717", Some(17)),
            ("1010 10", Some(10)),
            ("5 6", None),
            ("5", None),
        ] {
            assert_eq!(agreed(raw), gold, "{raw}");
        }
    }
}
