//! The list's numbers: a trait's count, in its box or under its name, and the badge's.

use std::sync::LazyLock;

use image::RgbaImage;

use super::ink::Ink;
use super::name::NAME_Y;
use crate::correlation::Picture;
use crate::digits;
use crate::layout::Px;
use crate::panel;

// Reference units: x from the cut's left edge, y from the row's middle.

/// An active trait's count.
const COUNT_X: (i32, i32) = (67, 96);
const COUNT_Y: (i32, i32) = (-13, 13);
/// Between it and the name, where a started trait's name has letters.
const BETWEEN_X: (i32, i32) = (97, 102);
/// A started trait's count: the first digit under its name.
const STARTED_X: (i32, i32) = (70, 84);
const STARTED_Y: (i32, i32) = (8, 26);
/// The number in the badge, from the middle of the row that would come next.
const MORE_X: (i32, i32) = (12, 34);
const MORE_Y: (i32, i32) = (-20, 4);
/// The badge, and the least share of it in its shade, which is the tooltips'.
const BADGE_X: (u32, u32) = (38, 54);
const MIN_BADGE: f32 = 0.4;

/// Whether the row at `y` has a count box, as an active trait's has: a digit in it, and room between
/// it and the name.
pub fn is_boxed(image: &RgbaImage, y: i32) -> bool {
    let x = (COUNT_X.0, BETWEEN_X.1 + 40);
    let Some(ink) = Ink::of(image, x, (y + NAME_Y.0, y + STARTED_Y.1)) else {
        return false;
    };
    let any = |(from, to): (i32, i32)| {
        (from - COUNT_X.0..to - COUNT_X.0).any(|x| ink.column(x).any(|v| v > 0.5))
    };
    any(COUNT_X) && !any(BETWEEN_X)
}

/// The count in an active row's box.
pub fn boxed(image: &RgbaImage, y: i32) -> Option<u8> {
    BOXED.number(&Ink::of(image, COUNT_X, (y + COUNT_Y.0, y + COUNT_Y.1))?)
}

/// The count of a trait that's started: short of its first tier, so its first digit's width tells
/// a 1 from a 2, where it can be no more than that.
pub fn started(image: &RgbaImage, y: i32, first: u8) -> Option<u8> {
    let ink = Ink::of(image, STARTED_X, (y + STARTED_Y.0, y + STARTED_Y.1))?;
    let blob = ink.blobs().into_iter().find(|b| b.at.h >= 9)?;
    match (first, blob.at.w) {
        (_, ..=4) => Some(1),
        (3, 6..=11) => Some(2),
        _ => None,
    }
}

/// How many more traits the badge says there are: none without it, `None` when it can't be read.
/// `y` is the middle of the row that would come next.
pub fn more(image: &RgbaImage, y: i32) -> Option<u8> {
    let (y0, y1) = (y + MORE_Y.0, y + MORE_Y.1);
    let badge = Px::span(BADGE_X.0, y0 as u32, BADGE_X.1, y1 as u32);
    let shade = panel::share(image.into(), badge);
    if shade < MIN_BADGE {
        return Some(0);
    }
    BADGE
        .number(&Ink::of(image, MORE_X, (y0, y1))?)
        .filter(|&n| n > 0)
}

/// One font's digits, for numbers whose digits stand where they will ([`digits`] reads those that
/// keep to their places). Each picture is a digit's ink scaled to [`SHAPE`]'s height, in its middle.
struct Font(Vec<(u8, Picture)>);

const SHAPE: (usize, usize) = (12, 14);
/// How well a digit must fit its picture, and how much better than any other digit's.
const MIN_FIT: f32 = 0.8;
const MIN_LEAD: f32 = 0.06;
/// The least height of a digit, reference units.
const MIN_DIGIT_H: u32 = 11;

static BOXED: LazyLock<Font> =
    LazyLock::new(|| Font::parse(include_str!("../../digits/traits.txt")));
static BADGE: LazyLock<Font> =
    LazyLock::new(|| Font::parse(include_str!("../../digits/traits_more.txt")));

impl Font {
    fn parse(text: &str) -> Self {
        let digits = digits::pictures(text).filter_map(|(digit, rows)| {
            let picture = Picture::new(rows.into_iter().flatten())?;
            Some((digit.parse().ok()?, picture))
        });
        Self(digits.collect())
    }

    /// The number the ink's blobs spell, all of them digits.
    fn number(&self, ink: &Ink) -> Option<u8> {
        let mut blobs = ink.blobs();
        blobs.retain(|b| b.at.h >= MIN_DIGIT_H);
        if blobs.is_empty() || blobs.len() > 2 {
            return None;
        }
        blobs
            .iter()
            .try_fold(0, |n, b| Some(n * 10 + self.digit(&shape(ink, b.at)?)?))
    }

    fn digit(&self, shape: &Picture) -> Option<u8> {
        let fits = self
            .0
            .iter()
            .map(|(digit, of)| (of.likeness(shape), *digit));
        let mut fits: Vec<(f32, u8)> = fits.collect();
        fits.sort_by(|a, b| b.0.total_cmp(&a.0));
        let &[(fit, digit), (next, _), ..] = fits.as_slice() else {
            return None;
        };
        (fit >= MIN_FIT && fit - next >= MIN_LEAD).then_some(digit)
    }
}

/// A blob's ink as a font's pictures have it.
fn shape(ink: &Ink, blob: Px) -> Option<Picture> {
    let (w, h) = SHAPE;
    let step = blob.h as f32 / h as f32;
    let left = (blob.x + blob.right()) as f32 / 2.0 - w as f32 / 2.0 * step;
    Picture::new((0..w * h).map(|i| {
        let (x, y) = (
            left + ((i % w) as f32 + 0.5) * step - 0.5,
            blob.y as f32 + ((i / w) as f32 + 0.5) * step - 0.5,
        );
        let (fx, fy) = (x.floor(), y.floor());
        let (dx, dy) = (x - fx, y - fy);
        let at = |i: i32, j: i32| ink.at(fx as i32 + i, fy as i32 + j);
        (at(0, 0) * (1.0 - dx) + at(1, 0) * dx) * (1.0 - dy)
            + (at(0, 1) * (1.0 - dx) + at(1, 1) * dx) * dy
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::fill;

    #[test]
    fn a_started_count_is_read_only_where_its_width_settles_it() {
        // A digit as wide as this, its row's middle at 30.
        let started = |width: u32, first: u8| {
            let mut image = RgbaImage::new(100, 60);
            fill(&mut image, STARTED_X.0 as u32 + 2, 40, width, 12, [230; 3]);
            started(&image, 30, first)
        };
        assert_eq!((started(3, 2), started(3, 4)), (Some(1), Some(1)));
        assert_eq!(started(8, 3), Some(2));
        // Short of 4, it's a 2 or a 3.
        assert_eq!(started(8, 4), None);
    }

    #[test]
    fn every_digit_reads_as_itself() {
        for (font, digits) in [(&*BOXED, 0..=9), (&*BADGE, 1..=7)] {
            let have: Vec<u8> = font.0.iter().map(|(d, _)| *d).collect();
            assert_eq!(have, digits.collect::<Vec<u8>>());
            for (digit, shape) in &font.0 {
                assert_eq!(font.digit(shape), Some(*digit));
            }
        }
        // The badge's font has no picture of these, so they must stay unread.
        for (digit, shape) in BOXED.0.iter().filter(|(d, _)| [0, 8, 9].contains(d)) {
            assert_eq!(BADGE.digit(shape), None, "{digit}");
        }
    }
}
