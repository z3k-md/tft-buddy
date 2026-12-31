use super::badge::{DISC_R, Disc, SHADOW_R};
use super::list::{CREAM, List, Row};
use crate::pixel::{self, luma_fast};
use crate::roster::Look;

// In reference units, as the list's.
/// The left edge of a name's spot, its width, and how far it reaches either side of the row's line: the name ends just left of the HP box and starts
/// anywhere left of that, past the left edge of the rows' spots for a long one, and its letters,
/// accents and tails stay inside.
const X: f32 = -78.0;
const W: usize = 236;
const UP: f32 = 13.0;
const DOWN: f32 = 11.0;
/// Where a name's last letter ends in its spot: a text that ends elsewhere is a popup's over it.
const END: std::ops::RangeInclusive<usize> = 226..=235;
/// Where the plate behind a name is looked at, clear of its letters, to tell where it ends, and
/// the brightest it gets: it dims whatever scene is behind it.
const PLATE_Y: f32 = 13.0;
const PLATE_MAX_LUMA: f32 = 110.0;

/// The ink in the spot of a row's name, with what a badge covers hidden. A pixel of it is a
/// reference unit whatever the window's size, so a player's picture still fits after the window
/// changes. `None` when what's there is no name: a popup over the row.
pub fn look(list: &List, row: &Row) -> Option<Look> {
    let (w, h) = (W, (UP + DOWN) as usize);
    let (image, u) = (list.image, list.u);
    let cream = list.cream(row);
    let badge = Disc::over(list, row.y, row.dx);
    // Where its first pixel starts, on a whole pixel: names are drawn on them.
    let x0 = list.x(X + row.dx).round();
    let y0 = (row.y - UP * u).round();
    let point = |x: usize, y: f32| (x0 + (x as f32 + 0.5) * u - 0.5, y0 + (y + 0.5) * u - 0.5);
    let light = |x: usize, y: f32| {
        let (x, y) = point(x, y);
        pixel::sample(image, x, y, u, &|_, _| false).map(|v| v * 255.0)
    };
    // The plate runs left from the HP box to a little past the name: left of its end is the
    // scene, however bright, and no name.
    let plate =
        |x: usize| light(x, UP + PLATE_Y).is_none_or(|l| l <= PLATE_MAX_LUMA * cream / CREAM);
    let start = (0..w).rfind(|&x| !plate(x)).map_or(0, |x| x + 1);
    let ink = |l: f32| ((l / cream - 0.5) / 0.4 * 255.0).clamp(0.0, 255.0) as u8;
    // At 1440 pixels tall each point is a pixel, so its ink goes by its luma alone.
    let inks: Option<[u8; 256]> =
        (u == 1.0).then(|| std::array::from_fn(|l| ink(l as f32 / 255.0 * 255.0)));
    let mut out = Look {
        w,
        h,
        ink: vec![0; w * h],
        seen: vec![0; w * h],
        hidden: vec![true; w * h],
    };
    for i in 0..w * h {
        let (x, y) = (i % w, (i / w) as f32);
        let near_badge = |r: f32| {
            badge.is_some_and(|badge| {
                let (x, y) = point(x, y);
                badge.reaches(x.round(), y.round(), r)
            })
        };
        if near_badge(DISC_R) {
            continue;
        }
        let ink = if let Some(inks) = &inks {
            pixel::at(image, x0 + x as f32, y0 + y).map(|p| inks[luma_fast(p) as usize])
        } else {
            light(x, y).map(ink)
        };
        let Some(ink) = ink else { continue };
        out.hidden[i] = false;
        out.seen[i] = if near_badge(SHADOW_R) { 0 } else { 255 };
        if x >= start {
            out.ink[i] = ink;
        }
    }
    let end = out.end();
    end.is_none_or(|x| END.contains(&x)).then_some(out)
}
