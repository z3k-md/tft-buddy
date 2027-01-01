//! The rows of a frame the shop is on.

use std::ops::Range;

use image::RgbaImage;

use crate::frame::Frame;
use crate::layout::{Px, Screen};
use crate::light::{level, luma};
use crate::wide;

/// Part of a frame: rows `top..top + img.height()` of a frame `height` tall, addressed in the
/// whole frame's coordinates. Pixels outside the band read as black.
#[derive(Clone, Copy)]
pub struct Band<'a> {
    img: Frame<'a>,
    top: u32,
    height: u32,
}

impl<'a> Band<'a> {
    /// `None` when it's empty or runs past the frame's bottom.
    pub fn new(img: Frame<'a>, top: u32, height: u32) -> Option<Self> {
        let bottom = top.checked_add(img.height())?;
        let fits = img.width() > 0 && img.height() > 0 && bottom <= height;
        fits.then_some(Self { img, top, height })
    }

    /// The whole frame's geometry.
    pub fn screen(&self) -> Screen {
        Screen::new(self.img.width(), self.height)
    }

    /// The pixels of a run of a row that are in the band: those past it, right of them, read as
    /// black.
    fn row(&self, columns: &Range<u32>, y: u32) -> &[[u8; 4]] {
        match y.checked_sub(self.top) {
            Some(y) if y < self.img.height() => {
                let row = self.img.row(y);
                let at = |x: u32| (x as usize).min(row.len());
                &row[at(columns.start)..at(columns.end)]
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

    /// The luma, to a whole level, of every `step`th pixel each way of an area, row by row.
    pub fn levels(&self, Px { x, y, w, h }: Px, step: usize) -> Vec<u8> {
        let mut levels = Vec::with_capacity((w * h) as usize);
        for y in (y..y + h).step_by(step) {
            self.lumas(x..x + w, y, step, |l| levels.push(level(l)));
        }
        levels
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
        (w >= 4 && h >= 4).then(|| self.img.part(Px { x: r.x, y, w, h }).to_image())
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
