//! The status badge drawn over a row now and then ("!", "−", crossed swords): a dark disc with a
//! thin brown rim. What's under one is no part of the row.

use std::sync::LazyLock;

use image::Rgba;

use super::list::List;
use crate::pixel::{self, luma_fast};

// In reference units: x from the left edge of the rows' spots, y from the row's middle.
/// The middle of its circle, somewhere between these heights: most often on the plate's upper edge,
/// and now and then right over the name.
pub(super) const X: f32 = 133.0;
const Y: (f32, f32) = (-30.0, 24.0);
/// The radius of its rim, and how far its disc and its shadow reach.
pub(super) const RIM_R: f32 = 16.5;
pub const DISC_R: f32 = 17.5;
pub const SHADOW_R: f32 = 24.0;
/// Points looked at around the rim, and the share that must be its brown.
const RIM_POINTS: usize = 24;
const RIM_SHARE: f32 = 0.7;
/// The most of them that may miss for that share.
const RIM_MISSES: usize = (RIM_POINTS as f32 * (1.0 - RIM_SHARE)) as usize;
/// The points, on a circle around 0 of radius 1.
static RIM: LazyLock<[(f32, f32); RIM_POINTS]> = LazyLock::new(|| {
    std::array::from_fn(|i| {
        let a = i as f32 / RIM_POINTS as f32 * std::f32::consts::TAU;
        (a.cos(), a.sin())
    })
});

/// The disc of a badge, its middle in the cut's pixels.
#[derive(Debug, Clone, Copy)]
pub struct Disc {
    x: f32,
    y: f32,
    u: f32,
}

impl Disc {
    /// The one over a row whose middle is at `y` and that's slid by `dx`, if there is one: where most
    /// of a circle's edge is the brown of its rim, with the dark disc just inside.
    pub fn over(list: &List, y: f32, dx: f32) -> Option<Self> {
        let u = list.u;
        let x = list.x(X + dx);
        let (from, to) = (y + Y.0 * u, y + Y.1 * u);
        (0..=(to - from) as u32)
            .map(|i| from + i as f32)
            .map(|y| (rim_share(list, x, y), y))
            .max_by(|a, b| a.0.total_cmp(&b.0))
            .filter(|&(share, _)| share >= RIM_SHARE)
            .map(|(_, y)| Self { x, y, u })
    }

    /// Whether a pixel is within `r` of its middle.
    pub fn reaches(&self, x: f32, y: f32, r: f32) -> bool {
        let (dx, dy, r) = (x - self.x, y - self.y, r * self.u);
        dx * dx + dy * dy <= r * r
    }
}

/// The share of the points around a badge's rim that look it, were its middle at `(x, y)`; 0 when
/// it's too few to be one.
fn rim_share(list: &List, x: f32, y: f32) -> f32 {
    let at = |x: f32, y: f32| pixel::at(list.image, x, y);
    let (rim, inside) = (RIM_R * list.u, (RIM_R - 4.0) * list.u);
    let (mut brown, mut n) = (0, 0);
    for &(cx, cy) in &*RIM {
        // Too few are left to make up the share, even if none were off the cut.
        if n - brown > RIM_MISSES {
            return 0.0;
        }
        let Some(edge) = at(x + rim * cx, y + rim * cy) else {
            continue;
        };
        n += 1;
        let inside = at(x + inside * cx, y + inside * cy);
        brown += usize::from(is_brown(edge) && inside.is_some_and(|p| luma_fast(p) < 75));
    }
    // One at the top of the list runs off the cut.
    if n * 2 < RIM_POINTS {
        0.0
    } else {
        brown as f32 / n as f32
    }
}

/// The brown of a badge's rim, see-through as it is: about (100, 86, 55), its channels in order
/// and not far apart, dimmed with the list behind a panel.
fn is_brown(p: &Rgba<u8>) -> bool {
    let [r, g, b, _] = p.0.map(i32::from);
    r > g && g > b && (36..=135).contains(&r) && (r - b) * 100 >= r * 32 && (r - b) * 100 <= r * 62
}
