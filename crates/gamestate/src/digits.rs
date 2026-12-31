//! Reads a number in the game's font by its pixels: each digit is compared with a picture of it.
//!
//! The game draws a number of one kind in one font, at one size, in one place: every digit as
//! wide as the next, the last (or the middle) where it always is. So nothing needs finding. The
//! whole number is matched at once: for each length it can have, the pixels under its digits are
//! laid against each digit's picture, and the number whose picture fits best is the one drawn.
//! It costs microseconds where the OS engine takes milliseconds a number, reads a lone digit the
//! engine can't, and can leave out pixels something else is drawn over.
//!
//! The pictures (`digits/*.txt`) are the mean of the labelled cuts' digits at 1440 pixels tall,
//! brightness in sixteenths. Spots are in reference units like all the others, so the number is
//! sampled at the picture's size whatever the window's.

use std::collections::BTreeMap;
use std::sync::LazyLock;

use image::RgbaImage;

use crate::correlation::Sums;
use crate::pixel::sample;

/// The ten digits of one size of number, and its minus sign if it has one.
pub struct Font {
    /// A digit's picture, reference units.
    w: usize,
    h: usize,
    /// From one digit's left edge to the next's.
    advance: i32,
    /// Each pixel of the digits' pictures, row by row, for every digit at once. A minus sign comes
    /// after the digits ([`MINUS`]), where it stands in the place left of the first digit's.
    glyphs: Vec<PerGlyph>,
    /// Each picture's sum and sum of squares.
    sums: PerGlyph,
    squares: PerGlyph,
}

/// The minus sign's index among a font's pictures.
const MINUS: usize = 10;
/// One number for each of a font's pictures, with room to spare: the compiler works on four at a
/// time.
type PerGlyph = [f32; 12];

/// The number in a player's HP box. Someone knocked out shows less than nothing for a while
/// ("-4") before their HP becomes 0.
pub static SMALL: LazyLock<Font> =
    LazyLock::new(|| Font::parse(include_str!("digits/small.txt"), 9));
/// The local player's big HP number. Their match is over when it would go below 0, so it has no
/// minus sign.
pub static BIG: LazyLock<Font> = LazyLock::new(|| Font::parse(include_str!("digits/big.txt"), 17));

/// How a number sits in its spot: the left edge of its last digit's picture when it has one, two
/// and three digits, reference units.
pub type Layout = [i32; 3];

/// A number as read.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Number {
    /// 0 for one below it.
    pub value: u32,
    /// How well its picture fits, 1 for pixel for pixel.
    pub fit: f32,
    /// How much better it fits than any other number.
    pub lead: f32,
}

/// How far up or down a number may sit from its spot, reference units.
const SLACK: i32 = 2;
/// How well a minus sign must fit to be one.
const MINUS_FIT: f32 = 0.6;
/// A fit this good can't be bettered elsewhere.
const PLAIN: f32 = 0.97;

/// How far a number sits from its spot, in samples.
type Moved = (i32, i32);

/// The pictures in a font's file, each with what it's of: blocks of that and the rows of the
/// picture, in hexadecimal with `.` for 0.
pub(crate) fn pictures(text: &str) -> impl Iterator<Item = (&str, Vec<Vec<f32>>)> {
    let brightness = |c: char| c.to_digit(16).unwrap_or(0) as f32 / 15.0;
    text.split("\n\n").filter_map(move |block| {
        let (of, rows) = block.trim().split_once('\n')?;
        let rows = rows
            .lines()
            .map(|row| row.chars().map(brightness).collect());
        Some((of, rows.collect()))
    })
}

impl Font {
    fn parse(text: &str, advance: i32) -> Self {
        let pictures: Vec<Vec<Vec<f32>>> = pictures(text).map(|(_, rows)| rows).collect();
        let (w, h) = (pictures[0][0].len(), pictures[0].len());
        let mut glyphs = vec![PerGlyph::default(); w * h];
        let (mut sums, mut squares) = (PerGlyph::default(), PerGlyph::default());
        for (g, rows) in pictures.iter().enumerate() {
            for (at, &v) in glyphs.iter_mut().zip(rows.iter().flatten()) {
                at[g] = v;
                sums[g] += v;
                squares[g] += v * v;
            }
        }
        Self {
            w,
            h,
            advance,
            glyphs,
            sums,
            squares,
        }
    }

    /// Reads a number no more than 100 out of `image`, drawn `u` pixels to the reference unit.
    /// `at` is where the layout's zero and the top of the digits' pictures are, in the image's
    /// pixels. `hidden(x, y)` says which pixels something else is drawn over: they count for
    /// nothing.
    pub fn read(
        &self,
        image: &RgbaImage,
        at: (f32, f32),
        layout: Layout,
        u: f32,
        hidden: impl Fn(u32, u32) -> bool,
    ) -> Option<Number> {
        // At 1440 pixels tall a number sits on whole units; in a window of another size it can
        // sit between two.
        let fine = (u - 1.0).abs() > 0.01;
        let per = if fine { 2 } else { 1 };
        let grid = self.sampled(image, at, &layout, u, per, &hidden);
        // A unit at a time, out from its spot, until it plainly fits: at 1440 pixels tall it
        // does where it should be, or a pixel up or down.
        let mut near: Vec<Moved> = (-SLACK..=SLACK)
            .flat_map(|y| (-1..=1).map(move |x| (x, y)))
            .collect();
        near.sort_by_key(|(x, y)| x * x + y * y);
        let units = near.iter().map(|&(x, y)| (x * per, y * per));
        let (mut number, mut moved) = self.search(&grid, &layout, units, PLAIN)?;
        if fine {
            let close = near.iter().filter(|(_, y)| y.abs() <= 1);
            let halves = close.map(|&(x, y)| (moved.0 + x, moved.1 + y));
            (number, moved) = self.search(&grid, &layout, halves, f32::INFINITY)?;
        }
        // A minus sign is too small to tell in the whole: it's looked for by itself.
        if number.value > 0 && self.minus(&grid, &layout, moved, number.value) {
            number.value = 0;
        }
        Some(number)
    }

    /// The number that fits best in any of these places, and where, once one fits this well or
    /// they have all been tried.
    fn search(
        &self,
        grid: &Grid,
        layout: &Layout,
        places: impl Iterator<Item = Moved>,
        enough: f32,
    ) -> Option<(Number, Moved)> {
        let mut best: Option<(Number, Moved)> = None;
        for moved in places {
            let Some(number) = self.fitted(grid, layout, moved) else {
                continue;
            };
            if best.is_none_or(|(b, _)| number.fit > b.fit) {
                best = Some((number, moved));
            }
            if number.fit >= enough {
                break;
            }
        }
        best
    }

    /// Whether a minus sign stands left of a number found there.
    fn minus(&self, grid: &Grid, layout: &Layout, moved: Moved, value: u32) -> bool {
        let digits = value.ilog10() + 1;
        let left = layout[digits as usize - 1] - self.advance * digits as i32;
        let cell = self.cell(grid, left, moved);
        Spread::of(&[&cell]).fits(&[], &cell)[MINUS] >= MINUS_FIT
    }

    /// The part of the image any number tried can cover, `per` samples to the unit.
    fn sampled(
        &self,
        image: &RgbaImage,
        (x, y): (f32, f32),
        layout: &Layout,
        u: f32,
        per: i32,
        hidden: &impl Fn(u32, u32) -> bool,
    ) -> Grid {
        let lefts =
            (1..=3).map(|digits| layout[digits as usize - 1] - self.advance * digits.min(2));
        let x0 = lefts.min().unwrap_or(0) - 2;
        let x1 = layout.iter().max().unwrap_or(&0) + self.w as i32 + 2;
        let y0 = -SLACK - 1;
        let (w, h) = ((x1 - x0) * per, (self.h as i32 + 2 * (SLACK + 1)) * per);
        let (x, y) = (x.round(), y.round());
        let point = |i: i32, from: i32| from as f32 + i as f32 / per as f32 + 0.5;
        let v = (0..h)
            .flat_map(|j| (0..w).map(move |i| (i, j)))
            .map(|(i, j)| {
                let (px, py) = (x + point(i, x0) * u - 0.5, y + point(j, y0) * u - 0.5);
                sample(image, px, py, u, hidden)
            })
            .collect();
        Grid {
            v,
            w: w as usize,
            x0,
            y0,
            per,
        }
    }

    /// The number that fits best in one place, or `None` when too much of it is hidden.
    fn fitted(&self, grid: &Grid, layout: &Layout, moved: Moved) -> Option<Number> {
        // Each length's digits by their places from the last, the first one first. Nothing stands
        // left of a shorter number, so the place there comes last: without it, "0" fits a "100"
        // as well.
        const PLACES: [&[i32]; 3] = [&[0, 1], &[1, 0, 2], &[2, 1, 0]];
        let lefts = |digits: usize| {
            let left = move |place| layout[digits - 1] - self.advance * place;
            PLACES[digits - 1].iter().map(left)
        };
        // Lengths set against the same edge share their digits' places.
        let mut cells: BTreeMap<i32, Cell> = BTreeMap::new();
        for left in (1..=3).flat_map(lefts) {
            cells
                .entry(left)
                .or_insert_with(|| self.cell(grid, left, moved));
        }

        let mut best = Best::default();
        for digits in 1..=3 {
            let at: Vec<&Cell> = lefts(digits).map(|left| &cells[&left]).collect();
            let seen = Spread::of(&at);
            // Half its pixels at least must show.
            if seen.n < (self.w * self.h * digits) as f32 * 0.5 {
                continue;
            }
            let ones = at[digits - 1];
            match digits {
                1 => best.take(0, &seen.fits(&[], ones)[..10]),
                2 => (1..10).for_each(|ten| {
                    best.take(10 * ten as u32, &seen.fits(&[(at[0], ten)], ones)[..10]);
                }),
                // A hundred, and no more.
                _ => best.take(100, &seen.fits(&[(at[0], 1), (at[1], 0)], ones)[..1]),
            }
        }
        best.number()
    }

    /// One digit's place, its left edge at `left`, laid against all ten digits.
    fn cell(&self, grid: &Grid, left: i32, moved: Moved) -> Cell {
        let mut seen = vec![0.0f32; self.w * self.h];
        let mut covered: Vec<usize> = Vec::new();
        for (i, s) in seen.iter_mut().enumerate() {
            let (x, y) = (left + (i % self.w) as i32, (i / self.w) as i32);
            match grid.at(x, y, moved) {
                Some(v) => *s = v,
                None => covered.push(i),
            }
        }
        let mut cell = Cell {
            n: (seen.len() - covered.len()) as f32,
            a: seen.iter().sum(),
            aa: seen.iter().map(|x| x * x).sum(),
            b: self.sums,
            bb: self.squares,
            ab: PerGlyph::default(),
        };
        for (s, glyphs) in seen.iter().zip(&self.glyphs) {
            for (ab, g) in cell.ab.iter_mut().zip(glyphs) {
                *ab += s * g;
            }
        }
        for &i in &covered {
            for (g, v) in self.glyphs[i].iter().enumerate() {
                cell.b[g] -= v;
                cell.bb[g] -= v * v;
            }
        }
        cell
    }
}

/// A piece of the image sampled on the pictures' own pixels, so that trying a number in many
/// places costs no more reading of the image.
struct Grid {
    /// Brightness, `None` where it's hidden.
    v: Vec<Option<f32>>,
    w: usize,
    /// Its first sample's place, units.
    x0: i32,
    y0: i32,
    /// Samples to the unit.
    per: i32,
}

impl Grid {
    /// The sample at a unit of a number that sits there.
    fn at(&self, x: i32, y: i32, moved: Moved) -> Option<f32> {
        let i = usize::try_from((x - self.x0) * self.per + moved.0).ok()?;
        let j = usize::try_from((y - self.y0) * self.per + moved.1).ok()?;
        let inside = i < self.w;
        inside.then(|| self.v.get(j * self.w + i).copied()?)?
    }
}

/// The best of the numbers tried so far, and how well the next best fits.
#[derive(Default)]
struct Best {
    first: Option<(u32, f32)>,
    next: f32,
}

impl Best {
    /// Takes in how well the numbers from `from` on fit.
    fn take(&mut self, from: u32, fits: &[f32]) {
        for (value, &fit) in (from..).zip(fits) {
            let behind = match self.first {
                Some((_, best)) if fit <= best => fit,
                passed => {
                    self.first = Some((value, fit));
                    passed.map_or(0.0, |(_, fit)| fit)
                }
            };
            self.next = self.next.max(behind);
        }
    }

    fn number(self) -> Option<Number> {
        let (value, fit) = self.first?;
        let lead = fit - self.next;
        Some(Number { value, fit, lead })
    }
}

/// One digit's place laid against every digit: what [`Sums`] holds, the image's own part once.
struct Cell {
    n: f32,
    a: f32,
    aa: f32,
    b: PerGlyph,
    bb: PerGlyph,
    ab: PerGlyph,
}

/// The image's own part of [`Sums`] under a whole number, the same whatever the number.
struct Spread {
    n: f32,
    a: f32,
    aa: f32,
}

impl Spread {
    fn of(cells: &[&Cell]) -> Self {
        let mut all = Self {
            n: 0.0,
            a: 0.0,
            aa: 0.0,
        };
        for cell in cells {
            all.n += cell.n;
            all.a += cell.a;
            all.aa += cell.aa;
        }
        all
    }

    /// How well numbers fit that begin with `first`'s digits in their places and end with each of
    /// the digits in `last`: [`Sums::correlation`], for all of them at once.
    fn fits(&self, first: &[(&Cell, usize)], last: &Cell) -> PerGlyph {
        let (mut b, mut bb, mut ab) = (0.0, 0.0, 0.0);
        for (cell, digit) in first {
            b += cell.b[*digit];
            bb += cell.bb[*digit];
            ab += cell.ab[*digit];
        }
        let Self { n, a, aa } = *self;
        std::array::from_fn(|i| {
            let (b, bb, ab) = (b + last.b[i], bb + last.bb[i], ab + last.ab[i]);
            Sums {
                n,
                a,
                b,
                aa,
                bb,
                ab,
            }
            .correlation()
        })
    }
}

#[cfg(test)]
impl Font {
    /// Draws a number the way the game does: cream on what's there.
    pub fn draw(&self, image: &mut RgbaImage, (x, y): (i32, i32), layout: Layout, value: i32) {
        let digits = value.unsigned_abs().to_string();
        let last = x + layout[digits.len() - 1];
        let minus = (value < 0).then_some(MINUS);
        let glyphs = digits.bytes().rev().map(|b| usize::from(b - b'0'));
        for (k, glyph) in glyphs.chain(minus).enumerate() {
            for (i, v) in self.glyphs.iter().map(|g| g[glyph]).enumerate() {
                let px = last - self.advance * k as i32 + (i % self.w) as i32;
                let py = y + (i / self.w) as i32;
                let p = image.get_pixel_mut(px as u32, py as u32);
                let v = p[0].max((v * 235.0) as u8);
                p.0 = [v, v, v, 255];
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LAYOUT: Layout = [40, 44, 48];

    fn drawn(font: &Font, value: i32) -> RgbaImage {
        let mut image = RgbaImage::new(80, 40);
        font.draw(&mut image, (0, 8), LAYOUT, value);
        image
    }

    fn read(font: &Font, image: &RgbaImage, y: f32, u: f32) -> Option<Number> {
        font.read(image, (0.0, y), LAYOUT, u, |_, _| false)
    }

    #[test]
    fn every_number_reads_as_itself() {
        for font in [&*SMALL, &*BIG] {
            for value in 0..=100 {
                let r = read(font, &drawn(font, value), 8.0, 1.0).expect("a number");
                assert_eq!(r.value, value as u32);
                assert!(r.fit > 0.97 && r.lead > 0.02, "{value}: {r:?}");
            }
        }
    }

    #[test]
    fn a_number_below_zero_is_zero() {
        for value in 1..=30 {
            let r = read(&SMALL, &drawn(&SMALL, -value), 8.0, 1.0).expect("a number");
            assert!(
                r.value == 0 && r.fit > 0.95 && r.lead > 0.02,
                "-{value}: {r:?}"
            );
        }
    }

    #[test]
    fn a_number_a_little_off_its_spot_or_dimmed_still_reads() {
        let mut image = drawn(&SMALL, 58);
        assert_eq!(read(&SMALL, &image, 6.0, 1.0).map(|r| r.value), Some(58));
        for p in image.pixels_mut() {
            p.0 = [p[0] / 3 + 8, p[1] / 3 + 8, p[2] / 3 + 8, 255];
        }
        let r = read(&SMALL, &image, 8.0, 1.0).expect("a number");
        assert!(r.value == 58 && r.fit > 0.95, "{r:?}");
    }

    #[test]
    fn numbers_read_in_a_window_of_another_size() {
        use image::imageops::{FilterType, resize};
        for u in [0.75f32, 1.5, 2.0] {
            for value in [7, 38, 80, 100] {
                let image = drawn(&SMALL, value);
                let side = |n: u32| (n as f32 * u) as u32;
                let image = resize(&image, side(80), side(40), FilterType::Triangle);
                let r = read(&SMALL, &image, 8.0 * u, u).expect("a number");
                assert!(
                    r.value == value as u32 && r.fit > 0.9,
                    "{value} at {u}: {r:?}"
                );
            }
        }
    }

    #[test]
    fn hidden_pixels_count_for_nothing() {
        let mut image = drawn(&BIG, 73);
        // Something bright over the top left of the "7".
        for y in 8..16 {
            for x in 27..34 {
                image.put_pixel(x, y, image::Rgba([255, 255, 255, 255]));
            }
        }
        let r = BIG
            .read(&image, (0.0, 8.0), LAYOUT, 1.0, |x, y| x < 34 && y < 16)
            .expect("a number");
        assert!(r.value == 73 && r.fit > 0.97, "{r:?}");
    }

    #[test]
    fn a_flat_picture_fits_nothing() {
        let grey = RgbaImage::from_pixel(80, 40, image::Rgba([90, 90, 90, 255]));
        assert!(read(&SMALL, &grey, 8.0, 1.0).is_none_or(|r| r.fit < 0.1));
    }
}
