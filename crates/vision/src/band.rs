//! The rows of a frame the shop is on, and their brightness.

use std::ops::Range;

use image::RgbaImage;

use crate::layout::Px;
use crate::wide;

/// Part of a frame: rows `top..top + img.height()` of a frame `height` tall, addressed in the
/// whole frame's coordinates. Pixels outside the band read as black.
#[derive(Clone, Copy)]
pub struct Band<'a> {
    pub img: &'a RgbaImage,
    pub top: u32,
    pub height: u32,
}

impl Band<'_> {
    pub fn width(&self) -> u32 {
        self.img.width()
    }

    /// The pixels of a run of a row that are in the band: those past it, right of them, read as
    /// black.
    fn row(&self, columns: &Range<u32>, y: u32) -> &[[u8; 4]] {
        let width = self.img.width();
        match y.checked_sub(self.top) {
            Some(y) if y < self.img.height() => {
                let at = |x: u32| (y as usize * width as usize + x.min(width) as usize) * 4;
                let row = &self.img.as_raw()[at(columns.start)..at(columns.end)];
                row.as_chunks::<4>().0
            }
            _ => &[],
        }
    }

    /// Hands `each` the luma of every `step`th pixel of a row, left to right.
    pub fn lumas(&self, columns: Range<u32>, y: u32, step: usize, mut each: impl FnMut(f32)) {
        let row = self.row(&columns, y);
        row.iter().step_by(step).for_each(|p| each(luma(p)));
        for _ in row.len().div_ceil(step)..columns.len().div_ceil(step) {
            each(0.0);
        }
    }

    /// Adds the lumas of a run of a row to `out`, left to right.
    pub fn push_lumas(&self, columns: Range<u32>, y: u32, out: &mut Vec<f32>) {
        let start = out.len();
        out.resize(start + columns.len(), 0.0);
        set_lumas(&mut out[start..], self.row(&columns, y));
    }

    /// The frame's pixels in `r`, clipped at the band's bottom and right edge; `None` when it
    /// starts above the band, or too little is left to hold any text.
    pub fn crop_to_read(&self, r: Px) -> Option<RgbaImage> {
        let y = r.y.checked_sub(self.top)?;
        let w = r.w.min(self.img.width().saturating_sub(r.x));
        let h = r.h.min(self.img.height().saturating_sub(y));
        (w >= 4 && h >= 4).then(|| image::imageops::crop_imm(self.img, r.x, y, w, h).to_image())
    }
}

wide! {
    /// Puts each pixel's luma in `out`, which is at least as long.
    fn set_lumas(out: &mut [f32], pixels: &[[u8; 4]]) {
        for (out, p) in out.iter_mut().zip(pixels) {
            *out = luma(p);
        }
    }
}

#[inline(always)]
pub fn luma(p: &[u8; 4]) -> f32 {
    0.299 * p[0] as f32 + 0.587 * p[1] as f32 + 0.114 * p[2] as f32
}
