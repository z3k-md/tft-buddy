//! A frame's pixels wherever they are: in an image, or still in the capture's own memory, where a
//! look costs far less than a copy.

use image::{Pixel, Rgba, RgbaImage};

use crate::layout::Px;

/// A picture someone else holds, or a part of one: rows of RGBA pixels, `pitch` bytes apart.
#[derive(Clone, Copy)]
pub struct Frame<'a> {
    raw: &'a [u8],
    pitch: usize,
    width: u32,
    height: u32,
}

impl<'a> Frame<'a> {
    /// `None` when `raw` is too short for that many rows, or the rows overlap.
    pub fn new(raw: &'a [u8], pitch: usize, width: u32, height: u32) -> Option<Self> {
        let (row, rows) = (width as usize * 4, height as usize);
        let needed = pitch
            .checked_mul(rows.saturating_sub(1))?
            .checked_add(row)?;
        let fits = pitch >= row && (rows == 0 || raw.len() >= needed);
        fits.then_some(Self {
            raw,
            pitch,
            width,
            height,
        })
    }

    pub fn width(&self) -> u32 {
        self.width
    }

    pub fn height(&self) -> u32 {
        self.height
    }

    pub fn dimensions(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    /// The pixels of row `y`, which must be inside.
    #[inline]
    pub fn row(&self, y: u32) -> &'a [[u8; 4]] {
        let at = y as usize * self.pitch;
        self.raw[at..at + self.width as usize * 4].as_chunks().0
    }

    /// A pixel, which must be inside.
    #[inline]
    pub fn get_pixel(&self, x: u32, y: u32) -> &'a Rgba<u8> {
        assert!(x < self.width, "a pixel past the row's end");
        let at = y as usize * self.pitch + x as usize * 4;
        Rgba::from_slice(&self.raw[at..at + 4])
    }

    /// Part of it, clipped to it.
    pub fn part(&self, r: Px) -> Frame<'a> {
        let (x, y) = (r.x.min(self.width), r.y.min(self.height));
        let (width, height) = (r.w.min(self.width - x), r.h.min(self.height - y));
        if width == 0 || height == 0 {
            return Frame {
                raw: &[],
                pitch: 0,
                width,
                height,
            };
        }
        Frame {
            raw: &self.raw[y as usize * self.pitch + x as usize * 4..],
            pitch: self.pitch,
            width,
            height,
        }
    }

    /// A copy of its own.
    pub fn to_image(&self) -> RgbaImage {
        self.to_image_in(Vec::new())
    }

    /// [`Frame::to_image`], in the memory of an image no longer needed: a large copy costs less than the
    /// memory for it.
    pub fn to_image_in(&self, room: Vec<u8>) -> RgbaImage {
        let mut raw = room;
        raw.clear();
        raw.reserve_exact(self.width as usize * 4 * self.height as usize);
        if self.width > 0 {
            for y in 0..self.height {
                raw.extend_from_slice(self.row(y).as_flattened());
            }
        }
        RgbaImage::from_raw(self.width, self.height, raw).expect("four bytes a pixel")
    }
}

impl<'a> From<&'a RgbaImage> for Frame<'a> {
    fn from(image: &'a RgbaImage) -> Self {
        let (width, height) = image.dimensions();
        Self {
            raw: image.as_raw(),
            pitch: width as usize * 4,
            width,
            height,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn px(x: u32, y: u32, w: u32, h: u32) -> Px {
        Px { x, y, w, h }
    }

    /// A 5×4 picture whose pixels say where they are, alone and in rows with room between.
    fn picture() -> (RgbaImage, Vec<u8>, usize) {
        let image = RgbaImage::from_fn(5, 4, |x, y| Rgba([x as u8, y as u8, 7, 255]));
        let pitch = 32;
        let mut raw = vec![99; pitch * 4];
        for (row, from) in raw.chunks_mut(pitch).zip(image.as_raw().chunks(20)) {
            row[..20].copy_from_slice(from);
        }
        (image, raw, pitch)
    }

    #[test]
    fn padded_rows_show_the_same_picture() {
        let (image, raw, pitch) = picture();
        let padded = Frame::new(&raw, pitch, 5, 4).unwrap();
        assert_eq!(padded.to_image(), image);
        assert_eq!(Frame::from(&image).to_image(), image);
        assert_eq!(padded.get_pixel(4, 3), image.get_pixel(4, 3));
        assert_eq!(padded.row(2)[1], [1, 2, 7, 255]);
        // The last row may end without its padding; it may not be short.
        assert!(Frame::new(&raw[..pitch * 3 + 20], pitch, 5, 4).is_some());
        assert!(Frame::new(&raw[..pitch * 3 + 19], pitch, 5, 4).is_none());
        assert!(Frame::new(&raw, 16, 5, 4).is_none());
    }

    #[test]
    fn a_part_is_clipped_to_the_picture() {
        let (image, raw, pitch) = picture();
        let frame = Frame::new(&raw, pitch, 5, 4).unwrap();
        let part = frame.part(px(3, 1, 9, 9));
        assert_eq!(part.dimensions(), (2, 3));
        assert_eq!(part.get_pixel(0, 0), image.get_pixel(3, 1));
        assert_eq!(
            part.part(px(1, 1, 1, 1)).get_pixel(0, 0),
            image.get_pixel(4, 2)
        );
        for outside in [px(5, 0, 2, 2), px(0, 4, 2, 2), px(1, 1, 0, 2)] {
            assert!(frame.part(outside).to_image().is_empty());
        }
        let none = Frame::new(&[], 0, 0, 0).unwrap();
        assert!(none.part(px(0, 0, 3, 3)).to_image().is_empty());
    }
}
