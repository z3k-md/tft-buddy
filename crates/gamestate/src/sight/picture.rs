//! The picture sight looks at: what is under a unit's health bar, at the network's size.

use image::RgbImage;

use super::layers::add;
use super::{ABOVE, BELOW_BAR, CELL, EDGE, PORTRAIT, SIDE, USUAL_SIZE};
use crate::cut::Cut;
use crate::layout::Px;

/// How far apart black and white are to the network.
const CONTRAST: f32 = 4.0;

/// The cells a side that [`coarse`] takes the mean of.
const COARSE: usize = 10;

/// The picture the network takes of the unit under a bar: [`SIDE`] cells a side, red, green and
/// blue, each the mean of the frame's pixels under it, from -2 to 2. Black where the cut ends. Its cells
/// are as large as the unit is, `size` percent, so that it looks its usual size.
pub(super) fn picture(cut: &Cut, bar: Px, size: u16) -> Vec<f32> {
    let cells = cells(cut, bar, size, 0, 0);
    cells.into_iter().map(scaled).collect()
}

/// A cell's colour as the network takes it, from one between 0 and 1.
pub(super) fn scaled(v: f32) -> f32 {
    (v - 0.5) * CONTRAST
}

/// The picture the network takes, out of a saved [`portrait`].
pub(super) fn inside(portrait: &RgbImage) -> Vec<f32> {
    let side = SIDE as u32;
    let inside = image::imageops::crop_imm(portrait, EDGE as u32, ABOVE as u32, side, side);
    let bytes = inside.to_image().into_raw();
    let cells = bytes.iter().map(|v| f32::from(*v) / 255.0);
    cells.map(scaled).collect()
}

/// The same picture as it's saved, with [`EDGE`] more cells on every side: more above, fewer below.
pub fn portrait(cut: &Cut, bar: Px, size: u16) -> RgbImage {
    let cells = cells(cut, bar, size, EDGE, ABOVE);
    let bytes = cells.iter().map(|v| (v * 255.0).round() as u8).collect();
    RgbImage::from_raw(PORTRAIT, PORTRAIT, bytes).expect("three bytes a cell")
}

/// [`SIDE`] cells and `edge` more on either side, `above` of those over it, from 0 to 1.
fn cells(cut: &Cut, bar: Px, size: u16, edge: usize, above: usize) -> Vec<f32> {
    let s = cut.screen().scale * (f32::from(size) / f32::from(USUAL_SIZE));
    let img = &cut.image;
    let side = SIDE + 2 * edge;
    let margin = edge as f32 * CELL * s;
    let x0 = bar.x as f32 + (bar.w / 2) as f32
        - cut.meta.x as f32
        - SIDE as f32 * CELL / 2.0 * s
        - margin;
    let y0 = bar.y as f32 - cut.meta.y as f32 + BELOW_BAR * s - above as f32 * CELL * s;
    // Each cell's pixels along one side: from, to.
    let spans = |start: f32| -> Vec<(i32, i32)> {
        let at = |i: usize| (start + i as f32 * CELL * s).round() as i32;
        (0..side)
            .map(|i| (at(i), at(i + 1).max(at(i) + 1)))
            .collect()
    };
    let (columns, rows) = (spans(x0), spans(y0));
    let (w, h) = (img.width() as i32, img.height() as i32);
    let raw = img.as_raw();
    let mut out = Vec::with_capacity(side * side * 3);
    for &(top, bottom) in &rows {
        for &(left, right) in &columns {
            let mut sum = [0u32; 3];
            for y in top.max(0)..bottom.min(h) {
                for x in left.max(0)..right.min(w) {
                    let at = ((y * w + x) * 4) as usize;
                    for (sum, &v) in sum.iter_mut().zip(&raw[at..at + 3]) {
                        *sum += u32::from(v);
                    }
                }
            }
            let of = ((bottom - top) * (right - left)) as f32 * 255.0;
            out.extend(sum.map(|v| v as f32 / of));
        }
    }
    out
}

/// The means of a picture's colours over [`COARSE`] cells a side.
pub(super) fn coarse(picture: &[f32]) -> Vec<f32> {
    let across = SIDE / COARSE;
    let mut sums = vec![0.0; across * across * 3];
    for (i, colour) in picture.as_chunks::<3>().0.iter().enumerate() {
        let at = i / SIDE / COARSE * across + i % SIDE / COARSE;
        add(&mut sums[at * 3..at * 3 + 3], colour);
    }
    let cells = (COARSE * COARSE) as f32;
    sums.iter().map(|sum| sum / cells).collect()
}

/// How far apart two coarse pictures are on average, of 255.
pub(super) fn apart(a: &[f32], b: &[f32]) -> f32 {
    let sum: f32 = a.iter().zip(b).map(|(a, b)| (a - b).abs()).sum();
    sum / a.len() as f32 / CONTRAST * 255.0
}
