//! The nameplate a player's little legend carries about: a level box and a health bar in one grey
//! frame, their name above it, drawn over everything on the board. A unit whose own bar is under
//! them has none to find.
//!
//! It's the same size wherever it is, so it is known by its frame: two long grey lines a set way
//! apart, dark between, with the level box's taller frame at their left end.

use image::RgbaImage;

use crate::cut::Cut;
use crate::layout::Px;
use crate::pixel::{chroma, luma};
use crate::state::BoardUnit;

/// The plate's size, level box and health bar, in reference units.
const W: f32 = 177.0;
const H: f32 = 39.0;
/// How far above it the name reaches.
const NAME: f32 = 28.0;
/// The health bar's frame, from the plate's corner: how far across it runs, the middles of its
/// lines, and the dark lines inside them, above and below the health.
const ACROSS: (f32, f32) = (38.0, 170.0);
const LINES: [f32; 2] = [6.0, 31.0];
const INSIDE: [f32; 2] = [9.5, 28.0];
/// The level box's frame: how far across its lines run, and their middles.
const BOX_ACROSS: (f32, f32) = (6.0, 27.0);
const BOX_LINES: [f32; 2] = [2.0, 36.0];
/// How far apart a line is looked at.
const STEP: f32 = 6.0;
/// The share of a line that must be as it should.
const MIN_SHARE: f32 = 0.8;

/// The frame's grey is 100 to 115 bright, and what's dark inside it under 25, but they run into
/// each other in a small window.
const MIN_GREY: f32 = 62.0;
const MAX_DARK: f32 = 50.0;

/// The frame's grey, a little warm.
fn is_grey(img: &RgbaImage, x: u32, y: u32) -> bool {
    let p = img.get_pixel(x, y);
    (MIN_GREY..=130.0).contains(&luma(p)) && chroma(p) <= 24
}

fn is_dark(img: &RgbaImage, x: u32, y: u32) -> bool {
    luma(img.get_pixel(x, y)) < MAX_DARK
}

/// The last board read, for the units on it that a plate hides on the next.
#[derive(Default)]
pub struct LastBoard {
    units: Vec<BoardUnit>,
    /// The size of its frame: in another, their bars would be elsewhere.
    frame: (u32, u32),
}

impl LastBoard {
    pub fn new(cut: &Cut, units: Vec<BoardUnit>) -> Self {
        let frame = (cut.meta.frame_width, cut.meta.frame_height);
        Self { units, frame }
    }

    /// The units that aren't among these because a plate lies over their bars: they stand where they
    /// did. Not when one like them has come elsewhere, as it may be the one, moved or starred up.
    pub fn hidden(&self, cut: &Cut, units: &[BoardUnit]) -> Vec<BoardUnit> {
        if self.frame != (cut.meta.frame_width, cut.meta.frame_height) {
            return Vec::new();
        }
        let _span = buddy_perf::span("board.plate");
        let was_there = |u: &BoardUnit| {
            let mut last = self.units.iter();
            last.any(|l| l.spot == u.spot && l.star == u.star)
        };
        let came: Vec<&BoardUnit> = units.iter().filter(|u| !was_there(u)).collect();
        let may_have_moved = |last: &BoardUnit| {
            let starred_up = last.star.map(|s| s + 1);
            let mut came = came.iter();
            came.any(|u| u.star == last.star || u.star == starred_up)
        };
        let under_a_plate = |last: &BoardUnit| {
            let bar = Px {
                x: last.bar.x.saturating_sub(cut.meta.x),
                y: last.bar.y.saturating_sub(cut.meta.y),
                ..last.bar
            };
            covers(&cut.image, bar, cut.screen().scale)
        };
        let gone = |last: &&BoardUnit| !units.iter().any(|u| u.spot == last.spot);
        let last = self.units.iter().filter(gone);
        last.filter(|last| !may_have_moved(last) && under_a_plate(last))
            .cloned()
            .collect()
    }
}

/// Whether a nameplate, or the name above it, lies over a bar in the image, across at least half
/// of it: one that covers less leaves enough to be found by. `s` is the frame's pixels per
/// reference unit.
fn covers(img: &RgbaImage, bar: Px, s: f32) -> bool {
    let (w, h) = ((W * s) as u32, (H * s) as u32);
    let (Some(right), Some(low)) = (
        img.width().checked_sub(w + 2),
        img.height().checked_sub(h + 2),
    ) else {
        return false;
    };
    let half = bar.w / 2;
    let last_x = (bar.x + half).min(right);
    let last_y = (bar.y + bar.h + (NAME * s) as u32).min(low);
    let (x, y) = ((bar.x + half).saturating_sub(w), bar.y.saturating_sub(h));
    (y..=last_y).any(|y| (x..=last_x).any(|x| is_at(img, (x, y), s)))
}

/// Whether a plate's top left corner is here.
fn is_at(img: &RgbaImage, (x, y): (u32, u32), s: f32) -> bool {
    let along = |(from, to): (f32, f32), down: f32, is: fn(&RgbaImage, u32, u32) -> bool| {
        let n = ((to - from) / STEP) as u32 + 1;
        let y = y + (down * s).round() as u32;
        let least = (n as f32 * MIN_SHARE).ceil() as u32;
        let mut misses = 0;
        (0..n).all(|i| {
            let x = x + ((from + i as f32 * STEP) * s).round() as u32;
            // In a small window a line is two pixels thick, and may round to either side.
            misses += u32::from(!(y.saturating_sub(1)..=y + 1).any(|y| is(img, x, y)));
            misses <= n - least
        })
    };
    along(ACROSS, LINES[0], is_grey)
        && along(ACROSS, LINES[1], is_grey)
        && INSIDE.iter().all(|&d| along(ACROSS, d, is_dark))
        && BOX_LINES.iter().all(|&d| along(BOX_ACROSS, d, is_grey))
}

#[cfg(test)]
mod tests {
    use super::super::paint::{self, FLOOR, bar};
    use super::*;
    use image::Rgba;

    #[test]
    fn a_plate_is_found_where_it_or_its_name_lies_over_a_bar() {
        for s in [1.0, 0.75, 1.5] {
            let px = |u: f32| (u * s) as u32;
            let mut img = RgbaImage::from_pixel(px(600.0), px(400.0), FLOOR);
            let (x, y) = (px(200.0), px(150.0));
            paint::plate(&mut img, x, y, s);
            let covered = |dx: f32, dy: f32| {
                let (x, y) = (px(200.0 + dx), px(150.0 + dy));
                let (w, h) = (px(116.0), px(9.0));
                covers(&img, Px { x, y, w, h }, s)
            };
            for (dx, dy) in [(20.0, 15.0), (-50.0, 25.0), (110.0, 5.0), (30.0, -22.0)] {
                assert!(covered(dx, dy), "{dx}, {dy} at {s}");
            }
            for (dx, dy) in [(20.0, 60.0), (-75.0, 15.0), (135.0, 15.0), (30.0, -50.0)] {
                assert!(!covered(dx, dy), "{dx}, {dy} at {s}");
            }
        }
    }

    #[test]
    fn an_image_smaller_than_a_plate_has_none() {
        let img = RgbaImage::from_pixel(100, 20, FLOOR);
        let bar = Px {
            x: 0,
            y: 5,
            w: 60,
            h: 9,
        };
        assert!(!covers(&img, bar, 1.0));
    }

    #[test]
    fn a_grey_floor_and_a_units_own_bar_are_no_plate() {
        let mut img = RgbaImage::from_pixel(600, 400, Rgba([110, 108, 102, 255]));
        bar(&mut img, 250, 200, 1, 82, true);
        let bar = Px {
            x: 220,
            y: 198,
            w: 116,
            h: 9,
        };
        assert!(!covers(&img, bar, 1.0));
    }
}
