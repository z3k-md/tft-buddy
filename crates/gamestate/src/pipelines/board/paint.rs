//! Paints what the game draws on the board, for the tests: at 1440 tall unless a function says
//! otherwise.

use std::path::Path;

use image::{Rgba, RgbaImage};

use super::{bars, bench, grid, hexes};
use crate::cut::{Cut, CutMeta, Region};
use crate::layout::{Px, Screen};

pub const FLOOR: Rgba<u8> = Rgba([92, 78, 104, 255]);
const FRAME: Rgba<u8> = Rgba([18, 24, 40, 255]);
const ALLY: Rgba<u8> = Rgba([16, 254, 16, 255]);
const ENEMY: Rgba<u8> = Rgba([215, 35, 30, 255]);
/// A full bar's fill, in pixels.
const FULL: u32 = 82;

/// The board's cut of a frame this size, all floor.
pub fn floor((width, height): (u32, u32)) -> Cut {
    let px = Region::Board.px(&Screen::new(width, height));
    Cut {
        image: RgbaImage::from_pixel(px.w, px.h, FLOOR),
        meta: CutMeta {
            region: Region::Board,
            t_ms: 0,
            frame_width: width,
            frame_height: height,
            hud_dx: 0.0,
            x: px.x,
            y: px.y,
        },
    }
}

/// A 3440×1440 frame's board cut with the player's units standing at these hexes (row, column) and
/// on these bench slots, each with its star.
pub fn board(fielded: &[((usize, usize), u8)], benched: &[(usize, u8)]) -> Cut {
    let mut cut = floor((3440, 1440));
    for &(hex, star) in fielded {
        unit(&mut cut, (hexes::x(hex), hexes::ROW_Y[hex.0]), star);
    }
    for &(slot, star) in benched {
        unit(&mut cut, (bench::usual_x(slot), bench::FEET_Y), star);
    }
    cut
}

/// One of the player's units, by its bar: its feet in reference units.
pub fn unit(cut: &mut Cut, feet: (f32, f32), star: u8) {
    let (x, y) = fill_at(cut, feet);
    bar(&mut cut.image, x, y, star, FULL, true);
}

/// One that has lost health.
pub fn hurt_unit(cut: &mut Cut, hex: (usize, usize)) {
    let (x, y) = fill_at(cut, (hexes::x(hex), hexes::ROW_Y[hex.0]));
    bar(&mut cut.image, x, y, 1, 30, true);
}

/// Another player's unit (a PvE round's monster) waiting on the far half.
pub fn with_monster(mut cut: Cut) -> Cut {
    let (x, y) = fill_at(&cut, (-214.0, 470.0));
    bar(&mut cut.image, x, y, 1, FULL, false);
    cut
}

/// Where in the cut the fill of a unit's bar starts.
fn fill_at(cut: &Cut, (x, feet): (f32, f32)) -> (u32, u32) {
    let middle = (cut.screen().centre_x() + x) as u32 - cut.meta.x;
    (middle - 41, (feet - bars::TO_FEET) as u32 - cut.meta.y)
}

pub fn tick(star: u8) -> Rgba<u8> {
    match star {
        1 => Rgba([205, 127, 50, 255]),
        2 => Rgba([180, 200, 230, 255]),
        _ => Rgba([240, 200, 60, 255]),
    }
}

pub fn rect(img: &mut RgbaImage, x0: u32, y0: u32, x1: u32, y1: u32, c: Rgba<u8>) {
    for y in y0..=y1 {
        for x in x0..=x1 {
            img.put_pixel(x, y, c);
        }
    }
}

/// A bar whose fill starts at (`x0`, `y0`), `fill` of its [`FULL`] pixels full: the dark frame, the
/// star tick and the fill.
pub fn bar(img: &mut RgbaImage, x0: u32, y0: u32, star: u8, fill: u32, ally: bool) {
    rect(img, x0 - 30, y0 - 3, x0 + 84, y0 + 9, FRAME);
    rect(img, x0 - 7, y0, x0 - 2, y0 + 5, tick(star));
    let c = if ally { ALLY } else { ENEMY };
    rect(img, x0, y0, x0 + fill - 1, y0 + 5, c);
}

/// What the picture of `who` in `sight` (`buddy_cases`) shows below its bar, under this one and this
/// many times its size.
pub fn model(cut: &mut Cut, bar: Px, sight: &Path, who: &str, times: f32) {
    let model = image::open(sight.join(format!("{who}.png")))
        .unwrap()
        .to_rgba8();
    // As `sight::portrait` cuts one: two pixels a cell, the first 26 above the bar's top.
    let size = |v: u32| (v as f32 * times) as u32;
    let x = bar.x + bar.w / 2 - size(model.width()) - cut.meta.x;
    let y = bar.y - size(26) - cut.meta.y;
    // From under its own bar, which would read as another unit's.
    let below = size(26 + 12);
    let side = size(208);
    for (dx, dy) in (0..side).flat_map(|x| (below..side).map(move |y| (x, y))) {
        if y + dy < cut.image.height() {
            let of = |v: u32| ((v as f32 / times) as u32 / 2).min(103);
            let pixel = *model.get_pixel(of(dx), of(dy));
            cut.image.put_pixel(x + dx, y + dy, pixel);
        }
    }
}

/// The outlines of the hexes, by their upright edges.
pub fn outlined_hexes(cut: &mut Cut) {
    let [r, g, b] = grid::PAINT.map(|c| c as u8);
    for (x, pitch, y) in grid::EDGES {
        for k in 0..grid::IN_A_ROW {
            let x = (cut.screen().centre_x() + x + pitch * k as f32) as u32 - cut.meta.x;
            let y = y as u32 - cut.meta.y;
            let paint = Rgba([r, g, b, 255]);
            rect(&mut cut.image, x - 12, y - 8, x + 11, y + 7, paint);
        }
    }
}

/// The outline of the unit in the hand, around a box of the frame.
pub fn outline(cut: &mut Cut, around: Px) {
    let (x, y) = (around.x - cut.meta.x, around.y - cut.meta.y);
    for (dx, dy) in (0..around.h).flat_map(|dy| (0..around.w).map(move |dx| (dx, dy))) {
        if dx < 4 || dy < 4 || dx + 4 >= around.w || dy + 4 >= around.h {
            let blue = Rgba([0, 175, 217, 255]);
            cut.image.put_pixel(x + dx, y + dy, blue);
        }
    }
}

/// A nameplate with its corner at (`x`, `y`), in a frame of `s` pixels per reference unit.
pub fn plate(img: &mut RgbaImage, x: u32, y: u32, s: f32) {
    const GREY: Rgba<u8> = Rgba([113, 110, 103, 255]);
    const DARK: Rgba<u8> = Rgba([4, 8, 14, 255]);
    const HEALTH: Rgba<u8> = Rgba([200, 115, 40, 255]);
    let mut at = |x0: f32, y0: f32, x1: f32, y1: f32, c| {
        let px = |from: u32, d: f32| from + (d * s).round() as u32;
        rect(img, px(x, x0), px(y, y0), px(x, x1) - 1, px(y, y1) - 1, c);
    };
    at(30.0, 4.0, 177.0, 34.0, DARK);
    at(31.0, 5.0, 176.0, 33.0, GREY);
    at(34.0, 8.0, 173.0, 30.0, DARK);
    at(36.0, 11.0, 90.0, 27.0, HEALTH);
    at(0.0, 0.0, 33.0, 39.0, DARK);
    at(1.0, 1.0, 32.0, 38.0, GREY);
    at(4.0, 4.0, 29.0, 35.0, DARK);
}
