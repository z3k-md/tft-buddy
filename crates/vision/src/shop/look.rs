//! How a card looks in a frame: enough to tell, without reading it, that another took its place or
//! that the slot is empty.

use crate::band::Band;
use crate::layout::{self, Px, Screen, Spot};
use crate::light::{Histogram, level, level_at};

/// How one slot looks in one frame.
#[derive(Clone, Copy)]
pub struct Look {
    letters: Ink,
    name: Sig,
    /// All zero when trait lines aren't read.
    traits: Sig,
    /// A card is in it: an empty slot is near black, and any card has a name plate.
    pub occupied: bool,
}

impl Look {
    pub fn of(img: Band<'_>, screen: &Screen, slot: usize, with_traits: bool) -> Self {
        let part = |part| layout::card_part(slot, part).floored(screen);
        Self {
            letters: ink(img, part(INK_PART)),
            name: signature(img, part(layout::CARD_NAME)),
            traits: if with_traits {
                signature(img, part(layout::CARD_TRAITS))
            } else {
                [0; SIG_W * SIG_H]
            },
            occupied: occupied(img, part(layout::CARD_NAME)),
        }
    }

    /// The name's letters aren't the same ones in the same place, so it's another card. The plate
    /// brightens under the cursor, and a glow circles a card that would star a unit up; neither
    /// moves a letter.
    pub fn redrawn(&self, before: &Look) -> bool {
        let (mut apart, mut total) = (0u32, 0u32);
        for (&x, &y) in self.letters.iter().zip(&before.letters) {
            apart += u32::from(x.abs_diff(y));
            total += u32::from(x) + u32::from(y);
        }
        apart as f32 > total as f32 * INK_CHANGE
    }

    /// The name strip looks different, whatever its letters did.
    pub fn relit(&self, before: &Look) -> bool {
        differs(&self.name, &before.name)
    }

    /// The trait lines look different: something came over them, or went.
    pub fn traits_changed(&self, before: &Look) -> bool {
        differs(&self.traits, &before.traits)
    }
}

/// Where a name's letters are: how many of its pixels fall in each cell of a grid.
type Ink = [u8; INK_W * INK_H];
const INK_W: usize = 48;
const INK_H: usize = 6;

/// The part of a card the letters are looked for in: the name strip without its frame, where
/// the glow runs, and the cost.
const INK_PART: Spot = Spot::hud(
    layout::CARD_NAME.x + 4.0,
    layout::CARD_NAME.y + 6.0,
    layout::CARD_NAME.w * 0.75,
    layout::CARD_NAME.h - 14.0,
);
/// The least the letters outshine the plate by, in luminance.
const INK_MIN_CONTRAST: usize = 40;
/// The share of two strips' letter pixels that must differ for them to be different names.
/// Measured: at most 0.01 on a card under the cursor or glowing, at least 0.107 between any two
/// names on 775 labelled cards.
const INK_CHANGE: f32 = 0.05;

/// The pixels nearer the brightest few than the plate, whose shade is the median. None without
/// letters (an empty slot).
fn ink(img: Band<'_>, Px { x, y, w, h }: Px) -> Ink {
    let mut out = [0u8; INK_W * INK_H];
    let mut hist: Histogram = [0; 256];
    let mut lumas = Vec::with_capacity((w * h) as usize);
    for yy in y..y + h {
        img.lumas(x..x + w, yy, 1, |l| {
            let l = level(l);
            hist[usize::from(l)] += 1;
            lumas.push(l);
        });
    }
    let [plate, bright] =
        [0.5, 0.985].map(|share| usize::from(level_at(&hist, lumas.len() as u32, share)));
    if bright < plate + INK_MIN_CONTRAST {
        return out;
    }
    let (w, h) = (w as usize, h as usize);
    for (k, &l) in lumas.iter().enumerate() {
        if usize::from(l) > (plate + bright) / 2 {
            let cell = &mut out[(k / w * INK_H / h) * INK_W + k % w * INK_W / w];
            *cell = cell.saturating_add(1);
        }
    }
    out
}

/// Mean luminance on a coarse grid.
type Sig = [u8; SIG_W * SIG_H];
const SIG_W: usize = 24;
const SIG_H: usize = 6;

/// Mean absolute difference (0-255) above which two signatures are of different pictures.
const SIG_CHANGE: f32 = 4.0;

fn signature(img: Band<'_>, Px { x, y, w, h }: Px) -> Sig {
    let (columns, rows) = (SIG_W as u32, SIG_H as u32);
    let mut sig = [0u8; SIG_W * SIG_H];
    if w < columns || h < rows {
        return sig;
    }
    for gy in 0..rows {
        for gx in 0..columns {
            let x0 = x + gx * w / columns;
            let x1 = x + (gx + 1) * w / columns;
            let y0 = y + gy * h / rows;
            let y1 = y + (gy + 1) * h / rows;
            // Every other pixel each way is plenty for a mean.
            let (mut sum, mut n) = (0.0f32, 0.0f32);
            for yy in (y0..y1).step_by(2) {
                img.lumas(x0..x1, yy, 2, |l| {
                    sum += l;
                    n += 1.0;
                });
            }
            sig[(gy * columns + gx) as usize] = (sum / n) as u8;
        }
    }
    sig
}

fn differs(a: &Sig, b: &Sig) -> bool {
    let total: u32 = a
        .iter()
        .zip(b)
        .map(|(x, y)| u32::from(x.abs_diff(*y)))
        .sum();
    total as f32 / a.len() as f32 > SIG_CHANGE
}

/// An empty slot's name strip: its median luminance at most this, and the spread between its
/// darkest tenth and brightest few percent under [`EMPTY_MAX_SPREAD`]. An empty slot is near
/// black (a dimmed screen lifts it to ≈13); every card has a name plate (≥16, brighter when
/// dimmed) carrying light text. Measured on 775 labelled cards, none on the wrong side.
const EMPTY_MAX_MEDIAN: u8 = 14;
const EMPTY_MAX_SPREAD: u8 = 60;

fn occupied(img: Band<'_>, Px { x, y, w, h }: Px) -> bool {
    let mut hist: Histogram = [0; 256];
    let mut n = 0u32;
    for yy in (y..y + h).step_by(2) {
        img.lumas(x..x + w, yy, 2, |l| {
            hist[usize::from(level(l))] += 1;
            n += 1;
        });
    }
    if n == 0 {
        return false;
    }
    let [low, median, high] = [0.1, 0.5, 0.97].map(|share| level_at(&hist, n, share));
    median > EMPTY_MAX_MEDIAN || high.saturating_sub(low) >= EMPTY_MAX_SPREAD
}
