//! The trait list's text in a box of the cut, told from what's behind it.

use image::RgbaImage;

use crate::mask::{Component, Connect, components};
use crate::pixel::{Levels, Stretch, darkest};

/// The least that ink stands out from what's behind it, in levels of its darkest channel.
const MIN_CONTRAST: f32 = 40.0;

/// How much of each pixel is ink, 0 to 1.
pub struct Ink {
    pub w: i32,
    pub h: i32,
    v: Vec<f32>,
}

impl Ink {
    /// `None` when nothing in the box stands out.
    pub fn of(image: &RgbaImage, x: (i32, i32), y: (i32, i32)) -> Option<Self> {
        Self::by_first(image, x, y, usize::MAX)
    }

    /// The same, with what's ink and what isn't told by the box's first columns alone.
    pub fn by_first(
        image: &RgbaImage,
        (x0, x1): (i32, i32),
        (y0, y1): (i32, i32),
        columns: usize,
    ) -> Option<Self> {
        let (x1, y1) = (x1.min(image.width() as i32), y1.min(image.height() as i32));
        if x0 < 0 || y0 < 0 || x0 >= x1 || y0 >= y1 {
            return None;
        }
        let (w, h) = (x1 - x0, y1 - y0);
        let at = |x: i32, y: i32| darkest(image.get_pixel(x as u32, y as u32));
        let raw: Vec<u8> = (y0..y1)
            .flat_map(|y| (x0..x1).map(move |x| at(x, y)))
            .collect();
        let first = raw.chunks(w as usize).flat_map(|r| r.iter().take(columns));
        let levels = Levels::new(first.copied())?;
        let lo = f32::from(levels.median());
        // The brightest few pixels: a digit's strokes are few, too.
        let hi = f32::from(levels.from_top(levels.len() / 60));
        let ink = Stretch::new(lo, hi);
        (hi - lo >= MIN_CONTRAST).then(|| Ink {
            w,
            h,
            v: raw.iter().map(|&v| ink.unit(f32::from(v))).collect(),
        })
    }

    /// None of it is past the box's edges.
    pub fn at(&self, x: i32, y: i32) -> f32 {
        if x < 0 || y < 0 || x >= self.w || y >= self.h {
            return 0.0;
        }
        self.v[(y * self.w + x) as usize]
    }

    pub fn column(&self, x: i32) -> impl Iterator<Item = f32> {
        (0..self.h).map(move |y| self.at(x, y))
    }

    /// Its connected parts, left to right.
    pub fn blobs(&self) -> Vec<Component> {
        let is_ink = |i: usize| self.v[i] > 0.5;
        let mut blobs = components(self.w as u32, self.h as u32, Connect::Eight, is_ink);
        blobs.sort_by_key(|b| b.x0);
        blobs
    }
}
