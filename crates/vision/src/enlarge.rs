//! What [`prepare`](crate::ocr::prepare) does to a crop, in one pass: `image`'s Catmull-Rom
//! resize, its grayscale and its inverted colours, to the bit. Its own resize goes a channel and a
//! bounds check at a time, and most of a changed region's read was spent in it.

use image::RgbaImage;

use crate::wide;
#[cfg(test)]
use image::imageops;

/// How far the kernel reaches, in source pixels when enlarging.
const SUPPORT: f32 = 2.0;

/// One output row's or column's share of each source one from `from` on.
struct Taps {
    from: usize,
    weights: Vec<f32>,
}

/// The crop resized to `width`×`height`, gray and inverted.
pub fn inverted_gray(crop: &RgbaImage, width: u32, height: u32) -> RgbaImage {
    if crop.width() == 0 || crop.height() == 0 {
        // Nothing to sample is black, so white once inverted.
        return RgbaImage::from_pixel(width, height, image::Rgba([255; 4]));
    }
    let mut out = RgbaImage::new(width, height);
    if crop.dimensions() == (width, height) {
        let pixels = crop.as_raw().as_chunks::<4>().0;
        for (out, p) in out.as_chunks_mut::<4>().0.iter_mut().zip(pixels) {
            *out = shade([p[0], p[1], p[2]]);
        }
    } else {
        resize(crop, &mut out);
    }
    out
}

wide! {
    fn resize(crop: &RgbaImage, out: &mut RgbaImage) {
        let (width, height) = out.dimensions();
        let stride = crop.width() as usize * 4;
        let source: Vec<f32> = crop.as_raw().iter().map(|&v| f32::from(v)).collect();
        let columns = taps(crop.width(), width);
        let mut row = vec![0.0f32; stride];
        let lines = out.chunks_exact_mut(width as usize * 4);
        for (out, t) in lines.zip(taps(crop.height(), height)) {
            row.fill(0.0);
            for (w, line) in t.weights.iter().zip(source[t.from * stride..].chunks(stride)) {
                for (sum, v) in row.iter_mut().zip(line) {
                    *sum += v * w;
                }
            }
            let pixels = row.as_chunks::<4>().0;
            for (out, t) in out.as_chunks_mut::<4>().0.iter_mut().zip(&columns) {
                let mut sum = [0.0f32; 4];
                for (w, p) in t.weights.iter().zip(&pixels[t.from..]) {
                    for (sum, v) in sum.iter_mut().zip(p) {
                        *sum += v * w;
                    }
                }
                let [r, g, b, _] = sum.map(level);
                *out = shade([r, g, b]);
            }
        }
    }
}

/// `image`'s sampling: which source pixels each output pixel is made of along one side.
fn taps(from: u32, to: u32) -> Vec<Taps> {
    let ratio = from as f32 / to as f32;
    let scale = ratio.max(1.0);
    let reach = SUPPORT * scale;
    (0..to)
        .map(|i| {
            let middle = (i as f32 + 0.5) * ratio;
            let left = ((middle - reach).floor() as i64).clamp(0, i64::from(from) - 1);
            let right = ((middle + reach).ceil() as i64).clamp(left + 1, i64::from(from));
            let middle = middle - 0.5;
            let mut weights: Vec<f32> = (left..right)
                .map(|x| catmull_rom((x as f32 - middle) / scale))
                .collect();
            let sum = weights.iter().fold(0.0, |sum, w| sum + w);
            weights.iter_mut().for_each(|w| *w /= sum);
            Taps {
                from: left as usize,
                weights,
            }
        })
        .collect()
}

/// `image`'s cubic with B = 0 and C = 0.5, term by term as it's worked out there.
fn catmull_rom(x: f32) -> f32 {
    let a = x.abs();
    let k = if a < 1.0 {
        9.0 * a.powi(3) + -15.0 * a.powi(2) + 6.0
    } else if a < 2.0 {
        -3.0 * a.powi(3) + 15.0 * a.powi(2) + -24.0 * a + 12.0
    } else {
        0.0
    };
    k / 6.0
}

/// A channel's value or a luma rounded to a whole level, halves up, as `f32::round` does it: that
/// is a call on the CPUs we build for, and this is a few plain instructions.
#[inline(always)]
pub fn level(v: f32) -> u8 {
    // Past this a float has no room for a fraction: adding it rounds, halves to the even level,
    // and leaves the level in the lowest bits.
    const WHOLE: f32 = 8_388_608.0;
    let v = v.clamp(0.0, 255.0);
    let sum = v + WHOLE;
    let halfway_down = v - (sum - WHOLE) >= 0.5;
    (sum.to_bits() as u8).wrapping_add(u8::from(halfway_down))
}

/// A pixel's luma as `image` weighs it, inverted.
#[inline(always)]
fn shade([r, g, b]: [u8; 3]) -> [u8; 4] {
    let weigh = |v: u8, by: u32| u32::from(v).wrapping_mul(by);
    let sum = weigh(r, 2126).wrapping_add(weigh(g, 7152));
    let v = !((sum.wrapping_add(weigh(b, 722)) / 10_000) as u8);
    [v, v, v, 255]
}

/// The same by `image` itself.
#[cfg(test)]
fn by_image(crop: &RgbaImage, width: u32, height: u32) -> RgbaImage {
    let resized = imageops::resize(crop, width, height, imageops::FilterType::CatmullRom);
    let mut gray = imageops::grayscale(&resized);
    imageops::invert(&mut gray);
    image::DynamicImage::ImageLuma8(gray).into_rgba8()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Noise and hard edges, so that sums run past both ends of a channel.
    fn noise(w: u32, h: u32) -> RgbaImage {
        let mut seed = 0x9e37_79b9u32 ^ (w << 16 | h);
        RgbaImage::from_fn(w, h, |x, _| {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            let [a, b, c, d] = seed.to_le_bytes();
            if x / 5 % 3 == 0 {
                image::Rgba([a, b, c, d])
            } else {
                image::Rgba([a, b, c, d].map(|v| if v < 128 { 0 } else { 255 }))
            }
        })
    }

    #[test]
    fn it_comes_out_as_image_does_it_whatever_the_size() {
        let sizes = [(1, 1), (2, 7), (5, 1), (33, 12), (84, 30), (161, 47)];
        let scales = [0.3, 0.75, 1.0, 1.1, 1.5, 2.0, 2.5, 3.0, 3.5, 4.0, 5.3];
        for (w, h) in sizes {
            let crop = noise(w, h);
            for scale in scales {
                let to = |v: u32| (v as f32 * scale).round().max(1.0) as u32;
                let (to_w, to_h) = (to(w), to(h));
                assert!(
                    inverted_gray(&crop, to_w, to_h) == by_image(&crop, to_w, to_h),
                    "{w}x{h} to {to_w}x{to_h}"
                );
            }
        }
    }

    #[test]
    fn a_level_is_the_nearest_whole_one() {
        for eighths in 0..=255 * 8 {
            let v = eighths as f32 / 8.0;
            for v in [v.next_down(), v, v.next_up()] {
                assert_eq!(level(v), v.round().clamp(0.0, 255.0) as u8, "{v}");
            }
        }
    }

    #[test]
    fn an_empty_crop_is_white() {
        for (w, h) in [(0, 0), (0, 4), (4, 0)] {
            let crop = RgbaImage::new(w, h);
            assert_eq!(inverted_gray(&crop, 3, 2), by_image(&crop, 3, 2));
        }
    }
}
