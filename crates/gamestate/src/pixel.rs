//! Measures of a pixel, and of a crop's spread of them, that the pipelines tell ink from
//! background by. The three lumas differ in their arithmetic, and each pipeline was tuned with
//! the one it uses, so they stay apart.

use buddy_vision::Frame;
use image::{Rgba, RgbaImage};

/// `f32::round`, for the hot loops: that is a call on the CPUs we build for. Right for anything
/// that fits an `i32`.
pub fn round(v: f32) -> f32 {
    let whole = v as i32 as f32;
    match v - whole {
        past if past >= 0.5 => whole + 1.0,
        past if past <= -0.5 => whole - 1.0,
        _ => whole,
    }
}

/// `f32::floor`, likewise.
fn floor(v: f32) -> f32 {
    let whole = v as i32 as f32;
    if whole > v { whole - 1.0 } else { whole }
}

/// The pixel nearest a point, if it's inside the image.
pub fn at<'a>(image: impl Into<Frame<'a>>, x: f32, y: f32) -> Option<&'a Rgba<u8>> {
    let image = image.into();
    let (w, h) = image.dimensions();
    let (x, y) = (round(x), round(y));
    let inside = x >= 0.0 && y >= 0.0 && x < w as f32 && y < h as f32;
    inside.then(|| image.get_pixel(x as u32, y as u32))
}

/// The brightness (0 to 1) at a point of the image, between its pixels; a mean over the `u`
/// pixels around it when the image is drawn larger than a pixel to the unit. `None` when it's
/// hidden or off the image.
pub fn sample(
    image: &RgbaImage,
    x: f32,
    y: f32,
    u: f32,
    hidden: &impl Fn(u32, u32) -> bool,
) -> Option<f32> {
    let light = |x: f32, y: f32| {
        if x < 0.0 || y < 0.0 || x >= image.width() as f32 || y >= image.height() as f32 {
            return None;
        }
        let (x, y) = (x as u32, y as u32);
        (!hidden(x, y)).then(|| luma_fast(image.get_pixel(x, y)) as f32)
    };
    if u > 1.25 {
        let q = u / 4.0;
        let mut sum = 0.0;
        for (dx, dy) in [(-q, -q), (q, -q), (-q, q), (q, q)] {
            sum += light(round(x + dx), round(y + dy))?;
        }
        return Some(sum / (4.0 * 255.0));
    }
    let (x0, y0) = (floor(x), floor(y));
    let (tx, ty) = (x - x0, y - y0);
    if tx == 0.0 && ty == 0.0 {
        // Right on a pixel, as nearly every point is at 1440 pixels tall.
        return light(x, y).map(|v| v / 255.0);
    }
    // The four pixels around it, each by its nearness.
    let mut sum = 0.0;
    for (dx, dy, k) in [
        (0.0, 0.0, (1.0 - tx) * (1.0 - ty)),
        (1.0, 0.0, tx * (1.0 - ty)),
        (0.0, 1.0, (1.0 - tx) * ty),
        (1.0, 1.0, tx * ty),
    ] {
        if k >= 1e-3 {
            sum += k * light(x0 + dx, y0 + dy)?;
        }
    }
    Some(sum / 255.0)
}

/// Rec. 601 luma in floating point: 0.299 R + 0.587 G + 0.114 B.
pub fn luma(p: &Rgba<u8>) -> f32 {
    0.299 * p[0] as f32 + 0.587 * p[1] as f32 + 0.114 * p[2] as f32
}

/// Rec. 601 luma in integers, rounded down: (299 R + 587 G + 114 B) / 1000.
pub fn luma_int(p: &Rgba<u8>) -> u32 {
    (p[0] as u32 * 299 + p[1] as u32 * 587 + p[2] as u32 * 114) / 1000
}

/// Rec. 601 luma in 256ths, quick and rounded down: (77 R + 150 G + 29 B) >> 8.
pub fn luma_fast(p: &Rgba<u8>) -> u32 {
    (p[0] as u32 * 77 + p[1] as u32 * 150 + p[2] as u32 * 29) >> 8
}

/// The brightest channel: how bright a pixel is whatever its colour.
pub fn brightest(p: &Rgba<u8>) -> u8 {
    p[0].max(p[1]).max(p[2])
}

/// The darkest channel: how white a pixel is. Coloured art is low however bright it is.
pub fn darkest(p: &Rgba<u8>) -> u8 {
    p[0].min(p[1]).min(p[2])
}

/// How far a pixel's channels spread (brightest − darkest): 0 for grey.
pub fn chroma(p: &Rgba<u8>) -> u8 {
    brightest(p) - darkest(p)
}

/// The gold of the game's rims and edges (156, 121, 49), down to `least_red` where it's in shade.
pub fn is_gold(p: &Rgba<u8>, least_red: i32) -> bool {
    let [r, g, b, _] = p.0.map(i32::from);
    r >= least_red && r >= g && g >= b && (r - b) * 2 >= r
}

/// A crop's values sorted, to take its background level (the median: ink is the lesser part of
/// a crop) and its ink's level (at or near the top) from.
pub struct Levels<T>(Vec<T>);

impl<T: Ord + Copy> Levels<T> {
    /// `None` when there are no values.
    pub fn new(values: impl IntoIterator<Item = T>) -> Option<Self> {
        let mut v: Vec<T> = values.into_iter().collect();
        v.sort_unstable();
        (!v.is_empty()).then_some(Self(v))
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// The value at the middle index, `len / 2`.
    pub fn median(&self) -> T {
        self.0[self.0.len() / 2]
    }

    pub fn max(&self) -> T {
        self.0[self.0.len() - 1]
    }

    /// The `n`th value from the bottom, from 0.
    pub fn from_bottom(&self, n: usize) -> T {
        self.0[n]
    }

    /// The `n`th value from the top, from 0: a top that a few stray pixels can't set.
    pub fn from_top(&self, n: usize) -> T {
        self.0[self.0.len() - 1 - n]
    }
}

/// A contrast stretch: `lo` goes to 0 and `hi` to 1, with a span of at least 1 so a flat crop
/// doesn't divide by nothing.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Stretch {
    lo: f32,
    span: f32,
}

impl Stretch {
    pub fn new(lo: f32, hi: f32) -> Self {
        Self {
            lo,
            span: (hi - lo).max(1.0),
        }
    }

    /// `v` stretched, clamped to 0..=1.
    pub fn unit(&self, v: f32) -> f32 {
        ((v - self.lo) / self.span).clamp(0.0, 1.0)
    }

    /// `v` stretched to a channel's 0..=255, rounded down.
    pub fn channel(&self, v: f32) -> u8 {
        (self.unit(v) * 255.0) as u8
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn channels_measure_brightness_whiteness_and_colour() {
        let p = Rgba([200, 120, 40, 255]);
        assert_eq!((brightest(&p), darkest(&p), chroma(&p)), (200, 40, 160));
        let white = Rgba([255, 255, 255, 255]);
        assert_eq!((luma_int(&white), luma_fast(&white)), (255, 255));
        assert!((luma(&white) - 255.0).abs() < 0.01);
    }

    #[test]
    fn a_point_is_its_nearest_pixel_or_none_past_an_edge() {
        let img = RgbaImage::from_fn(3, 2, |x, y| Rgba([x as u8, y as u8, 0, 255]));
        let seen = |x, y| at(&img, x, y).map(|p| (p[0], p[1]));
        assert_eq!(seen(1.4, 0.6), Some((1, 1)));
        assert_eq!(seen(-0.4, 1.4), Some((0, 1)));
        for (x, y) in [(-0.6, 0.0), (0.0, -0.6), (2.6, 0.0), (0.0, 1.6)] {
            assert_eq!(seen(x, y), None, "{x}, {y}");
        }
    }

    #[test]
    fn gold_is_warm_and_no_darker_than_asked() {
        let gold = Rgba([156, 121, 49, 255]);
        assert!(is_gold(&gold, 156) && !is_gold(&gold, 157));
        for not in [
            [200, 200, 200],
            [150, 160, 40],
            [150, 60, 70],
            [150, 140, 80],
        ] {
            let [r, g, b] = not;
            assert!(!is_gold(&Rgba([r, g, b, 255]), 36), "{not:?}");
        }
    }

    #[test]
    fn levels_take_ranks_from_either_end() {
        let l = Levels::new([5u8, 1, 4, 2, 3, 9]).unwrap();
        assert_eq!(
            (l.median(), l.max(), l.from_bottom(1), l.from_top(1)),
            (4, 9, 2, 5)
        );
        assert!(Levels::<u8>::new([]).is_none());
    }

    #[test]
    fn a_stretch_clamps_and_never_divides_by_nothing() {
        let s = Stretch::new(20.0, 60.0);
        assert_eq!((s.unit(10.0), s.unit(40.0), s.unit(90.0)), (0.0, 0.5, 1.0));
        assert_eq!(s.channel(60.0), 255);
        assert_eq!(Stretch::new(50.0, 50.0).unit(51.0), 1.0);
    }
}
