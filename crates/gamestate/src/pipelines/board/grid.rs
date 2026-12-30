//! What the game draws while the player has a unit in the hand, and at no other time: the hexes'
//! outlines on the floor ([`is_drawn`]) and one around the unit ([`is_upper`]).
//!
//! The hexes' are painted over the floor in one teal, most of the way through, on both sides of every edge
//! two hexes share. So each such edge says for itself whether it's painted: the floor beside it moves
//! toward that teal at the edge or it doesn't. Units, light and a trait's own hexes hide or mimic a few
//! edges, never most of them: with a unit in the hand 15 or more of the 48 sides measured are painted,
//! else 5 at most.

use image::RgbaImage;

use crate::cut::Cut;
use crate::layout::Px;

/// The paint, and how much of the way from the floor to it an edge goes at least and at most.
const PAINT: [f32; 3] = [15.0, 102.0, 108.0];
const PAINTED: std::ops::Range<f32> = 0.5..1.4;
/// How far off that way its colour may be, in any channel.
const OFF: f32 = 30.0;
/// How many sides must be painted.
const ENOUGH: usize = 10;

/// Each row's upright edges between two hexes, reference units: the first one's x from the window's
/// centre, the pitch between them, and the y they're measured at.
const EDGES: [(f32, f32, f32); 4] = [
    (-448.0, 151.8, 590.0),
    (-390.0, 158.0, 695.0),
    (-487.0, 164.0, 800.0),
    (-422.0, 170.8, 917.0),
];
const IN_A_ROW: usize = 6;
/// What's measured beside an edge, across from it: the paint to its left and right, and the floor
/// further out on each side.
const PAINT_AT: [(f32, f32); 2] = [(-11.0, -5.0), (4.0, 10.0)];
const FLOOR_AT: [(f32, f32); 2] = [(-40.0, -28.0), (28.0, 40.0)];
const HALF_HIGH: f32 = 5.0;

/// Whether the outlines are drawn.
pub fn is_drawn(cut: &Cut) -> bool {
    let s = cut.screen().scale;
    let left = cut.meta.frame_width as f32 / 2.0 - cut.meta.x as f32;
    let top = -(cut.meta.y as f32);
    let edges = EDGES
        .iter()
        .flat_map(|&(x, pitch, y)| (0..IN_A_ROW).map(move |k| (x + pitch * k as f32, y)));
    let painted = edges.flat_map(|(x, y)| {
        let colour = move |(from, to): (f32, f32)| {
            let across = (left + (x + from) * s, left + (x + to) * s);
            let down = (top + (y - HALF_HIGH) * s, top + (y + HALF_HIGH) * s);
            mean(&cut.image, across, down)
        };
        let sides = PAINT_AT.into_iter().zip(FLOOR_AT);
        sides.map(move |(paint, floor)| Some(is_paint(colour(paint)?, colour(floor)?)))
    });
    painted.filter(|p| *p == Some(true)).take(ENOUGH).count() == ENOUGH
}

/// The outline of the unit in the hand is one flat blue: each channel's least and most, and how much
/// more blue than green there is.
const OUTLINE: [(u8, u8); 3] = [(0, 13), (161, 189), (191, 235)];
const BLUER_BY: (u8, u8) = (23, 57);
/// How far from the two bars it's looked for: to their sides from their middles, above the upper one
/// and below the lower one.
const AROUND: (f32, f32, f32) = (110.0, 50.0, 200.0);
/// How many pixels there are of it at least, reference units, and the part of them that may be
/// something else's above it.
const OUTLINED: f32 = 100.0;
const STRAY: f32 = 0.02;
/// How far under the top of its own bar a unit's outline begins at least.
const BEGINS: f32 = 8.0;

/// Whether the one in the hand is surely the unit with the upper of two bars over one spot: its outline
/// begins too far up to be the other's. One in front may hide its top, so otherwise it's anyone's.
pub fn is_upper(cut: &Cut, upper: Px, lower: Px) -> bool {
    let s = cut.screen().scale;
    let middle = |bar: Px| (bar.x + bar.w / 2) as f32 - cut.meta.x as f32;
    let (a, b) = (middle(upper), middle(lower));
    let top = |bar: Px| bar.y as f32 - cut.meta.y as f32;
    let (width, height) = cut.image.dimensions();
    let across = (a.min(b) - AROUND.0 * s).max(0.0) as u32
        ..((a.max(b) + AROUND.0 * s).max(0.0) as u32).min(width);
    let down = (top(upper) - AROUND.1 * s).max(0.0) as u32
        ..((top(lower) + AROUND.2 * s).max(0.0) as u32).min(height);
    let rows: Vec<(u32, usize)> = down
        .map(|y| {
            let row = across.clone().map(|x| cut.image.get_pixel(x, y).0);
            (y, row.filter(|px| is_outline(*px)).count())
        })
        .collect();
    let all: usize = rows.iter().map(|r| r.1).sum();
    if (all as f32) < OUTLINED * s * s {
        return false;
    }
    let mut above = 0;
    let begins = rows.iter().find(|(_, n)| {
        above += n;
        above as f32 > all as f32 * STRAY
    });
    begins.is_some_and(|(y, _)| (*y as f32) < top(lower) + BEGINS * s)
}

fn is_outline([r, g, b, _]: [u8; 4]) -> bool {
    let within = |c: u8, (least, most): (u8, u8)| (least..=most).contains(&c);
    within(r, OUTLINE[0])
        && within(g, OUTLINE[1])
        && within(b, OUTLINE[2])
        && within(b - g.min(b), BLUER_BY)
}

/// Whether `seen` is floor of the colour `floor`, painted.
fn is_paint(seen: [f32; 3], floor: [f32; 3]) -> bool {
    let toward: [f32; 3] = std::array::from_fn(|i| PAINT[i] - floor[i]);
    let far = toward.iter().map(|d| d * d).sum::<f32>().max(900.0);
    let went = (0..3)
        .map(|i| (seen[i] - floor[i]) * toward[i])
        .sum::<f32>()
        / far;
    let fits = (0..3).all(|i| (seen[i] - floor[i] - went.min(1.0) * toward[i]).abs() < OFF);
    PAINTED.contains(&went) && fits
}

/// The mean colour of a box of the image; `None` if it isn't all in it.
fn mean(img: &RgbaImage, across: (f32, f32), down: (f32, f32)) -> Option<[f32; 3]> {
    if across.0 < 0.0 || down.0 < 0.0 {
        return None;
    }
    let (x0, y0) = (across.0 as u32, down.0 as u32);
    let (x1, y1) = ((across.1 as u32).max(x0 + 1), (down.1 as u32).max(y0 + 1));
    if x1 > img.width() || y1 > img.height() {
        return None;
    }
    let mut sum = [0.0; 3];
    for (x, y) in (y0..y1).flat_map(|y| (x0..x1).map(move |x| (x, y))) {
        let px = img.get_pixel(x, y);
        (0..3).for_each(|i| sum[i] += f32::from(px[i]));
    }
    let n = ((x1 - x0) * (y1 - y0)) as f32;
    Some(sum.map(|c| c / n))
}

#[cfg(test)]
pub mod paint {
    use image::Rgba;

    use super::*;

    /// Draws the hexes' upright edges.
    pub fn hexes(cut: &mut Cut) {
        let paint = PAINT.map(|c| c as u8);
        for (x, pitch, y) in EDGES {
            for k in 0..IN_A_ROW {
                let x = 1720.0 + x + pitch * k as f32 - cut.meta.x as f32;
                for dx in -12..12 {
                    for dy in -8..8 {
                        let at = (x as i32 + dx, y as i32 - cut.meta.y as i32 + dy);
                        let [r, g, b] = paint;
                        let px = Rgba([r, g, b, 255]);
                        cut.image.put_pixel(at.0 as u32, at.1 as u32, px);
                    }
                }
            }
        }
    }

    /// Outlines a box of the frame as the unit in the hand is.
    pub fn outline(cut: &mut Cut, around: Px) {
        let (x, y) = (around.x - cut.meta.x, around.y - cut.meta.y);
        for (dx, dy) in (0..around.h).flat_map(|dy| (0..around.w).map(move |dx| (dx, dy))) {
            if dx < 4 || dy < 4 || dx + 4 >= around.w || dy + 4 >= around.h {
                let px = Rgba([0, 175, 217, 255]);
                cut.image.put_pixel(x + dx, y + dy, px);
            }
        }
    }
}
