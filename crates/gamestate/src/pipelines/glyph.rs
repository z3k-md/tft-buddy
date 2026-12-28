//! Finding short runs of bright glyphs on the round bar, for the stage and timer pipelines.
//!
//! Both read cream (or white, or gray) text on the bar's dark art, and on the collapsed bar the
//! scene shows through behind it. So both look at each pixel's whiteness (its lowest channel:
//! the text is near white, the bar's art and most of the scene are coloured), cut it at a level,
//! and take the connected blobs that stand clear of the cut's edges as glyphs. The caller judges
//! the blobs by their shape and renders the ones it wants as white ink on black, the cleanest
//! thing to hand the OCR engine.

use image::RgbaImage;

use crate::mask::{Connect, components};
use crate::pixel::{darkest, luma_fast};
use crate::text;

/// A glyph's box in a cut: its ink's columns `x0..x1` and rows `y0..y1`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Glyph {
    pub x0: u32,
    pub x1: u32,
    pub y0: u32,
    pub y1: u32,
}

impl Glyph {
    pub fn w(&self) -> u32 {
        self.x1 - self.x0
    }

    pub fn h(&self) -> u32 {
        self.y1 - self.y0
    }

    /// The box holding both.
    pub fn union(&self, o: &Glyph) -> Glyph {
        Glyph {
            x0: self.x0.min(o.x0),
            x1: self.x1.max(o.x1),
            y0: self.y0.min(o.y0),
            y1: self.y1.max(o.y1),
        }
    }
}

/// Each pixel's whiteness, row by row, with the cut's lowest and highest.
pub struct Whiteness {
    pub w: u32,
    pub h: u32,
    pub v: Vec<u8>,
    pub lo: u8,
    pub hi: u8,
}

impl Whiteness {
    pub fn of(image: &RgbaImage) -> Self {
        Self::by(image, darkest)
    }

    /// Each pixel's brightness (luma) in place of its whiteness: what tells cream text from a
    /// pale scene behind the collapsed bar, which is as white as the text but duller, and what
    /// sees an orange chevron.
    pub fn luma(image: &RgbaImage) -> Self {
        Self::by(image, |p| luma_fast(p) as u8)
    }

    fn by(image: &RgbaImage, f: impl Fn(&image::Rgba<u8>) -> u8) -> Self {
        let (w, h) = image.dimensions();
        let v: Vec<u8> = image.pixels().map(f).collect();
        let (lo, hi) = v
            .iter()
            .fold((u8::MAX, u8::MIN), |(lo, hi), &x| (lo.min(x), hi.max(x)));
        Self { w, h, v, lo, hi }
    }

    /// The whiteness `frac` of the way from the cut's lowest to its highest.
    pub fn level(&self, frac: f32) -> f32 {
        f32::from(self.lo) + f32::from(self.hi.saturating_sub(self.lo)) * frac
    }

    pub fn is_ink(&self, x: u32, y: u32, cut: f32) -> bool {
        f32::from(self.v[(y * self.w + x) as usize]) > cut
    }

    /// The blobs brighter than `cut`, left to right ([`blobs`]).
    pub fn blobs(&self, cut: f32) -> Vec<Glyph> {
        blobs(self.w, self.h, |i| f32::from(self.v[i]) > cut)
    }

    /// The pixels brighter than `cut` inside `b`, as white ink on black with a black margin of
    /// `m` pixels all round.
    pub fn ink(&self, b: Glyph, cut: f32, m: u32) -> RgbaImage {
        text::draw_ink(b.w() + 2 * m, b.h() + 2 * m, |x, y| {
            let inside = x >= m && y >= m && x < m + b.w() && y < m + b.h();
            inside && self.is_ink(b.x0 + x - m, b.y0 + y - m, cut)
        })
    }
}

/// The connected blobs of `ink` (a `w`×`h` grid, row by row) that stand clear of the grid's
/// edges, left to right. Art that runs off the cut's edge (the bar's rim, the scene beside the
/// bar) is left out.
fn blobs(w: u32, h: u32, ink: impl Fn(usize) -> bool) -> Vec<Glyph> {
    let mut out: Vec<Glyph> = components(w, h, Connect::Four, ink)
        .into_iter()
        .filter(|c| !c.edge)
        .map(|c| Glyph {
            x0: c.x0,
            x1: c.x1 + 1,
            y0: c.y0,
            y1: c.y1 + 1,
        })
        .collect();
    out.sort_by_key(|g| g.x0);
    out
}

/// `blobs` (left to right) with the pieces of one glyph joined: blobs whose columns overlap are
/// merged, again and again, unless the merge would be taller than `max_h`, the tallest a glyph
/// can be. So a digit broken by its glow comes back whole, while scene art just above or below
/// the bar stays apart from it.
pub fn merge(blobs: &[Glyph], max_h: u32) -> Vec<Glyph> {
    let mut merged = blobs.to_vec();
    let joinable = |a: &Glyph, b: &Glyph| {
        a.x0 < b.x1 && b.x0 < a.x1 && a.y1.max(b.y1) - a.y0.min(b.y0) <= max_h
    };
    'again: loop {
        for i in 0..merged.len() {
            for j in i + 1..merged.len() {
                if joinable(&merged[i], &merged[j]) {
                    let b = merged.remove(j);
                    merged[i] = merged[i].union(&b);
                    continue 'again;
                }
            }
        }
        break;
    }
    merged.sort_by_key(|g| g.x0);
    merged
}

/// White ink on black made a pixel bolder, right and down. The OS engine misreads the collapsed
/// bar's thin strokes ("4-7" as "44"), and reads them bolder.
pub fn bold(ink: &RgbaImage) -> RgbaImage {
    let (w, h) = ink.dimensions();
    let on = |x: u32, y: u32| ink.get_pixel(x, y)[0] > 127;
    text::draw_ink(w, h, |x, y| {
        on(x, y)
            || (x > 0 && on(x - 1, y))
            || (y > 0 && on(x, y - 1))
            || (x > 0 && y > 0 && on(x - 1, y - 1))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn g(x0: u32, x1: u32, y0: u32, y1: u32) -> Glyph {
        Glyph { x0, x1, y0, y1 }
    }

    fn grid(rows: &[&str]) -> (u32, u32, Vec<bool>) {
        let w = rows[0].len() as u32;
        let ink = rows.concat().chars().map(|c| c == '#').collect();
        (w, rows.len() as u32, ink)
    }

    #[test]
    fn blobs_running_off_the_edge_are_left_out() {
        let (w, h, ink) = grid(&["......", ".##...", ".##...", "...###"]);
        assert_eq!(blobs(w, h, |i| ink[i]), vec![g(1, 3, 1, 3)]);
    }

    #[test]
    fn pieces_of_a_glyph_merge_through_each_other() {
        // A "2" in three pieces: a stub at the top left, the curve, and the base. The stub
        // and the base only overlap through the curve.
        let pieces = [g(37, 40, 9, 14), g(37, 49, 20, 24), g(40, 49, 7, 19)];
        assert_eq!(merge(&pieces, 26), vec![g(37, 49, 7, 24)]);
    }

    #[test]
    fn a_merge_taller_than_a_glyph_is_refused() {
        // A dash and scene art below it, in the same columns.
        let blobs = [g(28, 35, 17, 19), g(28, 35, 27, 50)];
        assert_eq!(merge(&blobs, 26), blobs.to_vec());
    }

    #[test]
    fn bold_grows_ink_right_and_down() {
        let mut img = RgbaImage::from_pixel(3, 3, image::Rgba([0, 0, 0, 255]));
        img.put_pixel(1, 1, image::Rgba([255; 4]));
        let b = bold(&img);
        let on = |x, y| b.get_pixel(x, y)[0] == 255;
        assert!(on(1, 1) && on(2, 1) && on(1, 2) && on(2, 2));
        assert!(!on(0, 0) && !on(0, 1) && !on(1, 0));
    }
}
