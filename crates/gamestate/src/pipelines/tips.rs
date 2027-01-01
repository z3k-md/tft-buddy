//! A trait's tooltip: its name, what it does and the portraits of everyone with it. It opens beside
//! the trait list, or beside a unit's panel ([`super::unit_panel`]), when the mouse is over the
//! trait there.
//!
//! Only the portraits are read, for Collab's: they are the champions that have it this game. They
//! stand five to a row, each in a frame of its cost's colour on the tooltip's dark shade, so a row
//! of them is a band as high as a frame with nothing but shade above and below. Who each one is
//! comes from its picture ([`Faces`]), whether it's in colour (the player has it) or grey.

use std::ops::{Range, RangeInclusive};

use buddy_vision::Frame as Pixels;
use image::{Rgba, RgbaImage};

use crate::cut::{Cut, Region};
use crate::faces::{Faces, SIDE};
use crate::layout::Px;
use crate::pipeline::Pipeline;
use crate::pixel::brightest;
use crate::state::Reading;

// Reference units, x from the tooltip's left edge.

/// The first portrait's frame, how wide a frame is, and the pitch both ways.
const FRAME_X: u32 = 25;
const FRAME: u32 = 66;
const PITCH: u32 = 77;
const COLUMNS: u32 = 5;
/// How thick a frame is.
const RIM: u32 = (FRAME - SIDE as u32) / 2;
/// How high a row of portraits looks: a frame may fade out at its lower end, and a lock hang over
/// its top.
const BAND: RangeInclusive<u32> = FRAME - 8..=FRAME + 8;
/// How far off its pitch a row may be.
const OFF_PITCH: u32 = 12;
/// The brightest a pixel of the tooltip behind them is, its faint picture included. A frame's
/// lower end is hardly brighter.
const SHADE: u8 = 44;
/// The most brighter pixels in a line across the first column between two rows.
const SPECKS: usize = 2;
/// The least share of a frame's side that is brighter.
const FRAMED: f32 = 0.5;

/// How far into its region a box's left edge may be: it isn't always put on the same pixel.
const EDGE_WITHIN: f32 = 16.0;
/// The least of the edge in sight: the lowest tooltips are taller. In a region that's lower than
/// that, this much of it: a lock may hang over a panel's corner.
const EDGE_H: f32 = 240.0;
const EDGE_SHARE: f32 = 0.85;
/// Every so much of it is looked at.
const EDGE_STEP: f32 = 4.0;

/// The left edge of a tooltip or a unit's panel.
pub struct Edge {
    pub x: u32,
    /// Its longest stretch that shows: from the top down to where something bright shines through.
    pub y: Range<u32>,
}

/// The edge of the tooltip or panel that's open where `area` of the image is, if one is. `s` is
/// the pixels in a reference unit. Cheap: a few thousand pixels.
pub fn edge<'a>(image: impl Into<Pixels<'a>>, area: Px, s: f32) -> Option<Edge> {
    let image = image.into();
    let step = ((EDGE_STEP * s).round() as u32).max(1);
    let longest = |x: u32| {
        let (mut longest, mut from) = (0..0, area.y);
        for y in (area.y..area.y + area.h).step_by(step as usize) {
            if !is_bronze(image.get_pixel(x, y)) {
                from = y + step;
            } else if y + step - from > longest.len() as u32 {
                longest = from..y + step;
            }
        }
        longest
    };
    let within = ((EDGE_WITHIN * s) as u32).min(area.w);
    let edges = (area.x..area.x + within).map(|x| Edge { x, y: longest(x) });
    let least = (EDGE_H * s).min(EDGE_SHARE * area.h as f32);
    edges
        .max_by_key(|e| e.y.len())
        .filter(|e| e.y.len() as f32 >= least)
}

/// The bronze line around the game's tooltips and panels, its lit side and its shaded one.
fn is_bronze(p: &Rgba<u8>) -> bool {
    let [r, g, b, _] = p.0.map(i32::from);
    (76..=145).contains(&r) && (0..=32).contains(&(r - g)) && (20..=60).contains(&(g - b))
}

pub struct TipPipeline {
    /// [`Region::TraitTip`] or [`Region::UnitTip`].
    pub region: Region,
}

impl Pipeline for TipPipeline {
    fn region(&self) -> Region {
        self.region
    }

    fn read(&mut self, cut: &Cut) -> Reading {
        let image = cut.in_units();
        let (w, h) = image.dimensions();
        let edge = edge(&image, Px { x: 0, y: 0, w, h }, 1.0);
        let portraits = edge.map(|edge| portraits(&image, &edge));
        let portraits = portraits.filter(|p| !p.is_empty());
        match self.region {
            Region::UnitTip => Reading::UnitTip { portraits },
            _ => Reading::TraitTip { portraits },
        }
    }
}

/// Everyone in the tooltip with this edge: `None` for one who isn't known.
fn portraits(image: &RgbaImage, edge: &Edge) -> Vec<Option<String>> {
    let mut found = Vec::new();
    for top in rows(image, edge) {
        let bottom = (top + FRAME).min(image.height());
        for column in 0..COLUMNS {
            let x = edge.x + FRAME_X + PITCH * column;
            let framed = |&y: &u32| (x..x + RIM).any(|x| is_lit(image, x, y));
            let side = (top..bottom).filter(framed).count();
            if (side as f32) < FRAMED * FRAME as f32 {
                break;
            }
            let who = Faces::bundled().who(image, (x + RIM) as i32, (top + RIM) as i32);
            found.push(who.map(str::to_owned));
        }
    }
    found
}

fn is_lit(image: &RgbaImage, x: u32, y: u32) -> bool {
    brightest(image.get_pixel(x, y)) > SHADE
}

/// The top of each row of portraits, by its first one.
fn rows(image: &RgbaImage, edge: &Edge) -> Vec<u32> {
    let (x0, x1) = (edge.x + FRAME_X - 8, edge.x + FRAME_X + FRAME);
    if x1 > image.width() {
        return Vec::new();
    }
    let bare = |y: u32| {
        let specks = (x0..x1).filter(|&x| is_lit(image, x, y));
        specks.take(SPECKS + 1).count() <= SPECKS
    };
    let mut rows: Vec<u32> = Vec::new();
    let mut from = edge.y.start;
    for y in edge.y.start..image.height() {
        if !bare(y) {
            continue;
        }
        let top = from.max(y.saturating_sub(FRAME));
        let follows = |last: &u32| top.abs_diff(last + PITCH) < OFF_PITCH;
        if BAND.contains(&(y - from)) && rows.last().is_none_or(follows) {
            rows.push(top);
        }
        from = y + 1;
    }
    rows
}

#[cfg(test)]
mod tests {
    use image::imageops;

    use super::*;
    use crate::ingress::Ingress;
    use crate::testing::fill;

    const GROUP: [&str; 6] = [
        "DA_Gnar19",
        "DA_Gragas19",
        "DA_Renekton19",
        "DA_KSante19",
        "DA_Mel19",
        "DA_Sona19",
    ];

    /// A 1440-pixel-tall frame with a tooltip of `ids` whose edge is at `left`.
    fn frame(left: u32, top: u32, ids: &[&str]) -> RgbaImage {
        let mut frame = RgbaImage::from_pixel(3440, 1440, Rgba([120, 150, 160, 255]));
        fill(&mut frame, left, top, 440, 700, [95, 82, 50]);
        fill(&mut frame, left + 4, top + 4, 432, 692, [8, 18, 22]);
        // A few lines of text.
        for line in 0..4 {
            fill(
                &mut frame,
                left + 24,
                top + 60 + 40 * line,
                300,
                22,
                [230; 3],
            );
        }
        for (i, id) in (0..).zip(ids) {
            let x = left + FRAME_X + PITCH * (i % COLUMNS);
            let y = top + 530 + PITCH * (i / COLUMNS);
            fill(&mut frame, x, y, FRAME, FRAME, [20, 150, 80]);
            let face = Faces::bundled().drawn(id);
            imageops::replace(&mut frame, &face, (x + RIM).into(), (y + RIM).into());
        }
        frame
    }

    fn read(frame: &RgbaImage, region: Region) -> Option<Vec<Option<String>>> {
        let cuts = Ingress::new().cut(frame, 1);
        let cut = cuts.iter().find(|c| c.region() == region)?;
        match (TipPipeline { region }).read(cut) {
            Reading::TraitTip { portraits } | Reading::UnitTip { portraits } => portraits,
            r => panic!("{r:?}"),
        }
    }

    fn known(ids: &[&str]) -> Option<Vec<Option<String>>> {
        Some(ids.iter().map(|id| Some((*id).to_owned())).collect())
    }

    #[test]
    fn everyone_in_a_tooltip_is_read_on_either_side_at_any_size() {
        for (region, left, top) in [(Region::TraitTip, 335, 520), (Region::UnitTip, 2661, 230)] {
            let frame = frame(left, top, &GROUP);
            assert_eq!(read(&frame, region), known(&GROUP));
            for (w, h) in [(2580, 1080), (5160, 2160)] {
                let frame = imageops::resize(&frame, w, h, imageops::FilterType::Triangle);
                assert_eq!(read(&frame, region), known(&GROUP), "{w}x{h}");
            }
        }
    }

    #[test]
    fn a_lock_over_a_portrait_hides_nothing_and_a_covered_one_is_unknown() {
        let mut frame = frame(335, 400, &GROUP);
        let second_row = (335 + FRAME_X, 400 + 530 + PITCH);
        fill(
            &mut frame,
            second_row.0 + 44,
            second_row.1 - 6,
            26,
            26,
            [0; 3],
        );
        fill(
            &mut frame,
            second_row.0 + 50,
            second_row.1 - 6,
            12,
            20,
            [200; 3],
        );
        assert_eq!(read(&frame, Region::TraitTip), known(&GROUP));
        fill(&mut frame, 335 + FRAME_X + 5, 400 + 535, 50, 50, [90; 3]);
        let shown = read(&frame, Region::TraitTip).expect("a tooltip");
        assert_eq!(shown[0], None);
        assert_eq!(shown[1..], known(&GROUP).unwrap()[1..]);
    }

    #[test]
    fn a_band_at_the_very_bottom_is_looked_at_only_as_far_as_the_image_goes() {
        let mut image = RgbaImage::from_pixel(456, 1060, Rgba([8, 18, 22, 255]));
        fill(&mut image, FRAME_X, 1000, FRAME, 58, [20, 150, 80]);
        let edge = Edge { x: 0, y: 0..1060 };
        assert_eq!(portraits(&image, &edge), [None]);
    }

    #[test]
    fn nothing_is_cut_without_a_tooltip() {
        for shade in [[8, 18, 22], [95, 82, 50], [200, 200, 200]] {
            let mut frame = RgbaImage::from_pixel(3440, 1440, Rgba([120, 150, 160, 255]));
            // As low as no tooltip is.
            fill(&mut frame, 335, 600, 440, 200, shade);
            assert_eq!(read(&frame, Region::TraitTip), None);
        }
    }
}
