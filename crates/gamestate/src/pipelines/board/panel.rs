//! Whether one of the game's panels (a champion's, an item's or a button's tooltip) lies over the
//! board. A unit under one has no bar to find, so the units read beside it may not be all there
//! are.
//!
//! Every panel is a box of one near-black teal with light text on it, wide and tall enough to
//! hold a few lines. The arenas are lit scenery: dark spots in them are small, or neither flat
//! nor teal.

use buddy_vision::wide;
use image::RgbaImage;

use crate::layout::Px;

/// The board is looked at in square cells this wide, reference units.
const CELL: f32 = 16.0;
/// The panels' shade: no channel over this, and blue at least red.
const MAX_SHADE: u8 = 44;
/// The least share of a cell's pixels in that shade: text and rules take the rest.
const MIN_SHARE: f32 = 0.55;
/// The least panel, in cells across and down, and the least share of its cells that are panel.
const MIN_W: usize = 14;
const MIN_H: usize = 4;
const MIN_FILL: f32 = 0.85;

/// Whether a panel lies over the cut; `s` is the frame's pixels per reference unit.
pub fn covers(img: &RgbaImage, s: f32) -> bool {
    let (w, h) = img.dimensions();
    covers_in(img, Px { x: 0, y: 0, w, h }, s)
}

/// Whether a panel lies over a box of the image. A panel often touches dark scenery, so what
/// counts is a box of the least size that is nearly all panel, wherever the dark goes on to.
pub fn covers_in(img: &RgbaImage, area: Px, s: f32) -> bool {
    let cell = ((CELL * s).round() as u32).max(4);
    let (cols, rows) = ((area.w / cell) as usize, (area.h / cell) as usize);
    if cols < MIN_W || rows < MIN_H {
        return false;
    }
    let least = (MIN_FILL * (MIN_W * MIN_H) as f32).ceil() as u32;
    let is_panel = |c: usize, r: usize| {
        let (x, y) = (area.x + c as u32 * cell, area.y + r as u32 * cell);
        share(img, x, y, x + cell, y + cell) >= MIN_SHARE
    };
    // Every box of the least size crosses one of every `MIN_H`th rows, with at least this many
    // panel cells there though all its others be panel. Hardly any frame has them, and then the
    // rest needn't be looked at.
    let across = least as usize - MIN_W * (MIN_H - 1);
    let crosses = |r: usize| {
        let row: Vec<bool> = (0..cols).map(|c| is_panel(c, r)).collect();
        row.windows(MIN_W)
            .any(|w| w.iter().filter(|&&panel| panel).count() >= across)
    };
    if !(MIN_H - 1..rows).step_by(MIN_H).any(crosses) {
        return false;
    }
    // How many cells above and left of each corner are panel.
    let mut sums = vec![0u32; (cols + 1) * (rows + 1)];
    let at = |c: usize, r: usize| r * (cols + 1) + c;
    for r in 0..rows {
        for c in 0..cols {
            let panel = is_panel(c, r);
            sums[at(c + 1, r + 1)] =
                u32::from(panel) + sums[at(c, r + 1)] + sums[at(c + 1, r)] - sums[at(c, r)];
        }
    }
    (0..=rows - MIN_H).any(|r| {
        (0..=cols - MIN_W).any(|c| {
            let (right, low) = (c + MIN_W, r + MIN_H);
            sums[at(right, low)] + sums[at(c, r)] - sums[at(c, low)] - sums[at(right, r)] >= least
        })
    })
}

wide! {
    /// The share of a box's pixels in the panels' shade (the box is clipped to the image). Every
    /// other pixel each way is plenty.
    pub fn share(img: &RgbaImage, x0: u32, y0: u32, x1: u32, y1: u32) -> f32 {
        let (x1, y1) = (x1.min(img.width()), y1.min(img.height()));
        if x0 >= x1 || y0 >= y1 {
            return 0.0;
        }
        let (mut dark, mut n) = (0u32, 0u32);
        let at = |x: u32, y: u32| (y as usize * img.width() as usize + x as usize) * 4;
        for y in (y0..y1).step_by(2) {
            let row = &img.as_raw()[at(x0, y)..at(x1, y)];
            // Whole words, no branches and no overflow checks, so that the compiler does several
            // pixels at once.
            let shaded = |p: &[u8; 4]| {
                let p = u32::from_le_bytes(*p);
                let (r, g, b) = (p & 0xff, p >> 8 & 0xff, p >> 16 & 0xff);
                let most = u32::from(MAX_SHADE);
                u32::from((r <= most) & (g <= most) & (b <= most) & (b >= r))
            };
            let (pairs, last) = row.as_chunks::<4>().0.as_chunks::<2>();
            let of_pairs = pairs.iter().map(|[p, _]| shaded(p));
            dark += of_pairs.fold(0u32, u32::wrapping_add) + last.iter().map(shaded).sum::<u32>();
            n += (pairs.len() + last.len()) as u32;
        }
        if n == 0 { 0.0 } else { dark as f32 / n as f32 }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;

    fn fill(img: &mut RgbaImage, x: u32, y: u32, w: u32, h: u32, c: [u8; 3]) {
        for yy in y..y + h {
            for xx in x..x + w {
                img.put_pixel(xx, yy, Rgba([c[0], c[1], c[2], 255]));
            }
        }
    }

    #[test]
    fn a_tooltip_running_off_the_edge_onto_dark_scenery_covers() {
        let mut img = RgbaImage::from_pixel(1200, 800, Rgba([90, 120, 110, 255]));
        fill(&mut img, 960, 400, 240, 100, [8, 18, 22]);
        // A long shadow it touches, which would thin out a box around the two.
        fill(&mut img, 0, 500, 1200, 40, [8, 18, 22]);
        assert!(covers(&img, 1.0));
    }

    /// Only every fourth row of cells is looked at first.
    #[test]
    fn the_least_panel_covers_wherever_it_lies() {
        let cell = CELL as u32;
        let (w, h) = (MIN_W as u32 * cell, MIN_H as u32 * cell);
        for (column, row) in (0..8).map(|i| (i % 3, i)) {
            let mut img = RgbaImage::from_pixel(1200, 800, Rgba([90, 120, 110, 255]));
            let (x, y) = (column * cell, row * cell);
            fill(&mut img, x, y, w, h, [8, 18, 22]);
            // As much of it as may be is text, all in one row of cells or in its last ones.
            let text = 8 * cell;
            for in_row in 0..MIN_H as u32 {
                let mut img = img.clone();
                fill(&mut img, x, y + in_row * cell, text, cell, [220, 220, 215]);
                assert!(covers(&img, 1.0), "row {row}, text in {in_row}");
                fill(&mut img, x + text, y, cell, h, [220, 220, 215]);
                assert!(!covers(&img, 1.0), "row {row}, more text than that");
            }
        }
    }

    #[test]
    fn a_tooltip_covers_and_dark_scenery_does_not() {
        for s in [1.0, 0.75] {
            let px = |u: u32| (u as f32 * s) as u32;
            let arena = RgbaImage::from_pixel(px(1200), px(800), Rgba([90, 120, 110, 255]));
            assert!(!covers(&arena, s));
            let mut shaded = arena.clone();
            // A shadow the size of a unit, and a wide dark ledge too low for text.
            fill(
                &mut shaded,
                px(100),
                px(100),
                px(120),
                px(160),
                [12, 20, 24],
            );
            fill(&mut shaded, px(300), px(500), px(700), px(40), [12, 20, 24]);
            // A brown pit as big as a panel.
            fill(
                &mut shaded,
                px(400),
                px(100),
                px(400),
                px(200),
                [40, 24, 12],
            );
            assert!(!covers(&shaded, s));
            let mut tooltip = arena.clone();
            fill(
                &mut tooltip,
                px(400),
                px(500),
                px(500),
                px(200),
                [8, 18, 22],
            );
            for line in 0..5 {
                let y = px(520 + 35 * line);
                for x in (px(420)..px(860)).step_by(6) {
                    fill(&mut tooltip, x, y, 2, px(14), [220, 220, 215]);
                }
            }
            assert!(covers(&tooltip, s));
        }
    }
}
