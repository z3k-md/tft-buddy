//! What a player's name looks like in the player list. Its picture is the mean of every glimpse at
//! it, so a letter one glimpse had covered by a status badge is there from another.

use buddy_vision::wide;
use image::{Rgba, RgbaImage};

use super::votes::Extent;
use crate::correlation::Sums;

/// More than this is ink.
const INKED: u8 = 140;
/// The fewest pixels of ink a name has.
const LEAST_INK: usize = 24;
/// Glimpses a picture is the mean of, at most: enough to even out the scene behind the plate, few
/// enough to follow a change.
const MOST_GLIMPSES: f32 = 8.0;
/// This like where it sits, and no small move is tried for a better fit.
const FITS: f32 = 0.95;
/// Less like than this where it sits, and no small move makes them one name.
const APART: f32 = 0.35;

/// Right and down.
pub type Shift = (isize, isize);

/// A pixel each way. Rows sit on whole pixels, so most glimpses fit unmoved: that comes first.
const SHIFTS: [Shift; 9] = [
    (0, 0),
    (0, -1),
    (0, 1),
    (-1, 0),
    (1, 0),
    (-1, -1),
    (1, -1),
    (-1, 1),
    (1, 1),
];

/// One pixel of a name's spot, with how much ink it holds.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Pixel {
    Clear(u8),
    /// Its ink counts for nothing against a picture, but is better than none for reading the name.
    Shaded(u8),
    /// Under a badge, or off the cut.
    Hidden,
}

/// One row's name as one cut shows it, a pixel to the reference unit.
#[derive(Debug, Clone, PartialEq)]
pub struct Glimpse {
    /// 0 to 255.
    ink: Vec<u8>,
    /// 255 where it's clear, 0 where it isn't: a mask, for [`row_sums`].
    clear: Vec<u8>,
    hidden: Vec<bool>,
}

impl Glimpse {
    pub const W: usize = 236;
    pub const H: usize = 24;
    const SIZE: usize = Self::W * Self::H;

    pub fn new(pixel: impl Fn(usize, usize) -> Pixel) -> Self {
        let mut glimpse = Self {
            ink: vec![0; Self::SIZE],
            clear: vec![0; Self::SIZE],
            hidden: vec![true; Self::SIZE],
        };
        for y in 0..Self::H {
            for x in 0..Self::W {
                glimpse.set(y * Self::W + x, pixel(x, y));
            }
        }
        glimpse
    }

    fn set(&mut self, i: usize, pixel: Pixel) {
        (self.ink[i], self.clear[i], self.hidden[i]) = match pixel {
            Pixel::Clear(ink) => (ink, 255, false),
            Pixel::Shaded(ink) => (ink, 0, false),
            Pixel::Hidden => (0, 0, true),
        };
    }

    fn pixel(&self, i: usize) -> Pixel {
        match (self.hidden[i], self.clear[i]) {
            (true, _) => Pixel::Hidden,
            (_, 0) => Pixel::Shaded(self.ink[i]),
            _ => Pixel::Clear(self.ink[i]),
        }
    }

    fn column(x: usize) -> impl Iterator<Item = usize> {
        (x..Self::SIZE).step_by(Self::W)
    }

    fn is_inked(&self, x: usize) -> bool {
        Self::column(x).any(|i| self.ink[i] > INKED)
    }

    /// Whether there's a name in it at all.
    pub fn has_ink(&self) -> bool {
        self.ink.iter().filter(|&&i| i > INKED).count() >= LEAST_INK
    }

    /// The last column with ink in it, `None` when that may be hidden.
    pub fn end(&self) -> Option<usize> {
        let last = (0..Self::W).rfind(|&x| self.is_inked(x))?;
        let mut after = (last + 1..Self::W).flat_map(Self::column);
        after.all(|i| self.clear[i] != 0).then_some(last)
    }
}

wide! {
    /// What a correlation of two rows is made of, of the pixels clear in both: how many, the sums of
    /// their inks, of those squared, and of their products. A row is far too short for an overflow,
    /// so there are no checks for one: the compiler does a dozen pixels at once.
    fn row_sums(ours: (&[u8], &[u8]), theirs: (&[u8], &[u8])) -> [u32; 6] {
        let mut sums = [0u32; 6];
        let (ours, theirs) = (ours.0.iter().zip(ours.1), theirs.0.iter().zip(theirs.1));
        for ((&p, &ps), (&q, &qs)) in ours.zip(theirs) {
            let both = ps & qs;
            let (p, q) = (u32::from(p & both), u32::from(q & both));
            let of = [
                u32::from(both & 1),
                p,
                q,
                p.wrapping_mul(p),
                q.wrapping_mul(q),
                p.wrapping_mul(q),
            ];
            for (sum, v) in sums.iter_mut().zip(of) {
                *sum = sum.wrapping_add(v);
            }
        }
        sums
    }
}

#[derive(Debug, Clone)]
pub struct NamePicture {
    /// How many glimpses each pixel is the mean of; 0 where it has never been clear.
    glimpses: Vec<f32>,
    mean: Vec<f32>,
    drawn: Glimpse,
}

impl NamePicture {
    pub fn new(glimpse: &Glimpse) -> Self {
        let mut picture = Self {
            glimpses: vec![0.0; Glimpse::SIZE],
            mean: vec![0.0; Glimpse::SIZE],
            drawn: Glimpse::new(|_, _| Pixel::Hidden),
        };
        picture.add(glimpse, (0, 0));
        picture
    }

    /// Adds a glimpse that fits it moved by `shift`.
    pub fn add(&mut self, glimpse: &Glimpse, (dx, dy): Shift) {
        for y in 0..Glimpse::H {
            let Some(their_y) = moved(y, dy, Glimpse::H) else {
                continue;
            };
            for x in 0..Glimpse::W {
                if let Some(their_x) = moved(x, dx, Glimpse::W) {
                    let pixel = glimpse.pixel(their_y * Glimpse::W + their_x);
                    self.add_pixel(y * Glimpse::W + x, pixel);
                }
            }
        }
    }

    fn add_pixel(&mut self, i: usize, pixel: Pixel) {
        match pixel {
            Pixel::Clear(ink) => {
                let n = self.glimpses[i].min(MOST_GLIMPSES - 1.0);
                self.mean[i] = (self.mean[i] * n + f32::from(ink)) / (n + 1.0);
                self.glimpses[i] = n + 1.0;
                self.drawn.set(i, Pixel::Clear(self.mean[i] as u8));
            }
            Pixel::Shaded(_) if self.glimpses[i] == 0.0 => self.drawn.set(i, pixel),
            Pixel::Shaded(_) | Pixel::Hidden => {}
        }
    }

    /// How like the glimpse is, and how far it's moved: the best correlation of their ink within a
    /// pixel each way, over what's clear in both.
    pub fn likeness(&self, glimpse: &Glimpse) -> (f32, Shift) {
        let mut best = (f32::MIN, (0, 0));
        for shift in SHIFTS {
            let like = self.correlation(glimpse, shift);
            if like > best.0 {
                best = (like, shift);
            }
            if best.0 > FITS || best.0 < APART {
                break;
            }
        }
        best
    }

    fn correlation(&self, glimpse: &Glimpse, (dx, dy): Shift) -> f32 {
        let len = Glimpse::W - dx.unsigned_abs();
        let (our_x, their_x) = ((-dx).max(0) as usize, dx.max(0) as usize);
        let span = |x: usize, y: usize| {
            let from = y * Glimpse::W + x;
            from..from + len
        };
        // Whole numbers, a row at a time.
        let mut sums = [0u64; 6];
        for y in 0..Glimpse::H {
            let Some(their_y) = moved(y, dy, Glimpse::H) else {
                continue;
            };
            let (ours, theirs) = (span(our_x, y), span(their_x, their_y));
            let row = row_sums(
                (&self.drawn.ink[ours.clone()], &self.drawn.clear[ours]),
                (&glimpse.ink[theirs.clone()], &glimpse.clear[theirs]),
            );
            for (sum, v) in sums.iter_mut().zip(row) {
                *sum += u64::from(v);
            }
        }
        let [n, a, b, aa, bb, ab] = sums.map(|sum| sum as f32);
        let (one, two) = (1.0 / 255.0, 1.0 / (255.0 * 255.0));
        Sums {
            n,
            a: a * one,
            b: b * one,
            aa: aa * two,
            bb: bb * two,
            ab: ab * two,
        }
        .correlation()
    }

    /// How much of the name has been seen, if only in a shadow: all of it when nothing is hidden
    /// from its first column on.
    pub fn extent(&self) -> Extent {
        let Some(first) = (0..Glimpse::W).find(|&x| self.drawn.is_inked(x)) else {
            return Extent::Part;
        };
        // From a little before it: a name cut off at the left is not whole.
        let mut name = (first.saturating_sub(2)..Glimpse::W).flat_map(Glimpse::column);
        let cut = name.any(|i| self.drawn.hidden[i]);
        if cut { Extent::Part } else { Extent::Whole }
    }

    /// The name drawn clean: white ink on black, cut to its columns.
    pub fn draw(&self) -> RgbaImage {
        let mut columns = (0..Glimpse::W).filter(|&x| self.drawn.is_inked(x));
        let first = columns.next().unwrap_or(0);
        let last = columns.next_back().unwrap_or(first);
        let (x0, x1) = (first.saturating_sub(2), (last + 3).min(Glimpse::W));
        RgbaImage::from_fn((x1 - x0) as u32, Glimpse::H as u32, |x, y| {
            let v = self.drawn.ink[y as usize * Glimpse::W + x0 + x as usize];
            Rgba([v, v, v, 255])
        })
    }
}

/// A place along a side `len` long moved by `d`, if that's still on it.
fn moved(at: usize, d: isize, len: usize) -> Option<usize> {
    at.checked_add_signed(d).filter(|&at| at < len)
}
