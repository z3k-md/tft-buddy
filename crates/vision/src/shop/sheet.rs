//! The picture some cards' names are read from again, apart from the row: short names ("Vi") on
//! busy plates read only this way.

use image::{Rgba, RgbaImage};

use crate::Bbox;
use crate::band::Band;
use crate::layout::{self, Screen, Spot};
use crate::light::luma;
use crate::ocr::{OcrLine, text_in};

/// The part of a card that's read: the name strip without the cost digit at its right end.
const PART: Spot = Spot::hud(
    layout::CARD_NAME.x,
    layout::CARD_NAME.y,
    layout::CARD_NAME.w * 0.75,
    layout::CARD_NAME.h,
);
/// The enlargement, from reference units: names read best at three times their 1440p size once
/// cleaned up.
pub const SCALE: f32 = 3.0;
/// White space around each strip, px.
pub const GAP: u32 = 30;

const BLACK: Rgba<u8> = Rgba([0, 0, 0, 255]);
const WHITE: Rgba<u8> = Rgba([255; 4]);

/// Name strips cleaned up and enlarged, one under another on white.
pub struct Sheet {
    pub image: RgbaImage,
    /// How far each strip starts below the one before.
    pitch: u32,
}

impl Sheet {
    /// Those slots' strips, in that order. One that can't be cut leaves its place empty; `None`
    /// when none can.
    pub fn of(img: Band<'_>, screen: &Screen, slots: &[usize]) -> Option<Self> {
        let scale = SCALE / screen.scale;
        let strips: Vec<Option<RgbaImage>> = slots
            .iter()
            .map(|&slot| {
                let strip = img.crop_to_read(layout::card_part(slot, PART).floored(screen))?;
                Some(isolate(&strip, scale))
            })
            .collect();
        let width = strips.iter().flatten().map(RgbaImage::width).max()?;
        let pitch = strips.iter().flatten().map(RgbaImage::height).max()? + GAP;
        let height = pitch * strips.len() as u32 + GAP;
        let mut image = RgbaImage::from_pixel(width + 2 * GAP, height, WHITE);
        for (k, strip) in (0..).zip(&strips) {
            if let Some(strip) = strip {
                let y = GAP + pitch * k;
                image::imageops::replace(&mut image, strip, i64::from(GAP), i64::from(y));
            }
        }
        Some(Self { image, pitch })
    }

    /// What was read on the `k`th strip.
    pub fn text(&self, lines: &[OcrLine], k: usize) -> String {
        let place = Bbox {
            x: 0.0,
            y: (GAP / 2 + self.pitch * k as u32) as f32,
            w: self.image.width() as f32,
            h: self.pitch as f32,
        };
        text_in(lines, &place)
    }
}

/// A strip's light, unsaturated text black on white, without the rows mostly lit (the plate's
/// edges), enlarged by `scale` without blurring.
fn isolate(strip: &RgbaImage, scale: f32) -> RgbaImage {
    let (w, h) = strip.dimensions();
    // Text is the brightest grey on the plate; a dimmed screen dims it too.
    let mut lumas: Vec<f32> = strip.pixels().map(|p| luma(&p.0)).collect();
    lumas.sort_by(f32::total_cmp);
    let floor = (lumas[lumas.len() * 99 / 100] - 60.0).clamp(100.0, 170.0);
    let is_text = |x: u32, y: u32| {
        let [r, g, b, _] = strip.get_pixel(x, y).0;
        let (lo, hi) = (r.min(g).min(b), r.max(g).max(b));
        f32::from(lo) >= floor && hi - lo <= 50
    };
    let kept: Vec<bool> = (0..h)
        .map(|y| (0..w).filter(|&x| is_text(x, y)).count() * 2 < w as usize)
        .collect();
    let enlarged = |v: u32| ((v as f32 * scale).round() as u32).max(1);
    RgbaImage::from_fn(enlarged(w), enlarged(h), |x, y| {
        let from = |v: u32, end: u32| ((v as f32 / scale) as u32).min(end - 1);
        let (x, y) = (from(x, w), from(y, h));
        if kept[y as usize] && is_text(x, y) {
            BLACK
        } else {
            WHITE
        }
    })
}
