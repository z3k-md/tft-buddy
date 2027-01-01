//! The instruments a trait puts on the board (Set 19's Beach Pop), found by what they do to it.
//!
//! An instrument has no health bar, so [`super`] never sees one as a unit. But while the player
//! plans, every hex next to one is lit: a pool of blue with a white and cyan rim, its own hex sand.
//! Where the hexes are in a frame follows from the board's size and the game's camera, so each
//! hex's rim is looked at where it's drawn, and an instrument stands where every hex around is lit
//! and its own isn't. That holds with a unit or two in front of the rims.
//!
//! Over 3,369 frames of real matches it found the 207 with instruments in sight and none elsewhere.
//! A fight puts the light out, and picking a unit up lights the whole grid: then nothing can be
//! told ([`find`] returns `None`), and whoever follows the board keeps what was there
//! ([`crate::units::Instruments`]).

use std::sync::LazyLock;

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::hexes::Hex;
use crate::cut::Cut;
use crate::set;
use crate::state::Spot;

/// Between the centres of two hexes side by side, and of two rows, in the game's own units.
const PITCH: f32 = 214.0;
const ROW: f32 = PITCH * 0.866_025_4;
/// The centre of the far row's (the player's nearest) first hex: along, across, up.
const FIRST: [f32; 3] = [-612.0, -579.0, 4.0];
/// The game's camera: where it stands, how far down it looks (sine and cosine of 46°), and half
/// the frame's 1440 over the tangent of half its 29.25° field of view.
const CAMERA: [f32; 3] = [-2869.536, 56.113, 2661.557];
const DOWN: (f32, f32) = (0.719_339_8, 0.694_658_4);
const LENS: f32 = 2_759.186_5;

/// The rim as looked at: how far out from the hex's centre, as a share of its corners', the
/// brightest line of it, and the pool inside it; and how many points along each side.
const RIM: f32 = 0.92;
const POOL: f32 = 0.80;
const ALONG: usize = 8;

/// A hex with this share of its rim lit is lit: the ones about an instrument measure 0.3 to 1, by
/// what stands before them, and others 0 but for a few.
const LIT: f32 = 0.3;
/// An instrument's own hex has no more than this.
const UNLIT: f32 = 0.15;
/// The share of the hexes about an instrument that must be lit.
const AROUND: f32 = 0.6;
/// How much of a hex's rim says it's lit: less than this says it isn't, more that it is, up to one
/// hex's worth.
const NEITHER: f32 = 0.12;
const FULL: f32 = 0.18;
/// What each instrument must light that no other does, in hexes' worth, and what one more must
/// explain in all. An instrument whose hexes another lights too can't be told from a hex with
/// something before it.
const ALONE: f32 = 0.8;
const EXPLAINS: f32 = 0.75;
/// More lit hexes than this with no instrument beside them are something else's light, most often
/// the grid shown while a unit is held.
const STRAY: usize = 2;

/// An instrument on the board.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Instrument {
    #[ts(type = "string")]
    pub spot: Spot,
    /// How much of a band of teal cloth lies across it, in percent: a pan flute's, which the drums
    /// and the maracas don't have.
    pub band: u8,
}

/// Where a point of the board is in a frame 1440 tall: x from its middle, y from its top.
fn project([along, across, up]: [f32; 3]) -> (f32, f32) {
    let (x, y, z) = (along - CAMERA[0], across - CAMERA[1], up - CAMERA[2]);
    let (sin, cos) = DOWN;
    let ahead = x * cos - z * sin;
    let above = x * sin + z * cos;
    (LENS * y / ahead, 720.0 - LENS * above / ahead)
}

fn centre(hex: Hex) -> [f32; 3] {
    let half = if hex.is_shifted() { 0.0 } else { 0.5 };
    let across = FIRST[1] + PITCH * (hex.column() as f32 - half);
    [FIRST[0] + ROW * hex.rows_up() as f32, across, FIRST[2]]
}

/// Points along a hex's rim, `out` of the way to its corners from its centre.
fn rim(hex: Hex, out: f32) -> impl Iterator<Item = (f32, f32)> {
    let [x, y, z] = centre(hex);
    let r = PITCH / 3f32.sqrt() * out;
    let corner = move |k: usize| {
        let (sin, cos) = (k as f32 * std::f32::consts::FRAC_PI_3).sin_cos();
        project([x + r * cos, y + r * sin, z])
    };
    (0..6).flat_map(move |k| {
        let (a, b) = (corner(k), corner(k + 1));
        (0..ALONG).map(move |i| {
            let t = i as f32 / ALONG as f32;
            (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t)
        })
    })
}

/// The points of a hex's rim, each on its brightest line and in the pool inside.
type Rim = Vec<[(f32, f32); 2]>;
static RIMS: LazyLock<Vec<Rim>> = LazyLock::new(|| {
    let points = |hex| rim(hex, RIM).zip(rim(hex, POOL)).map(|(a, b)| [a, b]);
    Hex::all().map(|hex| points(hex).collect()).collect()
});

/// The hexes next to each.
static AROUND_EACH: LazyLock<Vec<Vec<Hex>>> = LazyLock::new(|| {
    let next = |a: Hex, b: Hex| {
        let ([ax, ay, _], [bx, by, _]) = (centre(a), centre(b));
        a != b && (ax - bx).hypot(ay - by) < PITCH * 1.1
    };
    let around = |hex| Hex::all().filter(|&other| next(hex, other)).collect();
    Hex::all().map(around).collect()
});

fn around(hex: Hex) -> &'static [Hex] {
    &AROUND_EACH[hex.index()]
}

/// The colour drawn at a point of the frame, if the cut has it.
fn colour(cut: &Cut, point: (f32, f32)) -> Option<[i32; 3]> {
    let (x, y) = cut.at(point);
    let (x, y) = (x.round(), y.round());
    if x < 0.0 || y < 0.0 {
        return None;
    }
    let p = cut.image.get_pixel_checked(x as u32, y as u32)?;
    Some([p[0], p[1], p[2]].map(i32::from))
}

/// Whether a point of a rim is lit, by its colour and the green of the pool inside it.
fn is_lit([r, g, b]: [i32; 3], pool: i32) -> bool {
    g - r > 25 && b - r > 55 && b > 120 && g - pool > 20
}

/// The share of a hex's rim that is lit.
fn lit(cut: &Cut, rim: &Rim) -> f32 {
    let on = |at: &&[(f32, f32); 2]| {
        let (Some([r, g, b]), Some([_, pool, _])) = (colour(cut, at[0]), colour(cut, at[1])) else {
            return false;
        };
        is_lit([r, g, b], pool)
    };
    rim.iter().filter(on).count() as f32 / rim.len() as f32
}

/// The instruments in a cut of the planning board, or `None` when it can't be told.
pub fn find(cut: &Cut) -> Option<Vec<Instrument>> {
    if !set::catalog().summons.iter().any(|s| s.empowers_adjacent) {
        return Some(Vec::new());
    }
    let lit: Vec<f32> = RIMS.iter().map(|rim| lit(cut, rim)).collect();
    let found = solve(&lit)?;
    let instrument = |hex: Hex| Instrument {
        spot: hex.spot(),
        band: band(cut, hex),
    };
    Some(found.into_iter().map(instrument).collect())
}

/// The hexes with instruments on them, by how lit each hex is, in order: up to three that explain the
/// light best. `None` when they leave some of it unexplained.
fn solve(lit: &[f32]) -> Option<Vec<Hex>> {
    let lit_up = |hex: Hex| lit[hex.index()] >= LIT;
    let says = |l: &f32| ((l - NEITHER) / FULL).clamp(-1.0, 1.0);
    let says: Vec<f32> = lit.iter().map(says).collect();
    let may = |&hex: &Hex| lit[hex.index()] <= UNLIT && around(hex).iter().any(|&n| lit_up(n));
    let may: Vec<Hex> = Hex::all().filter(may).collect();
    // What these explain, if each of them lights enough of the hexes about it.
    let explain = |set: &[Hex]| -> Option<f32> {
        let mut by = [0u8; Hex::COUNT];
        for &hex in set {
            around(hex).iter().for_each(|n| by[n.index()] += 1);
        }
        set.iter().for_each(|hex| by[hex.index()] = 0);
        for &hex in set {
            let near = || around(hex).iter().filter(|n| by[n.index()] > 0);
            let on = near().filter(|&&n| lit_up(n)).count();
            let alone = near().filter(|n| by[n.index()] == 1);
            let alone: f32 = alone.map(|n| says[n.index()]).sum();
            if (on as f32) < AROUND * near().count() as f32 || alone < ALONE {
                return None;
            }
        }
        let lights = by.iter().zip(&says).filter(|(by, _)| **by > 0);
        let lights: f32 = lights.map(|(_, says)| says).sum();
        Some(lights - EXPLAINS * set.len() as f32)
    };
    let mut best: (f32, Vec<Hex>) = (0.0, Vec::new());
    let mut try_with = |set: &[Hex]| {
        if let Some(explains) = explain(set)
            && explains > best.0
        {
            best = (explains, set.to_vec());
        }
    };
    for (i, &a) in may.iter().enumerate() {
        try_with(&[a]);
        for (j, &b) in may.iter().enumerate().skip(i + 1) {
            try_with(&[a, b]);
            may[j + 1..].iter().for_each(|&c| try_with(&[a, b, c]));
        }
    }
    let found = best.1;
    let lights = |hex| !found.contains(&hex) && found.iter().any(|&f| around(f).contains(&hex));
    let stray = Hex::all().filter(|&hex| lit[hex.index()] > LIT && !lights(hex));
    let stray = stray.count();
    (stray <= STRAY).then_some(found)
}

/// How much of a band of teal cloth lies across what stands on a hex, in percent: the share of the
/// fullest strip, level or leaning a little, that is teal.
fn band(cut: &Cut, hex: Hex) -> u8 {
    const HALF: i32 = 62;
    const HIGH: i32 = 9;
    let (x, y) = project(centre(hex));
    let teal = |dx: i32, dy: i32| {
        let Some([r, g, b]) = colour(cut, (x + dx as f32, y + dy as f32)) else {
            return false;
        };
        g - r > 45 && b - r > 45 && g < 190 && r < 110 && b - g < 40
    };
    let share = |lean: f32, top: i32| {
        let across = (-HALF..HALF).step_by(2);
        let points =
            across.flat_map(|dx| (0..HIGH).map(move |k| (dx, top + (lean * dx as f32) as i32 + k)));
        let on = points.filter(|&(dx, dy)| teal(dx, dy)).count();
        on as f32 / (HALF * HIGH) as f32
    };
    let strips = [-0.12, -0.06, 0.0, 0.06, 0.12]
        .into_iter()
        .flat_map(|lean| (-68..12).step_by(3).map(move |top| (lean, top)));
    let best = strips
        .map(|(lean, top)| share(lean, top))
        .fold(0.0, f32::max);
    (best * 100.0) as u8
}

#[cfg(test)]
mod tests {
    use image::Rgba;

    use super::*;
    use crate::pipelines::board::{grid, paint};

    /// The board of a frame this size, with every hex about these lit.
    fn board(size: (u32, u32), instruments: &[Hex]) -> Cut {
        let mut cut = paint::floor(size);
        for &i in instruments {
            for &hex in around(i) {
                if !instruments.contains(&hex) {
                    light(&mut cut, hex);
                }
            }
        }
        cut
    }

    /// Lights a hex: its rim bright, the pool inside it dark.
    fn light(cut: &mut Cut, hex: Hex) {
        for (k, colour) in [(POOL, [30, 60, 130, 255]), (RIM, [90, 220, 250, 255])] {
            for point in rim(hex, k) {
                let (x, y) = cut.at(point);
                for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                    let at = (x as u32 + dx, y as u32 + dy);
                    if at.0 < cut.image.width() && at.1 < cut.image.height() {
                        cut.image.put_pixel(at.0, at.1, Rgba(colour));
                    }
                }
            }
        }
    }

    fn spots(cut: &Cut) -> Option<Vec<Spot>> {
        let mut spots: Vec<Spot> = find(cut)?.iter().map(|i| i.spot).collect();
        spots.sort();
        Some(spots)
    }

    /// The edges [`grid`] looks at were measured apart from the camera.
    #[test]
    fn the_camera_sees_the_edges_between_hexes_where_they_were_measured() {
        let hexes: Vec<Hex> = Hex::all().collect();
        let beside = hexes
            .windows(2)
            .filter(|pair| pair[0].row() == pair[1].row());
        let between = beside.map(|pair| {
            let ([x, a, z], [_, b, _]) = (centre(pair[0]), centre(pair[1]));
            project([x, (a + b) / 2.0, z])
        });
        for ((x, y), (edge_x, edge_y)) in between.zip(grid::edges()) {
            // It's upright, and looked at anywhere along it.
            let on_it = (x - edge_x).abs() < 7.0 && (y - edge_y).abs() < 30.0;
            assert!(on_it, "{x},{y} and {edge_x},{edge_y}");
        }
    }

    /// As measured on the rims of a recorded board: each point, and the green of the pool inside it.
    #[test]
    fn a_lit_rim_is_told_from_the_floor_of_a_real_arena() {
        for (rim, pool) in [
            ([108, 188, 214], 89),
            ([62, 198, 230], 129),
            ([56, 132, 212], 105),
            ([82, 137, 170], 101),
            ([142, 255, 253], 224),
        ] {
            assert!(is_lit(rim, pool), "{rim:?}");
        }
        for (floor, inside) in [
            ([189, 145, 70], 150),
            ([75, 72, 31], 72),
            ([225, 239, 214], 172),
            ([115, 95, 47], 145),
        ] {
            assert!(!is_lit(floor, inside), "{floor:?}");
        }
    }

    #[test]
    fn an_instrument_is_found_on_every_hex_in_any_window() {
        for size in [(3440, 1440), (2560, 1440), (1920, 1080)] {
            for hex in Hex::all() {
                let found = spots(&board(size, &[hex]));
                assert_eq!(found, Some(vec![hex.spot()]), "{size:?}");
            }
        }
        assert_eq!(spots(&board((3440, 1440), &[])), Some(vec![]));
    }

    #[test]
    fn two_are_found_wherever_they_stand() {
        // Unless one of them lights nothing that the other doesn't.
        let alone = |a: Hex, b: Hex| {
            let own = |n: &Hex| *n != b && !around(b).contains(n);
            around(a).iter().any(own)
        };
        let mut missed = Vec::new();
        for a in Hex::all() {
            let after = Hex::all().skip(a.index() + 1);
            for b in after.filter(|&b| alone(a, b) && alone(b, a)) {
                let got = spots(&board((3440, 1440), &[a, b]));
                if got != Some(vec![a.spot(), b.spot()]) {
                    missed.push((a.spot().to_string(), b.spot().to_string(), got));
                }
            }
        }
        assert!(missed.is_empty(), "{missed:?}");
    }

    #[test]
    fn the_grid_of_a_unit_held_says_nothing() {
        let mut cut = board((3440, 1440), &[Hex::at(1, 2)]);
        for hex in Hex::all().filter(|hex| hex.row() >= 2) {
            light(&mut cut, hex);
        }
        assert_eq!(find(&cut), None);
    }
}
