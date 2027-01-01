//! Frame buffers used again and again. A whole 3440×1440 frame is 20 MB, and memory that fresh
//! costs as much to touch the first time as the pixels do to copy.

use std::ops::Deref;

use crossbeam_channel::{Receiver, Sender, bounded};
use image::RgbaImage;

/// Buffers kept while no frame holds them: one frame is read while the next is copied.
const KEPT: usize = 2;

/// Rows of RGBA pixels, `pitch` bytes apart, still in the capture's own memory.
pub struct Pixels<'a> {
    pub bytes: &'a [u8],
    pub pitch: usize,
    pub width: u32,
    pub height: u32,
}

/// The buffers of the frames that were dropped.
pub(crate) struct Buffers {
    free: Receiver<Vec<u8>>,
    back: Sender<Vec<u8>>,
}

impl Buffers {
    pub fn new() -> Self {
        let (back, free) = bounded(KEPT);
        Self { free, back }
    }

    /// Mapped rows as an image, copied once: each row without the GPU's row padding.
    #[cfg_attr(not(windows), allow(dead_code))]
    pub fn unpadded(&self, from: &Pixels<'_>) -> Option<FrameImage> {
        self.copied(from, |to, row| to.extend_from_slice(row))
    }

    /// [`Buffers::unpadded`] for rows whose pixels are blue first, as a Mac has them.
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    pub fn unpadded_bgra(&self, from: &Pixels<'_>) -> Option<FrameImage> {
        self.copied(from, |to, row| {
            let pixels = row.as_chunks::<4>().0;
            to.extend(pixels.iter().flat_map(|&[b, g, r, a]| [r, g, b, a]));
        })
    }

    fn copied(&self, from: &Pixels<'_>, copy: impl Fn(&mut Vec<u8>, &[u8])) -> Option<FrameImage> {
        let &Pixels {
            bytes,
            pitch,
            width,
            height,
        } = from;
        let (row, rows) = (width as usize * 4, height as usize);
        if pitch < row || bytes.len() < pitch * rows.saturating_sub(1) + row {
            return None;
        }
        let mut pixels = self.free.try_recv().unwrap_or_default();
        pixels.clear();
        pixels.reserve_exact(row * rows);
        if pitch == row {
            copy(&mut pixels, &bytes[..row * rows]);
        } else {
            for y in 0..rows {
                copy(&mut pixels, &bytes[y * pitch..y * pitch + row]);
            }
        }
        Some(FrameImage {
            image: RgbaImage::from_raw(width, height, pixels)?,
            back: Some(self.back.clone()),
        })
    }
}

/// A frame's pixels, whose buffer goes back to its capture when it's dropped.
#[derive(Debug)]
pub struct FrameImage {
    image: RgbaImage,
    back: Option<Sender<Vec<u8>>>,
}

impl Deref for FrameImage {
    type Target = RgbaImage;

    fn deref(&self) -> &RgbaImage {
        &self.image
    }
}

impl From<RgbaImage> for FrameImage {
    fn from(image: RgbaImage) -> Self {
        Self { image, back: None }
    }
}

impl Drop for FrameImage {
    fn drop(&mut self) {
        if let Some(back) = self.back.take() {
            // Enough are kept already, or the capture is over: this one is freed.
            let _ = back.try_send(std::mem::take(&mut self.image).into_raw());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows(bytes: &[u8], width: u32, height: u32, pitch: usize) -> Pixels<'_> {
        Pixels {
            bytes,
            pitch,
            width,
            height,
        }
    }

    #[test]
    fn padded_rows_are_copied_without_their_padding() {
        let buffers = Buffers::new();
        // 2×2 pixels, rows padded to 12 bytes.
        let raw: Vec<u8> = (0..24).collect();
        let img = buffers.unpadded(&rows(&raw, 2, 2, 12)).unwrap();
        assert_eq!(
            img.as_raw(),
            &[0, 1, 2, 3, 4, 5, 6, 7, 12, 13, 14, 15, 16, 17, 18, 19]
        );
        let tight = buffers.unpadded(&rows(&raw[..16], 2, 2, 8)).unwrap();
        assert_eq!(tight.as_raw().len(), 16);
        assert!(buffers.unpadded(&rows(&raw[..10], 2, 2, 8)).is_none());
    }

    #[test]
    fn blue_first_rows_come_out_red_first() {
        let buffers = Buffers::new();
        let raw = [
            1, 2, 3, 4, 5, 6, 7, 8, 0, 0, 0, 0, 9, 10, 11, 12, 13, 14, 15, 16,
        ];
        let img = buffers.unpadded_bgra(&rows(&raw, 2, 2, 12)).unwrap();
        assert_eq!(
            img.as_raw(),
            &[3, 2, 1, 4, 7, 6, 5, 8, 11, 10, 9, 12, 15, 14, 13, 16]
        );
    }

    #[test]
    fn a_dropped_frames_buffer_holds_the_next_one_whatever_its_size() {
        let buffers = Buffers::new();
        let first = buffers.unpadded(&rows(&[1; 64], 4, 4, 16)).unwrap();
        let at = first.as_raw().as_ptr();
        drop(first);
        let smaller = buffers.unpadded(&rows(&[2; 16], 2, 2, 8)).unwrap();
        assert_eq!(smaller.as_raw().as_ptr(), at);
        assert_eq!(smaller.as_raw(), &[2; 16]);
        // Still held, so the next gets one of its own.
        let next = buffers.unpadded(&rows(&[3; 64], 4, 4, 16)).unwrap();
        assert_ne!(next.as_raw().as_ptr(), at);
        assert_eq!(next.as_raw(), &[3; 64]);
        drop(buffers);
        assert_eq!(smaller.as_raw(), &[2; 16]);
    }
}
