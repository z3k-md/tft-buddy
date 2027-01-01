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
//! ([`Instruments`]).

use std::sync::LazyLock;

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::hexes::{self, COLUMNS, ROWS};
use crate::cut::Cut;
use crate::set;
use crate::state::Spot;

const HEXES: usize = ROWS * COLUMNS;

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

/// The centre of a hex, its row counted from the middle of the board.
fn centre(row: usize, column: usize) -> [f32; 3] {
    let back = (ROWS - 1 - row) as f32;
    let half = if row.is_multiple_of(2) { 0.5 } else { 0.0 };
    let across = FIRST[1] + PITCH * (column as f32 - half);
    [FIRST[0] + ROW * back, across, FIRST[2]]
}

/// Points along a hex's rim, `out` of the way to its corners from its centre.
fn rim(row: usize, column: usize, out: f32) -> impl Iterator<Item = (f32, f32)> {
    let [x, y, z] = centre(row, column);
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
    let points = |h: usize| {
        let (r, c) = (h / COLUMNS, h % COLUMNS);
        rim(r, c, RIM).zip(rim(r, c, POOL)).map(|(a, b)| [a, b])
    };
    (0..HEXES).map(|h| points(h).collect()).collect()
});

/// The hexes next to each.
static AROUND_EACH: LazyLock<Vec<Vec<usize>>> = LazyLock::new(|| {
    let at = |h: usize| centre(h / COLUMNS, h % COLUMNS);
    let next = |a: usize, b: usize| {
        let (a, b) = (at(a), at(b));
        a != b && (a[0] - b[0]).hypot(a[1] - b[1]) < PITCH * 1.1
    };
    let around = |h| (0..HEXES).filter(|&o| next(h, o)).collect();
    (0..HEXES).map(around).collect()
});

/// The colour drawn at a point of the frame, if the cut has it.
fn colour(cut: &Cut, (x, y): (f32, f32)) -> Option<[i32; 3]> {
    let s = cut.screen().scale;
    let px = (cut.meta.frame_width as f32 / 2.0 + x * s).round() - cut.meta.x as f32;
    let py = (y * s).round() - cut.meta.y as f32;
    if px < 0.0 || py < 0.0 {
        return None;
    }
    let p = cut.image.get_pixel_checked(px as u32, py as u32)?;
    Some([p[0], p[1], p[2]].map(i32::from))
}

/// The share of a hex's rim that is lit.
fn lit(cut: &Cut, rim: &Rim) -> f32 {
    let on = |at: &&[(f32, f32); 2]| {
        let (Some([r, g, b]), Some([_, pool, _])) = (colour(cut, at[0]), colour(cut, at[1])) else {
            return false;
        };
        g - r > 25 && b - r > 55 && b > 120 && g - pool > 20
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
    let instrument = |h: usize| Instrument {
        spot: hexes::spot((h / COLUMNS, h % COLUMNS)),
        band: band(cut, h),
    };
    Some(found.into_iter().map(instrument).collect())
}

/// The hexes with instruments on them, by how lit each hex is: up to three that explain the light
/// best. `None` when they leave some of it unexplained.
fn solve(lit: &[f32]) -> Option<Vec<usize>> {
    let says = |l: &f32| ((l - NEITHER) / FULL).clamp(-1.0, 1.0);
    let says: Vec<f32> = lit.iter().map(says).collect();
    let around = |h: usize| AROUND_EACH[h].iter().copied();
    let may = |h: &usize| {
        let on = around(*h).filter(|&n| lit[n] >= LIT).count();
        lit[*h] <= UNLIT && on > 0
    };
    let may: Vec<usize> = (0..HEXES).filter(may).collect();
    // What these explain, if each of them lights enough of the hexes about it.
    let explain = |set: &[usize]| -> Option<f32> {
        let mut by = [0u8; HEXES];
        for &h in set {
            around(h).for_each(|n| by[n] += 1);
        }
        set.iter().for_each(|&h| by[h] = 0);
        for &h in set {
            let near = || around(h).filter(|&n| by[n] > 0);
            let on = near().filter(|&n| lit[n] >= LIT).count();
            let alone: f32 = near().filter(|&n| by[n] == 1).map(|n| says[n]).sum();
            if (on as f32) < AROUND * near().count() as f32 || alone < ALONE {
                return None;
            }
        }
        let lights: f32 = (0..HEXES).filter(|&h| by[h] > 0).map(|h| says[h]).sum();
        Some(lights - EXPLAINS * set.len() as f32)
    };
    let mut best: (f32, Vec<usize>) = (0.0, Vec::new());
    let mut try_with = |set: &[usize]| {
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
    let lights =
        |h: usize| !found.contains(&h) && found.iter().any(|&f| AROUND_EACH[f].contains(&h));
    let stray = (0..HEXES).filter(|&h| lit[h] > LIT && !lights(h)).count();
    (stray <= STRAY).then_some(found)
}

/// How much of a band of teal cloth lies across what stands on a hex, in percent: the share of the
/// fullest strip, level or leaning a little, that is teal.
fn band(cut: &Cut, h: usize) -> u8 {
    const HALF: i32 = 62;
    const HIGH: i32 = 9;
    let (x, y) = project(centre(h / COLUMNS, h % COLUMNS));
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

/// The instruments as followed through a match.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Instruments {
    held: Vec<Held>,
    /// For how long fewer have been in sight than are held, ms, while they are.
    fewer_ms: Option<u64>,
    /// When the last board was read, Unix ms.
    board_ms: u64,
}

#[derive(Debug, Clone, PartialEq)]
struct Held {
    spot: Spot,
    /// Its band of cloth over the looks at it on this spot: their sum, and how many.
    band: (u32, u32),
}

/// How long fewer instruments must be in sight before the others are gone: their light goes out as
/// a fight starts, a moment before the board looks like a fight's.
const GONE_MS: u64 = 1_500;
/// The most that one board counts for, ms: a fight may lie between it and the one before.
const LOOK_MS: u64 = 500;

impl Instruments {
    /// Takes what a planning board read at `t_ms` shows of them. Says whether another read of the
    /// same board would say more.
    pub fn see(&mut self, read: Option<&[Instrument]>, t_ms: u64) -> bool {
        let look_ms = t_ms.saturating_sub(self.board_ms).min(LOOK_MS);
        self.board_ms = t_ms;
        let fewer_ms = self.fewer_ms.take().map_or(0, |ms| ms + look_ms);
        let Some(read) = read else { return false };
        if read.len() < self.held.len() && fewer_ms < GONE_MS {
            self.fewer_ms = Some(fewer_ms);
            return true;
        }
        let was = std::mem::take(&mut self.held);
        let held = |i: &Instrument| {
            let before = was.iter().find(|h| h.spot == i.spot);
            let (sum, looks) = before.map_or((0, 0), |h| h.band);
            Held {
                spot: i.spot,
                band: (sum + u32::from(i.band), looks + 1),
            }
        };
        self.held = read.iter().map(held).collect();
        false
    }

    /// Each instrument as the catalog has them, by summon id. The game picks which come, and all do
    /// the same for the hexes about them, so they are told apart only as far as the catalog does:
    /// with two there, the one with the most cloth across it is the second, the pan flute.
    pub fn placed(&self) -> Vec<(&'static str, Spot)> {
        let summons = &set::catalog().summons;
        let ids = summons.iter().filter(|s| s.empowers_adjacent);
        let mut held: Vec<&Held> = self.held.iter().collect();
        let cloth = |h: &&Held| h.band.0 as f32 / h.band.1.max(1) as f32;
        held.sort_by(|a, b| cloth(a).total_cmp(&cloth(b)));
        ids.map(|s| s.id.as_str())
            .zip(held.iter().map(|h| h.spot))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use image::Rgba;

    use super::*;
    use crate::pipelines::board::paint;

    const FLUTE: &str = "TFT19_Panflute";

    /// The board of a frame this size, with every hex about these lit.
    fn board(size: (u32, u32), instruments: &[usize]) -> Cut {
        let mut cut = paint::floor(size);
        for &i in instruments {
            for &h in &AROUND_EACH[i] {
                if !instruments.contains(&h) {
                    light(&mut cut, h);
                }
            }
        }
        cut
    }

    /// Lights a hex: its rim bright, the pool inside it dark.
    fn light(cut: &mut Cut, h: usize) {
        let s = cut.screen().scale;
        let rim = |k: f32| rim(h / COLUMNS, h % COLUMNS, k).collect::<Vec<_>>();
        for (k, colour) in [(POOL, [30, 60, 130, 255]), (RIM, [90, 220, 250, 255])] {
            for (x, y) in rim(k) {
                let x = cut.meta.frame_width as f32 / 2.0 + x * s - cut.meta.x as f32;
                let y = y * s - cut.meta.y as f32;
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

    fn spot_of(h: usize) -> Spot {
        hexes::spot((h / COLUMNS, h % COLUMNS))
    }

    #[test]
    fn an_instrument_is_found_on_every_hex_in_any_window() {
        for size in [(3440, 1440), (2560, 1440), (1920, 1080)] {
            for h in 0..HEXES {
                assert_eq!(
                    spots(&board(size, &[h])),
                    Some(vec![spot_of(h)]),
                    "{size:?}"
                );
            }
        }
        assert_eq!(spots(&board((3440, 1440), &[])), Some(vec![]));
    }

    #[test]
    fn two_are_found_wherever_they_stand() {
        // Unless one of them lights nothing that the other doesn't.
        let alone = |a: usize, b: usize| {
            let other = |n: &&usize| **n != b && !AROUND_EACH[b].contains(n);
            AROUND_EACH[a].iter().filter(other).count() > 0
        };
        let mut missed = Vec::new();
        for a in 0..HEXES {
            for b in (a + 1..HEXES).filter(|&b| alone(a, b) && alone(b, a)) {
                let got = spots(&board((3440, 1440), &[a, b]));
                if got != Some(vec![spot_of(a), spot_of(b)]) {
                    missed.push((spot_of(a).to_string(), spot_of(b).to_string(), got));
                }
            }
        }
        assert!(missed.is_empty(), "{missed:?}");
    }

    #[test]
    fn the_grid_of_a_unit_held_says_nothing() {
        let mut cut = board((3440, 1440), &[9]);
        for h in 14..HEXES {
            light(&mut cut, h);
        }
        assert_eq!(find(&cut), None);
    }

    #[test]
    fn an_instrument_out_of_sight_for_a_moment_is_still_there() {
        let at = |row, column, band| Instrument {
            spot: hexes::spot((row, column)),
            band,
        };
        let mut i = Instruments::default();
        assert!(!i.see(Some(&[at(1, 1, 18), at(1, 2, 60)]), 1_000));
        let both = i.placed();
        assert_eq!(both[1], (FLUTE, hexes::spot((1, 2))));
        assert_eq!(both[0].1, hexes::spot((1, 1)));
        // The grid of a held unit, then the light gone as a fight starts.
        assert!(!i.see(None, 2_000));
        assert!(i.see(Some(&[]), 3_000));
        assert_eq!(i.placed(), both);
        // Moved: at once. Gone: once it has been for a while.
        assert!(!i.see(Some(&[at(1, 1, 18), at(3, 5, 60)]), 3_500));
        assert_eq!(i.placed()[1], (FLUTE, hexes::spot((3, 5))));
        let mut one_at = |t_ms| i.see(Some(&[at(1, 1, 18)]), t_ms);
        assert!((5_000..5_000 + GONE_MS).step_by(100).all(&mut one_at));
        assert!(!one_at(5_000 + GONE_MS));
        assert_eq!(i.placed().len(), 1);
    }

    #[test]
    fn a_short_look_says_nothing_of_one_after_a_fight() {
        let one = Instrument {
            spot: hexes::spot((1, 1)),
            band: 18,
        };
        let mut i = Instruments::default();
        i.see(Some(&[one]), 1_000);
        // The light goes out as a fight starts, and isn't up yet as the board is back.
        assert!(i.see(Some(&[]), 2_000));
        assert!(i.see(Some(&[]), 42_000));
        // A unit picked up in between lights the whole grid.
        assert!(!i.see(None, 42_500));
        assert!(i.see(Some(&[]), 44_000));
        assert_eq!(i.placed().len(), 1);
    }
}
