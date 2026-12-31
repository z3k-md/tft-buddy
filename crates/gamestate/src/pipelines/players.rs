//! The player list down the right edge: eight rows at a fixed pitch, ordered by HP, each a name
//! and an HP box. The local player's row is drawn larger, a big HP number and no name, and pushes
//! the rows under it down a little; the row of a player being watched slides left a little.
//!
//! Rows are found by the gold edges of their HP boxes, and the local player's by its taller
//! frame. A row with neither is under a panel. The HP is read by its pixels ([`digits`]).
//!
//! A row's name isn't read each time: the [`Roster`] knows whose it is by its picture, and says
//! their name. The OS engine reads a name only until the roster has settled what it says.

use std::sync::{Arc, LazyLock};

use buddy_vision::ocr::TextReader;
use image::{Rgba, RgbaImage};

use crate::cut::{Cut, Region};
use crate::digits::{self, Layout};
use crate::layout::{PLAYER_ROW, PLAYER_SLOTS, player_row};
use crate::names;
use crate::pipeline::Pipeline;
use crate::pixel::{self, brightest, chroma, luma_fast};
use crate::roster::{Look, Roster};
use crate::state::{GameState, Player, Reading};

// Everything below is in reference units: x from the left edge of the rows' spots, y from the middle of a
// row's HP box (or of the local player's frame).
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
const HP_LAYOUT: Layout = [195; 3];
/// The local player's big number, set in the middle.
const BIG_Y: f32 = -11.0;
const BIG_LAYOUT: Layout = [140, 151, 158];
/// How well a number must fit to be read, and how much better than any other.
const HP_FIT: f32 = 0.8;
const HP_LEAD: f32 = 0.02;
/// An HP digit's channels spread at most this far (max − min): the cream is about 30, the gold
/// edges about 80 and the flames of a hot streak, which lick over the last digit, far more.
const DIGIT_MAX_CHROMA: u8 = 60;

/// A name's spot: it ends just left of the HP box and starts anywhere left of that, past the
/// left edge of the rows' spots for a long one, and its letters, accents and tails stay this far
/// around its line.
const NAME_X: f32 = -78.0;
const NAME_W: f32 = 236.0;
const NAME_UP: f32 = 13.0;
const NAME_DOWN: f32 = 11.0;
/// The status badge drawn over a row now and then ("!", "−", crossed swords): a dark disc with a
/// thin brown rim. The middle of its circle, somewhere between these heights (most often on the
/// plate's upper edge, and now and then right over the name), the radius of its rim, and how far
/// its shadow and its disc reach.
const BADGE_X: f32 = 133.0;
const BADGE_Y: (f32, f32) = (-30.0, 24.0);
const BADGE_RIM: f32 = 16.5;
const BADGE_R: f32 = 24.0;
const BADGE_DISC: f32 = 17.5;
/// Where a name's last letter ends in its spot: a text that ends elsewhere is a popup's over it.
const NAME_END: std::ops::RangeInclusive<usize> = 226..=235;
/// Points looked at around its rim, and the share that must be its brown.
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
/// Where the plate behind a name is looked at, clear of its letters, to tell where it ends, and
/// the brightest it gets: it dims whatever scene is behind it.
const PLATE_Y: f32 = 13.0;
const PLATE_MAX_LUMA: f32 = 110.0;
/// The cream of names and numbers in an undimmed list.
const CREAM: f32 = 231.0;

/// The local player's frame sits this far below the middle of its row's spot, and rows closer
/// than this are one row found twice.
const YOU_DY: f32 = 5.0;
const ROW_MIN_GAP: f32 = 20.0;
/// Rows at rest are further apart than this, and a number that fits worse isn't there.
const ROW_GAP: f32 = 80.0;
const NO_NUMBER: f32 = 0.6;

/// How much a name's picture is scaled up for the OS engine, from its size at 1440 pixels tall:
/// it slips differently at each, so each read of a name is one of these in turn.
const NAME_SCALES: &[f32] = &[2.5, 3.5, 1.5, 4.0];
/// The height of a name's capitals.
const CAPITALS: f32 = 14.0;
/// Reads of an unsettled name made from one cut.
const READS_PER_CUT: usize = 3;

pub struct PlayersPipeline {
    ocr: Arc<dyn TextReader>,
    roster: Roster,
    /// The capture time of the loading screen the roster was told of.
    loading: Option<u64>,
}

/// The cut's picture and where the list is in it.
struct List<'a> {
    image: &'a RgbaImage,
    /// The left edge of the rows' spots, in the image's pixels: the cut has room left of it, or
    /// had none before the region was widened.
    left: f32,
    /// Pixels to the reference unit.
    u: f32,
}

impl List<'_> {
    fn x(&self, x: f32) -> f32 {
        self.left + x * self.u
    }
}

/// A row found in the cut.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Row {
    /// The middle of its HP box, or of the local player's frame, in the cut's pixels.
    y: f32,
    /// How far it's slid sideways, reference units.
    dx: f32,
    you: bool,
    hp: Option<u32>,
}

impl PlayersPipeline {
    pub fn new(ocr: Arc<dyn TextReader>) -> Self {
        Self {
            ocr,
            roster: Roster::default(),
            loading: None,
        }
    }

    /// Who the pipeline takes the rows for.
    #[cfg(test)]
    fn roster(&self) -> &Roster {
        &self.roster
    }

    /// Votes on what an unsettled player's name says, off their picture.
    fn read_name(&mut self, id: u32) {
        let _span = buddy_perf::span("players.name");
        let Some(e) = self.roster.get_mut(id) else {
            return;
        };
        let whole = e.picture.whole();
        let image = e.picture.draw();
        for _ in 0..READS_PER_CUT {
            if e.names.settled() {
                break;
            }
            let scale = NAME_SCALES[e.names.tries() % NAME_SCALES.len()];
            e.names.vote(
                names::read(self.ocr.as_ref(), &image, scale, CAPITALS),
                whole,
            );
        }
    }
}

impl Pipeline for PlayersPipeline {
    fn region(&self) -> Region {
        Region::Players
    }

    /// Takes the names off the loading screen, once for each one seen: it comes before every
    /// match, so whoever the roster knew before it is gone.
    fn see(&mut self, state: &GameState) {
        let Some(loading) = &state.loading else {
            return;
        };
        if self.loading != Some(loading.since_ms) {
            self.loading = Some(loading.since_ms);
            self.roster = Roster::default();
        }
        // Later looks at the same screen may have settled a name.
        self.roster.expect(loading.others());
    }

    fn read(&mut self, cut: &Cut) -> Reading {
        let u = cut.screen().scale;
        let list = List {
            image: &cut.image,
            left: PLAYER_ROW.bbox(&cut.screen()).x - cut.meta.x as f32,
            u,
        };
        let rows = {
            let _span = buddy_perf::span("players.rows");
            rows(&list)
        };
        if rows.iter().all(|r| r.you) {
            // The list is off screen or under a panel. The damage chart leaves the local player's
            // row, at the top.
            return Reading::Players { players: None };
        }
        let middles: Vec<f32> = (0..PLAYER_SLOTS)
            .map(|s| {
                let r = cut.spot(player_row(s));
                r.y as f32 + r.h as f32 / 2.0
            })
            .collect();
        let slots = slots(&rows, &middles, u);
        let place = buddy_perf::span("players.place");
        let others = rows.iter().filter(|r| !r.you);
        let looks: Vec<Option<Look>> = others.map(|r| look(&list, r)).collect();
        let ids = self.roster.place(&looks);
        drop(place);
        for id in ids.iter().flatten() {
            self.read_name(*id);
        }
        self.roster.pair();
        let mut ids = ids.into_iter();
        let players = rows
            .iter()
            .zip(slots)
            .map(|(r, slot)| {
                let id = if r.you { None } else { ids.next().flatten() };
                let name = |id| self.roster.get(id)?.names.text().map(str::to_string);
                Player {
                    slot,
                    name: if r.you {
                        Some(String::new())
                    } else {
                        id.and_then(name)
                    },
                    hp: r.hp,
                    you: r.you,
                    id,
                }
            })
            .collect();
        Reading::Players {
            players: Some(players),
        }
    }

    /// The capture restarted: a new window, or the same match in one that was resized. The rows
    /// to come tell which.
    fn reset(&mut self) {
        self.roster.doubt();
    }

    fn new_match(&mut self) {
        self.roster = Roster::default();
        self.loading = None;
    }
}

/// A row of the list as the gate sees it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Glance {
    /// The middle of its HP box, or of the local player's frame, in the picture's pixels.
    pub y: f32,
    /// How far it's slid sideways, reference units: not 0 for the player being watched.
    pub dx: f32,
    pub you: bool,
    /// How bright its lettering is, of 1: the list dims behind a menu.
    pub light: f32,
}

/// The rows in a picture of the list, the left edge of their spots at `left`, `u` pixels to
/// the reference unit.
pub(crate) fn glance(image: &RgbaImage, left: f32, u: f32) -> Vec<Glance> {
    let list = List { image, left, u };
    rows(&list)
        .iter()
        .map(|r| Glance {
            y: r.y,
            dx: r.dx,
            you: r.you,
            light: cream(&list, r) / CREAM,
        })
        .collect()
}

/// The rows in the list, top to bottom.
fn rows(list: &List) -> Vec<Row> {
    let u = list.u;
    let mut found: Vec<(Row, f32)> = Vec::new();
    for dx in [0.0, WATCHED_DX] {
        for y in framed(list, BOX_X + dx, BOX_H) {
            let (hp, fit) = small_hp(list, y, dx);
            let row = Row {
                y,
                dx,
                you: false,
                hp,
            };
            found.push((row, fit));
        }
    }
    for y in framed(list, FRAME_X, FRAME_H) {
        let (hp, fit) = big_hp(list, y);
        let row = Row {
            y,
            dx: 0.0,
            you: true,
            hp,
        };
        found.push((row, fit));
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
        let clash = |r: &Row| (r.y - row.y).abs() < gap * u || (r.you && row.you);
        if !rows.iter().any(clash) {
            rows.push(row);
        }
    }
    rows.sort_by(|a, b| a.y.total_cmp(&b.y));
    rows.truncate(PLAYER_SLOTS);
    rows
}

/// The HP in a box whose middle is at `y`, and how well it reads.
fn small_hp(list: &List, y: f32, dx: f32) -> (Option<u32>, f32) {
    let (image, u) = (list.image, list.u);
    let read = digits::SMALL.read(image, (list.x(dx), y + HP_Y * u), HP_LAYOUT, u, |x, y| {
        chroma(image.get_pixel(x, y)) > DIGIT_MAX_CHROMA
    });
    hp(read)
}

/// The local player's HP in a frame whose middle is at `y`, and how well it reads. A badge can
/// cover its first digit: it's read again without what's under one, when the whole of it
/// doesn't read.
fn big_hp(list: &List, y: f32) -> (Option<u32>, f32) {
    let (image, u) = (list.image, list.u);
    let at = (list.x(0.0), y + BIG_Y * u);
    let art = |px: u32, py: u32| chroma(image.get_pixel(px, py)) > DIGIT_MAX_CHROMA;
    let open = hp(digits::BIG.read(image, at, BIG_LAYOUT, u, art));
    if open.0.is_some() {
        return open;
    }
    let Some(badge) = badge(list, y, 0.0) else {
        return open;
    };
    let covered = hp(digits::BIG.read(image, at, BIG_LAYOUT, u, |px, py| {
        under(px, py, badge, BADGE_R * u) || art(px, py)
    }));
    if covered.0.is_some() { covered } else { open }
}

fn hp(read: Option<digits::Number>) -> (Option<u32>, f32) {
    let Some(r) = read else { return (None, 0.0) };
    let sure = r.fit >= HP_FIT && r.lead >= HP_LEAD;
    (sure.then_some(r.value), r.fit)
}

/// Whether a pixel is within `r` of the middle of a badge.
fn under(x: u32, y: u32, middle: (f32, f32), r: f32) -> bool {
    let (dx, dy) = (x as f32 - middle.0, y as f32 - middle.1);
    dx * dx + dy * dy <= r * r
}

/// The middle of the badge over a row whose line is at `y`, if there is one: where most of a
/// circle's edge is the brown of its rim, with its dark disc just inside.
fn badge(list: &List, y: f32, dx: f32) -> Option<(f32, f32)> {
    let u = list.u;
    let x = list.x(BADGE_X + dx);
    let at = |x: f32, y: f32| pixel::at(list.image, x, y);
    let rim = |y: f32| {
        let (mut brown, mut n) = (0, 0);
        for &(cx, cy) in &*RIM {
            // Too few are left to make up the share, even if none were off the cut.
            if n - brown > RIM_MISSES {
                return 0.0;
            }
            let r = BADGE_RIM * u;
            let Some(edge) = at(x + r * cx, y + r * cy) else {
                continue;
            };
            n += 1;
            let inside = at(x + (r - 4.0 * u) * cx, y + (r - 4.0 * u) * cy);
            brown += usize::from(is_brown(edge) && inside.is_some_and(|p| luma_fast(p) < 75));
        }
        // One at the top of the list runs off the cut.
        if n * 2 < RIM_POINTS {
            0.0
        } else {
            brown as f32 / n as f32
        }
    };
    let (from, to) = (y + BADGE_Y.0 * u, y + BADGE_Y.1 * u);
    (0..=(to - from) as u32)
        .map(|i| from + i as f32)
        .map(|y| (rim(y), y))
        .max_by(|a, b| a.0.total_cmp(&b.0))
        .filter(|&(share, _)| share >= RIM_SHARE)
        .map(|(_, y)| (x, y))
}

/// The brown of a badge's rim, see-through as it is: about (100, 86, 55), its channels in order
/// and not far apart, dimmed with the list behind a panel.
fn is_brown(p: &Rgba<u8>) -> bool {
    let [r, g, b, _] = p.0.map(i32::from);
    r > g && g > b && (36..=135).contains(&r) && (r - b) * 100 >= r * 32 && (r - b) * 100 <= r * 62
}

/// What a row's name looks like: the ink in its spot, with what a badge covers hidden. A pixel
/// of it is a reference unit whatever the window's size, so a player's picture still fits
/// after the window changes. `None` when what's there is no name: a popup over the row.
fn look(list: &List, row: &Row) -> Option<Look> {
    let (image, u) = (list.image, list.u);
    let (w, h) = (NAME_W as usize, (NAME_UP + NAME_DOWN) as usize);
    let cream = cream(list, row);
    let badge = badge(list, row.y, row.dx);
    // Where the look's first pixel starts, on a whole pixel: names are drawn on them.
    let x0 = list.x(NAME_X + row.dx).round();
    let y0 = (row.y - NAME_UP * u).round();
    let point = |x: usize, y: f32| (x0 + (x as f32 + 0.5) * u - 0.5, y0 + (y + 0.5) * u - 0.5);
    let light = |x: usize, y: f32| {
        let (x, y) = point(x, y);
        pixel::sample(image, x, y, u, &|_, _| false).map(|v| v * 255.0)
    };
    let badged = |x: usize, y: f32, r: f32| {
        let (x, y) = point(x, y);
        badge.is_some_and(|c| under(x.round() as u32, y.round() as u32, c, r * u))
    };
    // The plate runs left from the HP box to a little past the name: left of its end is the
    // scene, however bright, and no name.
    let plate =
        |x: usize| light(x, NAME_UP + PLATE_Y).is_none_or(|l| l <= PLATE_MAX_LUMA * cream / CREAM);
    let start = (0..w).rev().find(|&x| !plate(x)).map_or(0, |x| x + 1);
    let mut out = Look {
        w,
        h,
        ink: vec![0; w * h],
        seen: vec![0; w * h],
        hidden: vec![true; w * h],
    };
    let ink = |l: f32| ((l / cream - 0.5) / 0.4 * 255.0).clamp(0.0, 255.0) as u8;
    // At 1440 pixels tall each point is a pixel, so its ink goes by its luma alone.
    let inks: Option<[u8; 256]> =
        (u == 1.0).then(|| std::array::from_fn(|l| ink(l as f32 / 255.0 * 255.0)));
    for i in 0..w * h {
        let (x, y) = (i % w, (i / w) as f32);
        if badge.is_some() && badged(x, y, BADGE_DISC) {
            continue;
        }
        let ink = if let Some(inks) = &inks {
            let (x, y) = (x0 + x as f32, y0 + y);
            pixel::at(image, x, y).map(|p| inks[luma_fast(p) as usize])
        } else {
            light(x, y).map(ink)
        };
        let Some(ink) = ink else { continue };
        out.hidden[i] = false;
        out.seen[i] = if badge.is_some() && badged(x, y, BADGE_R) {
            0
        } else {
            255
        };
        if x >= start {
            out.ink[i] = ink;
        }
    }
    let end = out.end();
    end.is_none_or(|x| NAME_END.contains(&x)).then_some(out)
}

/// How bright the row's cream is: a list dims behind a panel. Taken off its HP digits, the
/// brightest thing in the box.
fn cream(list: &List, row: &Row) -> f32 {
    let (image, u) = (list.image, list.u);
    let x = |x: f32| (list.x(x + row.dx).round().max(0.0) as u32).min(image.width());
    let y = |y: f32| ((row.y + y * u).round().max(0.0) as u32).min(image.height());
    // The local player's number is set further left.
    let (from, to) = if row.you {
        (140.0, 168.0)
    } else {
        (178.0, 204.0)
    };
    let mut top = 0;
    for py in y(-5.0)..y(6.0) {
        for px in x(from)..x(to) {
            let p = image.get_pixel(px, py);
            if chroma(p) <= DIGIT_MAX_CHROMA {
                top = top.max(luma_fast(p));
            }
        }
    }
    (top as f32).clamp(CREAM * 0.3, CREAM)
}

/// The slot of each row, top to bottom: the one it's nearest, each row in a slot of its own. A
/// row changing places is between two.
fn slots(rows: &[Row], middles: &[f32], u: f32) -> Vec<usize> {
    let mut out: Vec<usize> = Vec::new();
    for r in rows {
        let y = r.y - if r.you { YOU_DY * u } else { 0.0 };
        let near = (0..middles.len())
            .min_by(|&a, &b| (middles[a] - y).abs().total_cmp(&(middles[b] - y).abs()))
            .unwrap_or(0);
        out.push(out.last().map_or(near, |&last| near.max(last + 1)));
    }
    // Rows pushed past the end close up from it.
    let mut end = middles.len();
    for s in out.iter_mut().rev() {
        *s = (*s).min(end.saturating_sub(1));
        end = *s;
    }
    out
}

/// The least red of the boxes' gold edges, as dim as a panel over the list makes them.
const GOLD_RED: i32 = 36;

/// The middles of the boxes with gold edges in column `x` (reference units): a run of gold
/// pixels at its top and another at its bottom, `h` apart, dark just inside both.
fn framed(list: &List, x: f32, h: (f32, f32)) -> Vec<f32> {
    let (image, u) = (list.image, list.u);
    let x = list.x(x).round().max(0.0) as u32;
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
    let dark =
        |y: f32| brightest(image.get_pixel(x, (y.round() as u32).min(image.height() - 1))) < 70;
    let mut out: Vec<f32> = Vec::new();
    for (i, &top) in edges.iter().enumerate() {
        let bottom = edges[i + 1..].iter().find(|&&bottom| {
            (h.0 * u..=h.1 * u).contains(&(bottom - top))
                && dark(top + 3.5 * u)
                && dark(bottom - 3.5 * u)
        });
        if let Some(bottom) = bottom {
            out.push((top + bottom) / 2.0);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cut::CutMeta;
    use crate::layout::Screen;
    use crate::state::{Loading, LoadingCard};
    use buddy_vision::VisionError;
    use buddy_vision::ocr::{NoOcr, OcrLine, OcrWord};
    use image::imageops::{FilterType, resize};
    use std::sync::atomic::{AtomicUsize, Ordering};

    const GOLD: Rgba<u8> = Rgba([156, 121, 49, 255]);
    const DARK: Rgba<u8> = Rgba([18, 20, 30, 255]);
    const PLATE: Rgba<u8> = Rgba([50, 55, 65, 255]);
    const SCENE: Rgba<u8> = Rgba([90, 120, 170, 255]);
    const NAME: Rgba<u8> = Rgba([235, 230, 215, 255]);
    /// The rows' spots start this far into the cut.
    const LEFT: i32 = 80;

    /// What a drawn row shows.
    #[derive(Clone, Copy)]
    enum Shows {
        You,
        /// The player with this seed's name.
        Player(u32),
        /// Something over their name.
        Popup,
        /// A badge over the last letters of their name.
        Badged(u32),
    }
    use Shows::{Badged, Player as P, Popup, You};

    fn fill(image: &mut RgbaImage, (x, y, w, h): (i32, i32, i32, i32), c: Rgba<u8>) {
        for py in y.max(0)..(y + h).min(image.height() as i32) {
            for px in x.max(0)..(x + w).min(image.width() as i32) {
                image.put_pixel(px as u32, py as u32, c);
            }
        }
    }

    /// The width of a seed's name: tells the fake engine who it is.
    fn width(seed: u32) -> i32 {
        60 + 12 * seed as i32
    }

    fn name(image: &mut RgbaImage, seed: u32, y: i32) {
        let end = LEFT + 155;
        let mut n = seed.wrapping_mul(2_654_435_761);
        let mut x = end - width(seed);
        while x < end {
            n = n.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            let wide = (2 + (n >> 16) as i32 % 4).min(end - x);
            let tall = if (n >> 20) & 1 == 0 { 10 } else { 14 };
            fill(image, (x, y + 6 - tall, wide, tall), NAME);
            x += wide + 2;
        }
    }

    /// A list in a window 1440 pixels tall.
    fn list(rows: &[(Shows, u32)]) -> RgbaImage {
        let mut image = RgbaImage::from_pixel(302, 858, SCENE);
        for (slot, &(shows, hp)) in rows.iter().enumerate() {
            let y = 30 + (107.3 * slot as f32) as i32;
            if let You = shows {
                let y = y + 5;
                fill(&mut image, (LEFT + 135, y - 23, 87, 47), GOLD);
                fill(&mut image, (LEFT + 137, y - 21, 85, 43), DARK);
                digits::BIG.draw(&mut image, (LEFT, y - 11), BIG_LAYOUT, hp as i32);
                continue;
            }
            fill(&mut image, (LEFT + 168, y - 14, 54, 29), GOLD);
            fill(&mut image, (LEFT + 170, y - 12, 52, 25), DARK);
            digits::SMALL.draw(&mut image, (LEFT, y - 6), HP_LAYOUT, hp as i32);
            if let Popup = shows {
                fill(&mut image, (0, y - 40, LEFT + 168, 80), PLATE);
                fill(&mut image, (LEFT - 60, y - 7, 90, 14), NAME);
                continue;
            }
            fill(&mut image, (0, y - 21, LEFT + 168, 43), PLATE);
            if let P(seed) | Badged(seed) = shows {
                name(&mut image, seed, y);
            }
            if let Badged(_) = shows {
                let (cx, cy) = (LEFT as f32 + BADGE_X, y as f32);
                for (px, py, p) in image.enumerate_pixels_mut() {
                    let r = (px as f32 - cx).hypot(py as f32 - cy);
                    if r <= BADGE_RIM + 1.0 {
                        let rim = r >= BADGE_RIM - 1.0;
                        *p = if rim { Rgba([100, 86, 55, 255]) } else { DARK };
                    }
                }
            }
        }
        image
    }

    /// The list's cut in a window `u` times 1440 pixels tall.
    fn cut(rows: &[(Shows, u32)], u: f32) -> Cut {
        let side = |n: f32| (n * u).round() as u32;
        let (frame_width, frame_height) = (side(3440.0), side(1440.0));
        let at = Region::Players.px(&Screen::new(frame_width, frame_height));
        let image = list(rows);
        let image = if u == 1.0 {
            image
        } else {
            resize(&image, at.w, at.h, FilterType::Triangle)
        };
        Cut {
            image,
            meta: CutMeta {
                region: Region::Players,
                t_ms: 1,
                frame_width,
                frame_height,
                hud_dx: 0.0,
                x: at.x,
                y: at.y,
            },
        }
    }

    fn read(p: &mut PlayersPipeline, rows: &[(Shows, u32)], u: f32) -> Vec<Player> {
        match p.read(&cut(rows, u)) {
            Reading::Players { players } => players.unwrap_or_default(),
            r => panic!("{r:?}"),
        }
    }

    fn ids(players: &[Player]) -> Vec<Option<u32>> {
        players.iter().map(|p| p.id).collect()
    }

    const ROWS: [(Shows, u32); 8] = [
        (P(1), 100),
        (P(2), 96),
        (You, 88),
        (P(3), 74),
        (P(4), 51),
        (P(5), 30),
        (P(6), 9),
        (P(7), 0),
    ];

    /// An engine that knows each player by how wide their name is, and counts its reads.
    #[derive(Default)]
    struct Knows(AtomicUsize);

    const NAMES: [&str; 7] = [
        "Moonpie",
        "Iron Lynx",
        "Sir Quack",
        "Boldone",
        "Vexing",
        "Tidepool",
        "Hazelnut",
    ];

    impl TextReader for Knows {
        fn read(&self, image: &RgbaImage) -> Result<Vec<OcrLine>, VisionError> {
            self.0.fetch_add(1, Ordering::Relaxed);
            // The picture is 24 tall and 4 wider than the name, in a margin of 24.
            let (w, h) = (image.width() as f32 - 48.0, image.height() as f32 - 48.0);
            let name_w = w / h * 24.0 - 4.0;
            let seed = ((name_w - 60.0) / 12.0).round() as usize;
            let word = OcrWord {
                text: NAMES[(seed - 1).min(6)].into(),
                x: 24.0,
                y: 24.0,
                w,
                h,
            };
            Ok(vec![OcrLine { words: vec![word] }])
        }
    }

    #[test]
    fn rows_and_their_hp_read_in_a_window_of_any_size() {
        for u in [0.75, 1.0, 1.5] {
            let got = read(&mut PlayersPipeline::new(Arc::new(NoOcr)), &ROWS, u);
            let rows: Vec<_> = got.iter().map(|p| (p.slot, p.hp, p.you)).collect();
            let want: Vec<_> = ROWS
                .iter()
                .enumerate()
                .map(|(slot, r)| (slot, Some(r.1), matches!(r.0, You)))
                .collect();
            assert_eq!(rows, want, "at {u}");
        }
    }

    #[test]
    fn the_local_row_alone_is_no_list() {
        let mut p = PlayersPipeline::new(Arc::new(NoOcr));
        assert!(read(&mut p, &[(You, 88)], 1.0).is_empty());
        assert!(read(&mut p, &[], 1.0).is_empty());
    }

    #[test]
    fn names_are_read_until_settled_and_follow_their_players() {
        let ocr = Arc::new(Knows::default());
        let mut p = PlayersPipeline::new(ocr.clone());
        let mut got = Vec::new();
        for _ in 0..4 {
            got = read(&mut p, &ROWS, 1.0);
        }
        let name = |p: &Player| p.name.clone().unwrap_or_default();
        let names: Vec<String> = got.iter().filter(|p| !p.you).map(name).collect();
        assert_eq!(names, NAMES);
        assert_eq!(got[2].name.as_deref(), Some(""));

        let reads = ocr.0.load(Ordering::Relaxed);
        let mut moved = ROWS;
        moved.swap(0, 7);
        moved[1].0 = Badged(2);
        moved[3].0 = Popup;
        let after = read(&mut p, &moved, 1.0);
        assert_eq!(after[0].name.as_deref(), Some("Hazelnut"));
        assert_eq!((after[0].id, after[7].id), (got[7].id, got[0].id));
        assert_eq!((after[1].id, after[3].id), (got[1].id, got[3].id));
        assert_eq!(
            ocr.0.load(Ordering::Relaxed),
            reads,
            "settled names aren't read"
        );
    }

    #[test]
    fn a_resized_window_keeps_the_players_and_a_new_match_does_not() {
        let mut p = PlayersPipeline::new(Arc::new(NoOcr));
        let mut before = Vec::new();
        for _ in 0..4 {
            before = ids(&read(&mut p, &ROWS, 1.0));
        }
        p.reset();
        assert_eq!(ids(&read(&mut p, &ROWS, 0.75)), before);
        p.reset();
        assert_eq!(ids(&read(&mut p, &ROWS, 1.5)), before);
        p.new_match();
        p.read(&cut(&ROWS, 1.0));
        assert_eq!(p.roster().entries().len(), 7);
        assert!(p.roster().get(0).is_some_and(|e| !e.names.settled()));
    }

    #[test]
    fn the_loading_screens_names_are_the_rows_from_the_first_read() {
        let card = |name: &str, you| LoadingCard {
            name: Some(name.into()),
            you,
        };
        let mut cards: Vec<LoadingCard> = NAMES.iter().map(|n| card(n, false)).collect();
        // What the engine makes of the list's smaller letters is a little off.
        cards[1] = card("lron Lynks", false);
        cards.push(card("Local", true));
        let state = GameState {
            loading: Some(Loading {
                since_ms: 5,
                seen_ms: 9,
                cards,
            }),
            ..GameState::default()
        };
        let mut p = PlayersPipeline::new(Arc::new(Knows::default()));
        p.see(&state);
        let got = read(&mut p, &ROWS, 1.0);
        assert_eq!(got[1].name.as_deref(), Some("lron Lynks"));
        assert_eq!(got[7].name.as_deref(), Some("Hazelnut"));
        // The next match's loading screen comes before anything else says the match is new.
        let mut next = state.clone();
        if let Some(l) = &mut next.loading {
            l.since_ms = 900;
        }
        p.see(&next);
        assert!(p.roster().entries().is_empty());
    }
}
