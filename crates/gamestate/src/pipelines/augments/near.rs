//! How well an icon's pictures fit a cell from every place around where it should be, as the strip
//! may sit a few pixels off.

use buddy_vision::wide;
use image::RgbaImage;

use crate::augments::SIDE;
use crate::correlation::{FLAT, Picture};
use crate::pixel::luma;

/// How far from its place a picture is looked for, pixels, and how many places that is across.
const REACH: u32 = 3;
const ACROSS: usize = 2 * REACH as usize + 1;
/// One number for each picture of a [`Row`], and one to spare: the compiler works on four at a
/// time. A strip takes 1 ms to read so, and 2.5 with each picture made and compared alone.
const LANES: usize = ACROSS + 1;
type Across = [f32; LANES];

/// The best likeness to each of `pictures` of what's in `image` with its corner about `(x, y)`.
/// `None` when that goes over the image's edge.
pub fn best(image: &RgbaImage, x: u32, y: u32, pictures: &[&Picture]) -> Option<Vec<f32>> {
    let (left, top) = (x.checked_sub(REACH)?, y.checked_sub(REACH)?);
    let (right, bottom) = (x + REACH + SIDE, y + REACH + SIDE);
    if right > image.width() || bottom > image.height() {
        return None;
    }
    let mut best = vec![f32::MIN; pictures.len()];
    for y in top..=y + REACH {
        raise_row(image, left, y, &mut best, pictures);
    }
    Some(best)
}

wide! {
    /// Raises each of `best` to the best likeness to its one of `pictures` of the [`Row`] at
    /// `(x, y)`.
    fn raise_row(image: &RgbaImage, x: u32, y: u32, best: &mut [f32], pictures: &[&Picture]) {
        let row = Row::at(image, x, y);
        for (best, pictures) in best.chunks_mut(4).zip(pictures.chunks(4)) {
            row.raise(best, pictures);
        }
    }
}

/// The pictures in an image with their corners at a pixel and the [`ACROSS`] - 1 right of it, each
/// pixel of theirs side by side: made together, as [`Picture::new`] makes one.
struct Row {
    pixels: Vec<Across>,
    /// Their lengths before they were scaled: one too short is no picture.
    length: Across,
}

impl Row {
    #[inline(always)]
    fn at(image: &RgbaImage, x: u32, y: u32) -> Self {
        let side = SIDE as usize;
        // The last lane isn't a picture: it only fills up a register, and may be off the image.
        let wide = side + ACROSS;
        let mut lumas = Vec::with_capacity(side * wide);
        for y in y..y + SIDE {
            lumas.extend((x..x + wide as u32 - 1).map(|x| luma(image.get_pixel(x, y))));
            lumas.push(0.0);
        }
        let rows = lumas.chunks_exact(wide);
        let mut pixels: Vec<Across> = rows
            .flat_map(|row| row.array_windows::<LANES>().take(side).copied())
            .collect();
        let mut mean = Across::default();
        for p in &pixels {
            (0..LANES).for_each(|i| mean[i] += p[i]);
        }
        mean = mean.map(|sum| sum / pixels.len() as f32);
        let mut length = Across::default();
        for p in &mut pixels {
            for i in 0..LANES {
                p[i] -= mean[i];
                length[i] += p[i] * p[i];
            }
        }
        length = length.map(f32::sqrt);
        for p in &mut pixels {
            (0..LANES).for_each(|i| p[i] /= length[i]);
        }
        Self { pixels, length }
    }

    /// Raises each of `best` to the best likeness of these pictures to its one of `pictures`, up to
    /// four of them.
    #[inline(always)]
    fn raise(&self, best: &mut [f32], pictures: &[&Picture]) {
        let mut like = [Across::default(); 4];
        let picture = |k: usize| &pictures[k.min(pictures.len() - 1)].pixels()[..self.pixels.len()];
        let (a, b, c, d) = (picture(0), picture(1), picture(2), picture(3));
        for (n, p) in self.pixels.iter().enumerate() {
            for (like, v) in like.iter_mut().zip([a[n], b[n], c[n], d[n]]) {
                (0..LANES).for_each(|i| like[i] += p[i] * v);
            }
        }
        for (best, like) in best.iter_mut().zip(like) {
            let pictures = like.iter().zip(&self.length).take(ACROSS);
            let likes = pictures.filter(|(_, length)| **length > FLAT);
            *best = likes.fold(*best, |best, (like, _)| best.max(*like));
        }
    }
}
