//! The rows of the player list, found by the gold edges of their HP boxes, and the local player's by
//! its taller frame. A row with neither is under a panel.

use image::RgbaImage;

use super::badge::{Disc, SHADOW_R};
use crate::digits::{self, Layout};
use crate::layout::{PLAYER_ROW, PLAYER_SLOTS, Screen};
use crate::pixel::{self, brightest, chroma, luma_fast};

// Everything below is in reference units: x from the left edge of the rows' spots, y from the
// middle of a row's HP box (or of the local player's frame).
/// A column through every row's HP box, clear of its number's digits, and the range of its
/// height between its gold edges.
const BOX_X: f32 = 191.0;
const BOX_H: (f32, f32) = (24.0, 29.0);
/// A column through the local player's frame, left of where the other rows' boxes start, and
/// the range of the frame's height between its inner gold edges.
const FRAME_X: f32 = 160.0;
const FRAME_H: (f32, f32) = (42.0, 47.0);
/// How far left the row of the player being watched sits, name and box alike.
const WATCHED_DX: f32 = -25.0;
/// The top of an HP box's digits, and the left edge of its last one: the number is set against
/// the box's right.
const HP_Y: f32 = -6.5;
pub(super) const HP_LAYOUT: Layout = [195; 3];
/// The local player's big number, set in the middle.
const BIG_Y: f32 = -11.0;
pub(super) const BIG_LAYOUT: Layout = [140, 151, 158];
/// The columns either number's digits may take, the big one's set further left, and rows through
/// both.
const HP_X: (f32, f32) = (178.0, 204.0);
const BIG_X: (f32, f32) = (140.0, 168.0);
const DIGITS_Y: (f32, f32) = (-5.0, 6.0);
/// How well a number must fit to be read, and how much better than any other.
const HP_FIT: f32 = 0.8;
const HP_LEAD: f32 = 0.02;
/// An HP digit's channels spread at most this far (max − min): the cream is about 30, the gold
/// edges about 80 and the flames of a hot streak, which lick over the last digit, far more.
const DIGIT_MAX_CHROMA: u8 = 60;

/// The cream of names and numbers in an undimmed list.
pub(super) const CREAM: f32 = 231.0;
/// The least red of the boxes' gold edges, as dim as a panel over the list makes them.
const GOLD_RED: i32 = 36;

/// Rows closer than this are one row found twice.
const ROW_MIN_GAP: f32 = 20.0;
/// Rows at rest are further apart than this, and a number that fits worse isn't there.
const ROW_GAP: f32 = 80.0;
const NO_NUMBER: f32 = 0.6;

pub(crate) struct List<'a> {
    pub image: &'a RgbaImage,
    /// The left edge of the rows' spots, in the image's pixels: long names need room left of it.
    left: f32,
    /// Pixels to the reference unit.
    pub u: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Row {
    /// The middle of its HP box, or of the local player's frame, in the image's pixels.
    pub y: f32,
    /// How far it's slid sideways, reference units: not 0 for the player being watched.
    pub dx: f32,
    pub you: bool,
    pub hp: Option<u32>,
}

impl<'a> List<'a> {
    /// The list in a picture whose left edge is at `x` in a frame of `screen`.
    pub fn new(image: &'a RgbaImage, x: u32, screen: &Screen) -> Self {
        Self {
            image,
            left: PLAYER_ROW.bbox(screen).x - x as f32,
            u: screen.scale,
        }
    }

    pub fn x(&self, x: f32) -> f32 {
        self.left + x * self.u
    }

    /// The rows, top to bottom.
    pub fn rows(&self) -> Vec<Row> {
        let mut found: Vec<(Row, f32)> = Vec::new();
        for dx in [0.0, WATCHED_DX] {
            for y in self.framed(BOX_X + dx, BOX_H) {
                let (hp, fit) = self.small_hp(y, dx);
                found.push((
                    Row {
                        y,
                        dx,
                        you: false,
                        hp,
                    },
                    fit,
                ));
            }
        }
        for y in self.framed(FRAME_X, FRAME_H) {
            let (hp, fit) = self.big_hp(y);
            let dx = 0.0;
            found.push((
                Row {
                    y,
                    dx,
                    you: true,
                    hp,
                },
                fit,
            ));
        }
        // Of two found in one place, and of two frames, the one whose number reads better is real.
        found.sort_by(|a, b| b.1.total_cmp(&a.1));
        let mut rows: Vec<Row> = Vec::new();
        for (row, fit) in found {
            // Gold in the scene can pass for an edge: a box with no number in it is one of those
            // when it's too near a row to be the next.
            let gap = if fit < NO_NUMBER {
                ROW_GAP
            } else {
                ROW_MIN_GAP
            };
            let clash = |r: &Row| (r.y - row.y).abs() < gap * self.u || (r.you && row.you);
            if !rows.iter().any(clash) {
                rows.push(row);
            }
        }
        rows.sort_by(|a, b| a.y.total_cmp(&b.y));
        rows.truncate(PLAYER_SLOTS);
        rows
    }

    /// The middles of the boxes with gold edges in column `x` (reference units): a run of gold
    /// pixels at its top and another at its bottom, `h` apart, dark just inside both.
    fn framed(&self, x: f32, h: (f32, f32)) -> Vec<f32> {
        let (image, u) = (self.image, self.u);
        let x = self.x(x).round().max(0.0) as u32;
        if x >= image.width() {
            return Vec::new();
        }
        let gold = |y: u32| pixel::is_gold(image.get_pixel(x, y), GOLD_RED);
        let mut edges: Vec<f32> = Vec::new();
        let mut start = None;
        for y in 0..=image.height() {
            match (y < image.height() && gold(y), start) {
                (true, None) => start = Some(y),
                (false, Some(s)) => {
                    edges.push((s + y - 1) as f32 / 2.0);
                    start = None;
                }
                _ => {}
            }
        }
        let dark = |y: f32| {
            let y = (y.round() as u32).min(image.height() - 1);
            brightest(image.get_pixel(x, y)) < 70
        };
        let boxed = |(i, &top): (usize, &f32)| {
            let bottom = edges[i + 1..].iter().find(|&&bottom| {
                (h.0 * u..=h.1 * u).contains(&(bottom - top))
                    && dark(top + 3.5 * u)
                    && dark(bottom - 3.5 * u)
            })?;
            Some((top + bottom) / 2.0)
        };
        edges.iter().enumerate().filter_map(boxed).collect()
    }

    /// The HP in a box whose middle is at `y`, and how well it reads.
    fn small_hp(&self, y: f32, dx: f32) -> (Option<u32>, f32) {
        let at = (self.x(dx), y + HP_Y * self.u);
        let art = |x, y| self.is_art(x, y);
        hp(digits::SMALL.read(self.image, at, HP_LAYOUT, self.u, art))
    }

    /// The local player's HP in a frame whose middle is at `y`, and how well it reads. A badge can
    /// cover its first digit: it's read again without what's under one, when the whole of it
    /// doesn't read.
    fn big_hp(&self, y: f32) -> (Option<u32>, f32) {
        let at = (self.x(0.0), y + BIG_Y * self.u);
        let art = |x, y| self.is_art(x, y);
        let open = hp(digits::BIG.read(self.image, at, BIG_LAYOUT, self.u, art));
        if open.0.is_some() {
            return open;
        }
        let Some(badge) = Disc::over(self, y, 0.0) else {
            return open;
        };
        let hidden =
            |x: u32, y: u32| badge.reaches(x as f32, y as f32, SHADOW_R) || self.is_art(x, y);
        let covered = hp(digits::BIG.read(self.image, at, BIG_LAYOUT, self.u, hidden));
        if covered.0.is_some() { covered } else { open }
    }

    fn is_art(&self, x: u32, y: u32) -> bool {
        chroma(self.image.get_pixel(x, y)) > DIGIT_MAX_CHROMA
    }

    /// How bright a row's cream is: a list dims behind a panel. Taken off its HP digits, the
    /// brightest thing in the box.
    pub fn cream(&self, row: &Row) -> f32 {
        let (image, u) = (self.image, self.u);
        let x = |x: f32| (self.x(x + row.dx).round().max(0.0) as u32).min(image.width());
        let y = |y: f32| ((row.y + y * u).round().max(0.0) as u32).min(image.height());
        let digits = if row.you { BIG_X } else { HP_X };
        let mut top = 0;
        for y in y(DIGITS_Y.0)..y(DIGITS_Y.1) {
            for x in x(digits.0)..x(digits.1) {
                if !self.is_art(x, y) {
                    top = top.max(luma_fast(image.get_pixel(x, y)));
                }
            }
        }
        (top as f32).clamp(CREAM * 0.3, CREAM)
    }

    /// The same, of 1.
    pub fn light(&self, row: &Row) -> f32 {
        self.cream(row) / CREAM
    }
}

fn hp(read: Option<digits::Number>) -> (Option<u32>, f32) {
    let Some(r) = read else { return (None, 0.0) };
    let sure = r.fit >= HP_FIT && r.lead >= HP_LEAD;
    (sure.then_some(r.value), r.fit)
}
