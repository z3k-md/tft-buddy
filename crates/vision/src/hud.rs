//! Where the shop is on screen: the search for the bottom HUD by its cards' and buttons' edges, and
//! the lock on the place it's found at.

use std::ops::Range;
use std::time::{Duration, Instant};

use image::RgbaImage;

use crate::band::Band;
use crate::enlarge::level;
use crate::layout::{self, Px, Region, SHOP_SLOTS, Screen};
use crate::{Bbox, wide};

/// Where the bottom HUD sits in a whole frame: reference units right of the window's centre, or
/// `None` when no shop is on screen. Cheap: one pass of edge sums along the shop row.
pub fn hud_offset(frame: &RgbaImage) -> Option<f32> {
    let _span = buddy_perf::span("shop.hud_offset");
    hud_offset_in(Band {
        img: frame,
        top: 0,
        height: frame.height(),
    })
}

/// How far the bottom HUD is drawn from where the layout puts it, in reference units, or `None`
/// when no shop is on screen.
fn hud_offset_in(img: Band<'_>) -> Option<f32> {
    let screen = Screen::new(img.width(), img.height);
    let px = EdgeColumns::of(&screen)?.measure(img).find(img)?;
    Some(px / screen.scale)
}

/// Where the shop's vertical edges are looked for in a frame.
struct EdgeColumns {
    screen: Screen,
    /// The rows they are measured over, every third.
    rows: Range<u32>,
    /// The columns the layout puts the cards' edges (and the Buy XP and Reroll buttons') at.
    layout: Vec<f32>,
}

impl EdgeColumns {
    fn of(screen: &Screen) -> Option<Self> {
        if screen.width < 3 {
            return None;
        }
        let card = layout::shop_card(0);
        let y0 = screen.units(card.y + 10.0) as u32;
        let y1 = (screen.units(card.y + card.h - 10.0) as u32).min(screen.height);
        if y1 <= y0 {
            return None;
        }
        let cards = (0..SHOP_SLOTS).flat_map(|i| {
            let c = layout::shop_card(i);
            [c.x, c.x + c.w]
        });
        let layout = cards
            .chain(HUD_BUTTON_EDGES.iter().map(|e| card.x + e))
            .map(|e| screen.centre_x() + screen.units(e))
            .collect();
        Some(Self {
            screen: *screen,
            rows: y0..y1,
            layout,
        })
    }

    /// The mean horizontal luma step into each of `columns` from the one left of it.
    fn steps(&self, img: Band<'_>, columns: Range<u32>) -> Vec<f32> {
        let mut steps = vec![0f32; columns.len()];
        let mut rows = 0.0;
        // A row's lumas after the one left of it, then their steps: each a loop the compiler does
        // several pixels of at once.
        let mut row = Vec::with_capacity(columns.len() + 1);
        let before = columns.start.saturating_sub(1);
        for y in self.rows.clone().step_by(3) {
            row.clear();
            img.push_lumas(before..before + 1, y, &mut row);
            img.push_lumas(columns.clone(), y, &mut row);
            add_steps(&mut steps, &row);
            rows += 1.0;
        }
        steps.iter_mut().for_each(|s| *s /= rows);
        steps
    }

    /// Every column of the frame measured, to search it.
    fn measure(self, img: Band<'_>) -> Edges {
        let step = self.steps(img, 0..self.screen.width);
        Edges { at: self, step }
    }

    /// How well the layout moved by `dx` pixels lines up with the frame's edges: the mean step
    /// over them, `best` giving the largest in a range of columns. Each edge is matched within a
    /// couple of reference units, so the window is as wide on a small window as on a large one:
    /// ±2 px at 1440p, ±1 at 720p.
    fn mean_best(&self, dx: f32, best: impl Fn(Range<u32>) -> f32) -> f32 {
        let tol = self.screen.units(EDGE_TOL).round().max(1.0) as i64;
        let on_frame = |x: i64| x.clamp(0, i64::from(self.screen.width)) as u32;
        let sum: f32 = self
            .layout
            .iter()
            .map(|e| {
                let x = (e + dx).round() as i64;
                best(on_frame(x - tol)..on_frame(x + tol + 1))
            })
            .sum();
        sum / self.layout.len() as f32
    }

    /// [`Edges::score`] of one shift, measuring only the columns it looks at.
    fn score(&self, img: Band<'_>, dx: f32) -> f32 {
        self.mean_best(dx, |columns| largest(&self.steps(img, columns)))
    }
}

wide! {
    /// Adds the steps between a row's lumas to `steps`.
    fn add_steps(steps: &mut [f32], lumas: &[f32]) {
        for ((step, before), l) in steps.iter_mut().zip(lumas).zip(&lumas[1..]) {
            *step += (l - before).abs();
        }
    }
}

/// The largest of some steps; 0 for none, as off the frame.
fn largest(steps: &[f32]) -> f32 {
    steps.iter().fold(0.0, |best, &s| best.max(s))
}

/// The vertical edges along a frame's shop row, to line the layout's up with.
struct Edges {
    at: EdgeColumns,
    /// Mean horizontal luma step per column.
    step: Vec<f32>,
}

impl Edges {
    /// How well the layout moved by `dx` pixels lines up with the frame's edges.
    fn score(&self, dx: f32) -> f32 {
        self.at.mean_best(dx, |columns| {
            largest(&self.step[columns.start as usize..columns.end as usize])
        })
    }

    /// The shift, in whole pixels, that lines the edges up best and has the shop really there
    /// ([`shop_at`]). The best score alone isn't enough: bright card art can line the edges up
    /// a few units off, where the gaps fall on the art.
    fn find(&self, img: Band<'_>) -> Option<f32> {
        let screen = self.at.screen;
        let reach = screen.units(MAX_HUD_SHIFT) as i64;
        let scores: Vec<(f32, f32)> = (-reach..=reach)
            .map(|dx| (self.score(dx as f32), dx as f32))
            .collect();
        // The local peaks strong enough to be the shop's frames, best first.
        let mut peaks: Vec<(f32, f32)> = (0..scores.len())
            .filter(|&i| {
                let s = scores[i].0;
                s >= MIN_EDGE_STEP
                    && (i == 0 || scores[i - 1].0 < s)
                    && scores.get(i + 1).is_none_or(|n| n.0 <= s)
            })
            .map(|i| scores[i])
            .collect();
        peaks.sort_by(|a, b| b.0.total_cmp(&a.0));
        peaks
            .into_iter()
            .map(|(_, dx)| dx)
            .find(|&dx| shop_at(img, &screen, dx))
    }
}

/// The farthest the bottom HUD is looked for from where the layout puts it, in reference units.
/// It has been seen at 0 and about -90. It must stay under half a card pitch: the cards repeat
/// every pitch, so a wider search can line the layout up one card off (its card 0 on the real
/// card 1, the Reroll button's edges on the real card 0) and flip between the two from frame
/// to frame.
const MAX_HUD_SHIFT: f32 = 130.0;
/// How far from the layout's place an edge may be found, in reference units.
const EDGE_TOL: f32 = 2.0;
const _: () = assert!(MAX_HUD_SHIFT < layout::SHOP_CARD_PITCH / 2.0);
/// Locks the HUD's shift to the pixel it is first found at. The shop doesn't move within a game,
/// but the shift found in each frame does: the edge score is flat for a few pixels around the
/// shop (each edge is matched within ±2px), so card art tips the best shift a pixel either way
/// and a tooltip over the shop can line the edges up on art far off. Marks that follow the finds,
/// averaged or not, shift under the player's eyes. So a locked frame isn't searched, only checked
/// for the shop in its place, and a find near the lock never moves it.
#[derive(Debug, Clone, Default)]
pub struct HudLock {
    /// The shift, in whole pixels, once the shop has been found.
    at: Option<f32>,
    /// A run of finds away from `at` but near each other: where, since when, and how many.
    away: Option<(f32, Instant, u32)>,
}

/// A find within this many pixels of the lock is the same place.
pub const HUD_JITTER_PX: f32 = 4.0;
/// How long the shop must be found elsewhere, and in how many finds, before the lock moves. Only
/// a new game or HUD layout moves the shop, so nothing passing over it should.
pub const HUD_MOVE: Duration = Duration::from_secs(1);
const HUD_MOVE_FINDS: u32 = 3;

impl HudLock {
    /// Looks for the shop in a frame: whether it is on screen at [`HudLock::px`].
    pub fn see(&mut self, img: Band<'_>, now: Instant) -> bool {
        let screen = Screen::new(img.width(), img.height);
        let Some(columns) = EdgeColumns::of(&screen) else {
            return false;
        };
        let Some(at) = self.at else {
            self.at = columns.measure(img).find(img);
            return self.at.is_some();
        };
        // Nearly every frame ends here, so the rest of the row isn't measured until it's needed.
        let here = columns.score(img, at);
        let away = self.away.take();
        if here >= MIN_EDGE_STEP && shop_at(img, &screen, at) {
            return true;
        }
        let edges = columns.measure(img);
        let Some(dx) = edges.find(img) else {
            return false;
        };
        if (dx - at).abs() <= HUD_JITTER_PX {
            return true;
        }
        // The cards' edges still line up best here: the shop is where it was, under something.
        if here >= edges.score(dx) {
            return false;
        }
        let (since, finds) = match away {
            Some((there, since, n)) if (dx - there).abs() <= HUD_JITTER_PX => (since, n + 1),
            _ => (now, 1),
        };
        if finds >= HUD_MOVE_FINDS && now.saturating_duration_since(since) >= HUD_MOVE {
            self.at = Some(dx);
            return true;
        }
        self.away = Some((dx, since, finds));
        false
    }

    /// The shift to place the HUD at, in pixels: 0 (where the layout puts it) until one is found.
    pub fn px(&self) -> f32 {
        self.at.unwrap_or(0.0)
    }
}

/// The Buy XP and Reroll buttons' left and right edges, relative to the first card's left edge.
pub const HUD_BUTTON_EDGES: [f32; 2] = [-268.0, -18.0];
/// The least mean luma step over the layout's edges at the shop's shift. The cards' and
/// buttons' frames are sharp lines on the dark panel, even dimmed under another window; smooth
/// scenery and the flat panel that stands in for the shop while a unit is dragged (Sell for…)
/// have no such lines.
const MIN_EDGE_STEP: f32 = 8.0;
/// The most of the Reroll button's label area that may be one flat shade (within
/// [`BUTTON_FLAT_TOL`] of its median). The label, art and frame are drawn even when the button
/// can't be afforded; the Sell for… bar there is flat panel.
const BUTTON_MAX_FLAT: f32 = 0.85;
const BUTTON_FLAT_TOL: u8 = 6;

/// The shop is on screen, `dx` pixels from where the layout puts it: the Reroll button shows its
/// text, and the gaps between the cards look like the shop's panel. One gap may be covered, by a
/// unit dragged across the shop.
fn shop_at(img: Band<'_>, screen: &Screen, dx: f32) -> bool {
    let screen = screen.with_hud(dx / screen.scale);
    let (_, button_flat) = flatness(img, screen.bbox(reroll_text()), BUTTON_FLAT_TOL);
    if button_flat > BUTTON_MAX_FLAT {
        return false;
    }
    let panel_gaps = (0..SHOP_SLOTS - 1)
        .filter(|&i| {
            let (median, flat) = flatness(img, screen.bbox(gap(i)), GAP_FLAT_TOL);
            median <= GAP_MAX_LUMA && flat >= GAP_MIN_FLAT
        })
        .count();
    panel_gaps + 1 >= SHOP_SLOTS - 1
}

/// The Reroll button's label and cost, the lower of the two buttons left of the cards.
pub fn reroll_text() -> Region {
    let card = layout::shop_card(0);
    Region::new(
        card.x + HUD_BUTTON_EDGES[0] + 8.0,
        card.y + 110.0,
        150.0,
        76.0,
    )
}

/// A gap between cards is the shop's panel when most of it ([`GAP_MIN_FLAT`]) is one flat
/// dark shade: within [`GAP_FLAT_TOL`] of its median luminance, which is at most
/// [`GAP_MAX_LUMA`]. The panel is luma ≈20 and only darkens when the screen dims; another
/// window over part of the gap leaves the rest flat.
const GAP_MAX_LUMA: u8 = 30;
const GAP_FLAT_TOL: u8 = 2;
const GAP_MIN_FLAT: f32 = 0.6;

/// The dark column between card `i` and card `i + 1`, in reference units: the middle of the gap,
/// a few units wide, away from the cards' rounded corners.
fn gap(i: usize) -> Region {
    let card = layout::shop_card(i);
    let gap_w = layout::SHOP_CARD_PITCH - card.w;
    Region::new(
        card.x + card.w + gap_w / 2.0 - 2.0,
        card.y + 24.0,
        4.0,
        card.h - 48.0,
    )
}

/// The median luminance inside `b` (clipped to the frame), and the share of its pixels within
/// `tol` of it.
fn flatness(img: Band<'_>, b: Bbox, tol: u8) -> (u8, f32) {
    let Px { x, y, w, h } = b.floored(img.width(), img.height);
    if w == 0 || h == 0 {
        return (u8::MAX, 0.0);
    }
    let mut hist = [0u32; 256];
    for yy in y..y + h {
        img.lumas(x..x + w, yy, 1, |l| hist[usize::from(level(l))] += 1);
    }
    let n = w * h;
    let mut seen = 0;
    let median = hist
        .iter()
        .position(|&c| {
            seen += c;
            seen * 2 >= n
        })
        .unwrap_or(0);
    let near: u32 = hist[median.saturating_sub(tol as usize)..=(median + tol as usize).min(255)]
        .iter()
        .sum();
    (median as u8, near as f32 / n as f32)
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;

    /// A locked shop's place is checked on its own columns alone: the score is the very one the
    /// whole row would give it, down to the bit, edges off the frame included.
    #[test]
    fn a_shift_scores_the_same_measured_alone() {
        for (width, height) in [
            (3440, 1440),
            (1920, 1080),
            (1281, 719),
            (900, 1440),
            (3, 720),
        ] {
            // Noise, so that every column has a step of its own.
            let mut seed = 1u32;
            let img = RgbaImage::from_fn(width, height, |_, _| {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let [_, r, g, b] = seed.to_le_bytes();
                Rgba([r, g, b, 255])
            });
            let band = Band {
                img: &img,
                top: 0,
                height,
            };
            let columns = || EdgeColumns::of(&Screen::new(width, height)).unwrap();
            let edges = columns().measure(band);
            let far = width as f32;
            let shifts = (-140..=140).map(|dx| dx as f32);
            for dx in shifts.chain([-3.0 * far, -far, -far / 2.0, far / 2.0, far]) {
                let (alone, whole) = (columns().score(band, dx), edges.score(dx));
                assert_eq!(
                    alone.to_bits(),
                    whole.to_bits(),
                    "{width}x{height} at {dx}: {alone}, {whole}"
                );
            }
            assert!(width < 1000 || edges.score(0.0) > 0.0);
        }
    }
}
