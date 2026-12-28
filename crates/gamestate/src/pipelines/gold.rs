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
use crate::mask::{Component, Connect, components};
use crate::pipeline::Pipeline;
use crate::pixel::{brightest, chroma};
use crate::state::Reading;
use crate::text;

/// How much the clean digits are scaled up before they're read.
const SCALE: f32 = 3.0;
/// Copies of the number drawn side by side, so a single digit reads.
const COPIES: u32 = 3;
/// The space between copies, in glyph heights: tried in turn until the copies agree, since the
/// engine splits or drops runs of narrow digits ("11 11 11") at some spacings and not others.
const GAPS: [f32; 3] = [1.0, 0.6, 1.5];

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
            let words = text::read(self.ocr.as_ref(), &repeat(&digits, COPIES, gap), SCALE);
            let raw = words
                .iter()
                .map(|w| w.text.as_str())
                .collect::<Vec<_>>()
                .join(" ");
            (raw, agree(&words))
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
fn agree(words: &[text::Word]) -> Option<u32> {
    if words.len() <= COPIES as usize {
        let reads: Vec<u32> = words.iter().filter_map(|w| text::number(&w.text)).collect();
        if let Some(n) = majority(&reads) {
            return Some(n);
        }
    }
    // Run together: the copies split evenly.
    let chars: Vec<char> = words
        .iter()
        .flat_map(|w| w.text.chars())
        .filter(|c| !c.is_whitespace())
        .collect();
    let n = chars.len();
    if n == 0 || !n.is_multiple_of(COPIES as usize) {
        return None;
    }
    let reads: Vec<u32> = chars
        .chunks(n / COPIES as usize)
        .filter_map(|c| text::number(&c.iter().collect::<String>()))
        .collect();
    majority(&reads)
}

/// The value more than half the copies read as, under 1000.
fn majority(reads: &[u32]) -> Option<u32> {
    reads
        .iter()
        .copied()
        .filter(|n| *n < 1000)
        .find(|r| 2 * reads.iter().filter(|n| *n == r).count() > COPIES as usize)
}

/// Saturation as a share of the brightest channel, so a dimmed HUD keeps its colours apart.
fn value_sat(p: &Rgba<u8>) -> (u8, f32) {
    let mx = brightest(p);
    let sat = if mx == 0 {
        0.0
    } else {
        chroma(p) as f32 / mx as f32
    };
    (mx, sat)
}

/// The digits' pale cream, and their faint edges.
fn is_pale(p: &Rgba<u8>, peak: u8) -> bool {
    let (v, s) = value_sat(p);
    s < 0.3 && v as f32 >= 0.55 * peak as f32
}

/// The coin's gold: warm, saturated, red over green over blue.
fn is_coin(p: &Rgba<u8>, peak: u8) -> bool {
    let [r, g, b, _] = p.0;
    let (v, s) = value_sat(p);
    s >= 0.3 && r >= g && g >= b && v as f32 >= 0.35 * peak as f32
}

/// The gold's digits, white on black and cropped close, or `None` when the cut holds no number
/// beside a coin.
fn digits(image: &RgbaImage) -> Option<RgbaImage> {
    let (w, h) = image.dimensions();
    if w == 0 || h == 0 {
        return None;
    }
    // Lit or dimmed, the digits are the brightest pale thing in the cut.
    let peak = image
        .pixels()
        .filter(|p| value_sat(p).1 < 0.3)
        .map(|p| value_sat(p).0)
        .max()?;
    if peak < 80 {
        return None;
    }
    let mask: Vec<bool> = image.pixels().map(|p| is_pale(p, peak)).collect();

    // Glyph-sized blobs: the digits stand about half the cut's height.
    let (mut glyphs, rest): (Vec<Component>, Vec<Component>) =
        components(w, h, Connect::Eight, |i| mask[i])
            .into_iter()
            .partition(|b| {
                let bh = b.h() as f32 / h as f32;
                (0.3..=0.75).contains(&bh) && b.w() <= 3 * b.h()
            });
    glyphs.sort_by_key(|b| b.x0);

    // The number starts just right of the coin, and its digits follow close by on one line.
    let first = glyphs
        .iter()
        .position(|b| coin_left_of(image, b.x0, b.h(), peak))?;
    let lead = glyphs[first].clone();
    let mut number = vec![lead.clone()];
    for b in &glyphs[first + 1..] {
        let last = number.last().unwrap();
        if b.x0 > last.x1 + lead.h() {
            break;
        }
        let overlap = b.y1.min(lead.y1) as i32 - b.y0.max(lead.y0) as i32 + 1;
        if (overlap as f32) < 0.6 * b.h().max(lead.h()) as f32 {
            break;
        }
        number.push(b.clone());
    }

    let x0 = number.iter().map(|b| b.x0).min()?;
    let x1 = number.iter().map(|b| b.x1).max()?;
    let y0 = number.iter().map(|b| b.y0).min()?;
    let y1 = number.iter().map(|b| b.y1).max()?;
    if rest.iter().any(|b| is_stump(b, (x0, x1), &lead)) {
        return None;
    }
    let mut out = RgbaImage::from_pixel(x1 - x0 + 1, y1 - y0 + 1, Rgba([0, 0, 0, 255]));
    for b in &number {
        for &i in &b.pixels {
            let (x, y) = (i as u32 % w, i as u32 / w);
            out.put_pixel(x - x0, y - y0, Rgba([255, 255, 255, 255]));
        }
    }
    Some(out)
}

/// What's left of a digit clipped from above: a blob standing on the number's line, right beside
/// it. `number` is the columns of the digits read, and `lead` one of them.
fn is_stump(b: &Component, number: (u32, u32), lead: &Component) -> bool {
    let near = lead.h() / 3;
    let beside = (b.x1 < number.0 && number.0 - b.x1 <= near)
        || (b.x0 > number.1 && b.x0 - number.1 <= near);
    beside && b.h() * 4 >= lead.h() && b.y1.abs_diff(lead.y1) <= lead.h() / 6
}

/// The coin fills a good part of the stretch, about a glyph and a half wide, left of `x`.
fn coin_left_of(image: &RgbaImage, x: u32, glyph_h: u32, peak: u8) -> bool {
    let from = x.saturating_sub(glyph_h * 3 / 2);
    let mut n = 0;
    for yy in 0..image.height() {
        for xx in from..x {
            if is_coin(image.get_pixel(xx, yy), peak) {
                n += 1;
            }
        }
    }
    n * 5 >= glyph_h * glyph_h
}

/// `n` copies of `img` side by side, `gap` times its height apart.
fn repeat(img: &RgbaImage, n: u32, gap: f32) -> RgbaImage {
    text::tile(img, n, ((img.height() as f32 * gap) as u32).max(2))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn word(t: &str) -> text::Word {
        text::Word {
            text: t.into(),
            x: 0.0,
            y: 0.0,
            w: 1.0,
            h: 1.0,
        }
    }

    #[test]
    fn a_number_with_a_clipped_digit_is_no_number() {
        // The coin, then two digits on one line.
        let cut = |first_top: u32| {
            let mut img = RgbaImage::from_pixel(135, 48, Rgba([10, 25, 30, 255]));
            let mut fill = |x: u32, y: u32, w: u32, h: u32, c: [u8; 4]| {
                for yy in y..y + h {
                    for xx in x..x + w {
                        img.put_pixel(xx, yy, Rgba(c));
                    }
                }
            };
            fill(6, 18, 22, 18, [200, 150, 60, 255]);
            fill(38, first_top, 14, 36 - first_top, [240, 235, 225, 255]);
            fill(56, 17, 12, 19, [240, 235, 225, 255]);
            digits(&img).map(|d| d.dimensions())
        };
        assert_eq!(cut(17), Some((30, 19)));
        // A tooltip over the top of the first: not the second alone.
        assert_eq!(cut(28), None);
    }

    #[test]
    fn copies_agree_by_majority() {
        assert_eq!(agree(&[word("5"), word("5"), word("5")]), Some(5));
        assert_eq!(agree(&[word("O"), word("o"), word("O")]), Some(0));
        assert_eq!(agree(&[word("50"), word("SO"), word("50")]), Some(50));
        assert_eq!(agree(&[word("555")]), Some(5));
        assert_eq!(agree(&[word("121212")]), Some(12));
        assert_eq!(agree(&[word("16"), word("16")]), Some(16));
        assert_eq!(agree(&[word("17"), word("1717")]), Some(17));
        assert_eq!(agree(&[word("1010"), word("10")]), Some(10));
        assert_eq!(agree(&[word("5"), word("6")]), None);
        assert_eq!(agree(&[word("5")]), None);
    }
}
