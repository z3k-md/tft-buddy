//! The player's augments: a strip of icons over the item bench on the left of their board.
//!
//! The strip is a dark plate, always the same shade and hung by its middle, with a cell for each
//! augment in the order they came: usually up to three, and more when one gives another. It's
//! drawn in the window's own pixels, and the arena shows around it but never through it. So the
//! plate is found by its rim, for each number of cells it could have. One that goes on past where
//! it should end has something over the rest of it, and isn't read.
//!
//! An icon is named by its colour and its picture ([`Pack`]). One like none in the pack is kept
//! without a name: a new augment, or one with something over it.
//!
//! A cut can't tell augments that share an icon apart, so its reading, and a case's, has the name of
//! the icon's first ([`crate::augments::Icon::name`]). The game state goes by the round.

mod near;

use image::imageops::crop_imm;
use image::{Rgba, RgbaImage};

use crate::augments::{PLATE, Pack, SIDE, colour};
use crate::correlation::Picture;
use crate::cut::{Cut, Region};
use crate::layout::{AUGMENT_CELL, AUGMENT_MIDDLE, AUGMENT_TOP, AUGMENTS, MAX_AUGMENTS};
use crate::pipeline::Pipeline;
use crate::pixel::luma;
use crate::state::{Augment, Reading};

/// Where the plate hangs in the cut: its middle, its top, and its rim's first and last rows.
const MIDDLE: f32 = AUGMENT_MIDDLE - AUGMENTS.x;
const TOP: i32 = (AUGMENT_TOP - AUGMENTS.y) as i32;
const ROWS: [i32; 2] = [TOP + 1, TOP + AUGMENT_CELL as i32 - 2];
/// How far a channel may be from the plate's shade.
const SHADE: u8 = 12;
/// The least share of the plate's rim in its shade: an icon or two reach it.
const RIM: f32 = 0.8;
/// How far beside the plate to look for more of it: down whole columns, and along its rim, as an
/// icon may reach either. The share of one in its shade that is more: a strip cut short by something
/// over it, one that isn't where the player's own board has it, or no strip.
const BESIDE: [i32; 3] = [2, 3, 4];
const ALONG: i32 = 14;
const MORE: f32 = 0.8;
/// How far off its middle the plate may be, reference units.
const SLACK: i32 = 4;

/// Icons looked at closely, of those most like the cell as it stands.
const CLOSE: usize = 12;
/// How alike a cell and its icon are at least, and how much more than the next. In six recorded
/// matches the right icon never came under 0.76, nor a wrong one over 0.47.
const LIKE: f32 = 0.65;
const CLEAR: f32 = 0.03;

#[derive(Default)]
pub struct AugmentsPipeline;

impl Pipeline for AugmentsPipeline {
    fn region(&self) -> Region {
        Region::Augments
    }

    fn read(&mut self, cut: &Cut) -> Reading {
        Reading::Augments {
            augments: read(&cut.in_units()),
        }
    }
}

/// The strip's augments, left to right, or `None` when it isn't there or something covers it.
fn read(image: &RgbaImage) -> Option<Vec<Augment>> {
    let plate = Plate::find(image)?;
    (0..plate.cells)
        .map(|cell| {
            let (x, y) = plate.icon(cell);
            augment(image, x.try_into().ok()?, y.try_into().ok()?)
        })
        .collect()
}

/// The plate behind a strip: its left edge, and how many cells it has.
struct Plate {
    left: f32,
    cells: usize,
}

impl Plate {
    fn find(image: &RgbaImage) -> Option<Self> {
        (1..=MAX_AUGMENTS).rev().find_map(|cells| {
            // The nearest to its place of those that fit best.
            let places = (0..=SLACK).flat_map(|off| [off, -off]);
            let plates = places.map(|off| {
                let left = MIDDLE - cells as f32 * AUGMENT_CELL / 2.0 + off as f32;
                let plate = Self { left, cells };
                (shaded(image, plate.rim()), plate)
            });
            let (rim, plate) = plates.reduce(|a, b| if b.0 > a.0 { b } else { a })?;
            (rim >= RIM && plate.is_whole(image)).then_some(plate)
        })
    }

    /// Its first and last columns.
    fn columns(&self) -> [i32; 2] {
        let right = self.left + self.cells as f32 * AUGMENT_CELL;
        [self.left.round() as i32, right.round() as i32 - 1]
    }

    fn rim(&self) -> impl Iterator<Item = (i32, i32)> {
        let [left, right] = self.columns();
        let rows = (left..=right).flat_map(|x| ROWS.map(|y| (x, y)));
        rows.chain(column(left + 1)).chain(column(right - 1))
    }

    /// Whether it ends where it should, on both sides.
    fn is_whole(&self, image: &RgbaImage) -> bool {
        let [left, right] = self.columns();
        [(left, -1), (right, 1)].into_iter().all(|(edge, way)| {
            let along = (2..=ALONG).flat_map(|by| ROWS.map(|y| (edge + way * by, y)));
            let beside = BESIDE.map(|by| column(edge + way * by));
            shaded(image, along) < MORE && beside.into_iter().all(|c| shaded(image, c) < MORE)
        })
    }

    /// The corner of a cell's picture.
    fn icon(&self, cell: usize) -> (i32, i32) {
        let middle = self.left + (cell as f32 + 0.5) * AUGMENT_CELL;
        let x = (middle - SIDE as f32 / 2.0).round() as i32;
        (x, TOP + (AUGMENT_CELL as i32 - SIDE as i32) / 2)
    }
}

fn column(x: i32) -> impl Iterator<Item = (i32, i32)> {
    (ROWS[0]..=ROWS[1]).map(move |y| (x, y))
}

/// The share of these places in the plate's shade; none past the image's edge is.
fn shaded(image: &RgbaImage, places: impl Iterator<Item = (i32, i32)>) -> f32 {
    let (mut all, mut plate) = (0, 0);
    places.for_each(|(x, y)| {
        all += 1;
        let at = u32::try_from(x).ok().zip(u32::try_from(y).ok());
        let pixel = at.and_then(|(x, y)| image.get_pixel_checked(x, y));
        plate += i32::from(pixel.is_some_and(is_plate));
    });
    plate as f32 / all as f32
}

fn is_plate(p: &Rgba<u8>) -> bool {
    (0..3).all(|c| p[c].abs_diff(PLATE[c]) <= SHADE)
}

/// The augment whose picture has its corner at `(x, y)`; `None` when there's no icon there, so it's
/// no strip.
fn augment(image: &RgbaImage, x: u32, y: u32) -> Option<Augment> {
    let square = crop_imm(image, x, y, SIDE, SIDE).to_image();
    let colour = colour(square.pixels())?;
    let seen = Picture::new(square.pixels().map(luma))?;

    let pack = Pack::bundled();
    let of_colour = (0..pack.icons.len()).filter(|&i| pack.icons[i].colour == colour);
    let likeness = |i: usize| (seen.likeness(&pack.icons[i].picture), i);
    let mut icons: Vec<(f32, usize)> = of_colour.map(likeness).collect();
    let likest_first = |a: &(f32, usize), b: &(f32, usize)| b.0.total_cmp(&a.0);
    icons.sort_by(likest_first);
    icons.truncate(CLOSE);
    let pictures: Vec<&Picture> = icons.iter().map(|&(_, i)| &pack.icons[i].picture).collect();
    let best = near::best(image, x, y, &pictures)?;
    for ((like, _), best) in icons.iter_mut().zip(best) {
        *like = best;
    }
    icons.sort_by(likest_first);
    let next = icons.get(1).map_or(0.0, |i| i.0);
    let named = icons
        .first()
        .filter(|(like, _)| *like >= LIKE && like - next >= CLEAR);
    Some(named.map_or_else(Augment::unknown, |&(_, i)| Augment::of(i, None)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::augments::Tier;

    const ARENA: Rgba<u8> = Rgba([92, 74, 60, 255]);

    /// An icon's brightness, as bundled.
    fn brightness(icon: usize) -> &'static [u8] {
        let side = (SIDE * SIDE) as usize;
        &include_bytes!("../../augments.bin")[icon * side..][..side]
    }

    /// A strip of the pack's icons, drawn by their pictures in their colours.
    fn strip(icons: &[usize]) -> RgbaImage {
        let mut image = RgbaImage::from_pixel(AUGMENTS.w as u32, AUGMENTS.h as u32, ARENA);
        let pack = Pack::bundled();
        let left = AUGMENT_MIDDLE - AUGMENTS.x - icons.len() as f32 * AUGMENT_CELL / 2.0;
        let wide = (icons.len() as f32 * AUGMENT_CELL).round() as u32;
        let [r, g, b] = PLATE;
        for y in 0..AUGMENT_CELL as u32 {
            for x in 0..wide {
                let at = (left.round() as u32 + x, TOP as u32 + y);
                image.put_pixel(at.0, at.1, Rgba([r, g, b, 255]));
            }
        }
        for (n, &i) in icons.iter().enumerate() {
            let x0 = left + (n as f32 + 0.5) * AUGMENT_CELL - SIDE as f32 / 2.0;
            let y0 = TOP + (AUGMENT_CELL as i32 - SIDE as i32) / 2;
            let ink = match pack.icons[i].colour {
                Tier::Gold => [1.05, 1.0, 0.3],
                Tier::Silver => [0.8, 1.05, 1.1],
                Tier::Prismatic => [1.05, 0.95, 1.2],
            };
            for (at, luma) in brightness(i).iter().enumerate() {
                let (x, y) = (at as u32 % SIDE, at as u32 / SIDE);
                let shade = |c: usize| {
                    let over = (f32::from(*luma) - 30.0).max(0.0) * ink[c];
                    (f32::from(PLATE[c]) + over).min(255.0) as u8
                };
                let p = Rgba([shade(0), shade(1), shade(2), 255]);
                image.put_pixel(x0.round() as u32 + x, y0 as u32 + y, p);
            }
        }
        image
    }

    fn names(image: &RgbaImage) -> Option<Vec<Option<String>>> {
        Some(read(image)?.into_iter().map(|a| a.name).collect())
    }

    fn name(i: usize) -> Option<String> {
        Some(Pack::bundled().icons[i].name().to_string())
    }

    #[test]
    fn every_icon_reads_as_itself() {
        let count = Pack::bundled().icons.len();
        for i in 0..count {
            // Beside others, so every place in the strip is tried.
            let icons = [i, (i + 1) % count, (i + 2) % count];
            assert_eq!(names(&strip(&icons)), Some(icons.map(name).to_vec()));
        }
    }

    #[test]
    fn a_strip_is_as_long_as_it_has_augments() {
        for n in 1..=MAX_AUGMENTS {
            let icons: Vec<usize> = (10..10 + n).collect();
            let want: Vec<_> = icons.iter().map(|&i| name(i)).collect();
            assert_eq!(names(&strip(&icons)), Some(want), "{n}");
        }
    }

    #[test]
    fn a_covered_strip_or_a_bare_arena_is_no_strip() {
        let (w, h) = (AUGMENTS.w as u32, AUGMENTS.h as u32);
        assert_eq!(names(&RgbaImage::from_pixel(w, h, ARENA)), None);
        let [r, g, b] = PLATE;
        let dark = RgbaImage::from_pixel(w, h, Rgba([r, g, b, 255]));
        assert_eq!(names(&dark), None, "all plate");
        // Something over the last cell, whole or in part.
        for x0 in [186, 200] {
            let mut image = strip(&[1, 2, 3]);
            for y in 0..h {
                (x0..w).for_each(|x| image.put_pixel(x, y, ARENA));
            }
            assert_eq!(names(&image), None, "from {x0}");
        }
        // On another player's board, whose it is isn't sure.
        let own = strip(&[1, 2, 3]);
        let away = RgbaImage::from_fn(w, h, |x, y| {
            *own.get_pixel_checked(x.wrapping_sub(18), y)
                .unwrap_or(&ARENA)
        });
        assert_eq!(names(&away), None, "another board's");
        // A plate with nothing in it.
        let mut image = strip(&[1]);
        let (y0, side) = (TOP as u32, AUGMENT_CELL as u32);
        for y in y0..y0 + side {
            for x in 136..186 {
                image.put_pixel(x, y, Rgba([r, g, b, 255]));
            }
        }
        assert_eq!(names(&image), None, "an empty plate");
    }

    #[test]
    fn an_icon_the_pack_lacks_has_no_name() {
        let mut image = strip(&[4, 5]);
        // A gold block where the second icon was.
        for y in TOP + 12..TOP + 34 {
            for x in 172..200 {
                image.put_pixel(x, y as u32, Rgba([230, 200, 60, 255]));
            }
        }
        assert_eq!(names(&image), Some(vec![name(4), None]));
    }
}
