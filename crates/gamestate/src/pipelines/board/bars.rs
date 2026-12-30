//! Health bars: where every unit on the board is, whose it is, and its star level.
//!
//! Every unit draws a health bar above its head: a star emblem on the left (bronze chevron for
//! one star, silver diamond for two, gold for three), a segmented fill, a thin mana bar under it
//! and up to three item icons below. The fill is green for the player's own units and red for
//! anyone else's, so reading only green bars keeps other players' units out, whether they fight
//! on the player's board or the player is scouting theirs.

use buddy_vision::wide;
use image::RgbaImage;

use crate::pixel::brightest;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BarColor {
    Ally,
    Enemy,
}

/// A health bar's fill as found, in the image's pixels (inclusive).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BarFill {
    pub color: BarColor,
    pub x0: u32,
    pub y0: u32,
    pub x1: u32,
    pub y1: u32,
}

impl BarFill {
    pub fn height(&self) -> u32 {
        self.y1 - self.y0 + 1
    }

    pub fn width(&self) -> u32 {
        self.x1 - self.x0 + 1
    }
}

fn is_ally_fill(p: &[u8]) -> bool {
    let (r, g, b) = (p[0] as i32, p[1] as i32, p[2] as i32);
    g >= 150 && r <= 90 && b <= 90 && g - r.max(b) >= 100
}

/// The most red or blue in an own bar's fill as the game draws it, which is about 16. A bar with
/// light on it has more, and so has bright green floor: 48 and up.
const VIVID: u8 = 36;

/// Green with too much red or blue in it for a bar's fill, unless light lies on the bar.
fn is_pale_green(p: &[u8]) -> bool {
    is_ally_fill(p) && p[0].max(p[2]) > VIVID
}

fn is_enemy_fill(p: &[u8]) -> bool {
    let (r, g, b) = (p[0] as i32, p[1] as i32, p[2] as i32);
    r >= 150 && g <= 70 && b <= 70 && r - g.max(b) >= 110
}

/// Dark navy of the bar frame and its empty part.
fn is_bar_frame(p: &[u8]) -> bool {
    let (r, g, b) = (p[0] as i32, p[1] as i32, p[2] as i32);
    r.max(g).max(b) <= 70 && b + 4 >= r
}

fn fill_color(p: &[u8]) -> Option<BarColor> {
    if is_ally_fill(p) {
        Some(BarColor::Ally)
    } else if is_enemy_fill(p) {
        Some(BarColor::Enemy)
    } else {
        None
    }
}

/// Pixels looked at together for any fill.
const LOOK: usize = 32;

wide! {
    /// Puts which [`LOOK`]s of a line may hold a fill's pixel in `out`: every one that does passes.
    fn may_fill(line: &[[u8; 4]], out: &mut Vec<usize>) {
        // Whole words and no branches, so that the compiler does several pixels at once.
        let may_be = |p: &[u8; 4]| {
            let p = u32::from_le_bytes(*p);
            let (r, g, b) = (p & 0xff, p >> 8 & 0xff, p >> 16 & 0xff);
            u32::from((b <= 90) & (((g >= 150) & (r <= 90)) | ((r >= 150) & (g <= 70))))
        };
        let any = |pixels: &[[u8; 4]]| pixels.iter().fold(0, |any, p| any | may_be(p)) != 0;
        let (looks, rest) = line.as_chunks::<LOOK>();
        out.clear();
        out.extend(looks.iter().enumerate().filter(|(_, l)| any(&l[..])).map(|(i, _)| i));
        if any(rest) {
            out.push(looks.len());
        }
    }
}

/// One horizontal run of fill-coloured pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Run {
    color: BarColor,
    y: u32,
    x0: u32,
    x1: u32,
    pixels: u32,
    /// Whether its last pixel is pale green.
    pale: bool,
}

fn find_root(parent: &mut [usize], mut i: usize) -> usize {
    while parent[i] != i {
        parent[i] = parent[parent[i]];
        i = parent[i];
    }
    i
}

fn union(parent: &mut [usize], a: usize, b: usize) {
    let (ra, rb) = (find_root(parent, a), find_root(parent, b));
    if ra != rb {
        parent[ra] = rb;
    }
}

/// Joins each run with the runs on the row above that it touches and shares a colour with.
/// Each row's runs are sorted left to right and don't overlap, so one sweep over both rows finds
/// every touching pair: whichever run ends first can touch nothing further along the other row.
fn join_rows(
    runs: &[Run],
    above: std::ops::Range<usize>,
    row: std::ops::Range<usize>,
    parent: &mut [usize],
) {
    let (mut i, mut j) = (row.start, above.start);
    while i < row.end && j < above.end {
        let (a, b) = (runs[i], runs[j]);
        if a.color == b.color && a.x0 <= b.x1 && a.x1 >= b.x0 {
            union(parent, i, j);
        }
        if a.x1 < b.x1 {
            i += 1;
        } else {
            j += 1;
        }
    }
}

/// Finds health bar fills, keeping its buffers from one image to the next.
#[derive(Default)]
pub struct FillFinder {
    looks: Vec<usize>,
    runs: Vec<Run>,
    row_start: Vec<usize>,
    parent: Vec<usize>,
    blobs: Vec<Option<(BarFill, u32)>>,
}

/// Finds health bar fills in the whole image, `s` pixels per reference unit: as
/// [`FillFinder::find`], with buffers of its own.
pub fn find_fills(img: &RgbaImage, s: f32) -> Vec<BarFill> {
    FillFinder::default().find(img, s)
}

impl FillFinder {
    /// Finds health bar fills in the whole image, `s` pixels per reference unit: horizontal
    /// colour runs (bridging the short dividers between bar segments) joined into connected
    /// blobs, kept when a blob is bar-shaped: thin, wide enough and mostly solid. Sorted top to
    /// bottom, then left to right.
    pub fn find(&mut self, img: &RgbaImage, s: f32) -> Vec<BarFill> {
        let reach = (5.0 * s).max(3.0) as u32;
        self.scan(img, reach, (3.0 * s).max(2.0) as u32);
        self.join();
        self.gather();
        let (min_h, max_h) = ((3.0 * s).max(2.0) as u32, (12.0 * s).ceil() as u32);
        let min_w = (14.0 * s) as u32;
        let mut out: Vec<BarFill> = self
            .blobs
            .iter()
            .flatten()
            .filter(|(f, pixels)| {
                let area = f.width() * f.height();
                f.height() >= min_h
                    && f.height() <= max_h
                    && f.width() >= min_w
                    && f.width() >= f.height() * 3
                    && *pixels as f32 >= area as f32 * 0.6
            })
            .map(|(f, _)| *f)
            .filter(|f| is_bar(img, f, s))
            .collect();
        out.sort_by_key(|f| (f.y0, f.x0));
        out
    }

    /// Every row's runs, and where each row's start, with the end after the last. A run's next
    /// pixel is at most `reach` on, and at most `divider` on from a fill to pale green: a bar's
    /// frame is wider than its dividers, and past it may lie bright green floor.
    fn scan(&mut self, img: &RgbaImage, reach: u32, divider: u32) {
        let (w, h) = img.dimensions();
        let (runs, row_start) = (&mut self.runs, &mut self.row_start);
        let looks = &mut self.looks;
        runs.clear();
        row_start.clear();
        let raw = img.as_raw();
        for y in 0..h {
            row_start.push(runs.len());
            let line = &raw[(y * w * 4) as usize..((y + 1) * w * 4) as usize];
            let mut current: Option<Run> = None;
            let line = line.as_chunks::<4>().0;
            // Hardly any of a board is a fill, so most of it is only looked at in passing.
            may_fill(line, looks);
            let filled = looks.iter().flat_map(|&i| {
                let pixels = &line[i * LOOK..line.len().min((i + 1) * LOOK)];
                let colors = pixels.iter().map(|p| (fill_color(p), is_pale_green(p)));
                ((i * LOOK) as u32..).zip(colors)
            });
            for (x, (color, pale)) in filled {
                let Some(c) = color else { continue };
                let on = |run: &Run| if pale && !run.pale { divider } else { reach };
                match current.as_mut() {
                    Some(run) if run.color == c && x <= run.x1 + on(run) => {
                        run.x1 = x;
                        run.pale = pale;
                        run.pixels += 1;
                    }
                    _ => {
                        if let Some(run) = current.take() {
                            runs.push(run);
                        }
                        current = Some(Run {
                            color: c,
                            y,
                            x0: x,
                            x1: x,
                            pixels: 1,
                            pale,
                        });
                    }
                }
            }
            if let Some(run) = current {
                runs.push(run);
            }
        }
        row_start.push(runs.len());
    }

    /// Joins the runs that touch from row to row.
    fn join(&mut self) {
        self.parent.clear();
        self.parent.extend(0..self.runs.len());
        for rows in self.row_start.windows(3) {
            let (above, row) = (rows[0]..rows[1], rows[1]..rows[2]);
            join_rows(&self.runs, above, row, &mut self.parent);
        }
    }

    /// Each joined blob's box and how many pixels of fill it has, at its root run's index.
    fn gather(&mut self) {
        let blobs = &mut self.blobs;
        blobs.clear();
        blobs.resize(self.runs.len(), None);
        for (i, r) in self.runs.iter().enumerate() {
            let root = find_root(&mut self.parent, i);
            let entry = blobs[root].get_or_insert((
                BarFill {
                    color: r.color,
                    x0: r.x0,
                    y0: r.y,
                    x1: r.x1,
                    y1: r.y,
                },
                0,
            ));
            entry.0.x0 = entry.0.x0.min(r.x0);
            entry.0.x1 = entry.0.x1.max(r.x1);
            entry.0.y0 = entry.0.y0.min(r.y);
            entry.0.y1 = entry.0.y1.max(r.y);
            entry.1 += r.pixels;
        }
    }
}

/// Whether a fill is a bar's: the row just above it is the bar's dark frame, and another player's
/// bar also shows its star tick and either runs full or stops at the frame's dark empty part.
/// Red and green in the arena (a lantern, the stripes on a sword) don't look like that.
fn is_bar(img: &RgbaImage, f: &BarFill, s: f32) -> bool {
    if f.y0 == 0 {
        return false;
    }
    let dark = (f.x0..=f.x1)
        .filter(|&x| brightest(img.get_pixel(x, f.y0 - 1)) <= 90)
        .count();
    dark * 5 >= f.width() as usize * 3
        && (f.color == BarColor::Ally
            || (read_star(img, f, s).is_some()
                && (f.width() as f32 >= (FULL_FILL - 4.0) * s || empty_after(img, f, s))))
}

/// Whether a green fill is mostly pale: light on a bar, or scenery.
pub fn is_pale(img: &RgbaImage, fill: &BarFill) -> bool {
    let y = (fill.y0 + fill.y1) / 2;
    let count = |is: fn(&[u8]) -> bool| {
        let pixels = (fill.x0..=fill.x1).map(|x| img.get_pixel(x, y).0);
        pixels.filter(|p| is(p)).count()
    };
    count(is_pale_green) * 2 > count(is_ally_fill)
}

/// Star level from the thin vertical tick just left of the fill, which takes the emblem's metal
/// colour: bronze → 1 star, silver → 2, gold → 3. `None` when the tick is too dark to read or
/// its colour is none of the three.
pub fn read_star(img: &RgbaImage, fill: &BarFill, s: f32) -> Option<u8> {
    let x0 = (fill.x0 as f32 - 7.0 * s).round().max(0.0) as u32;
    let x1 = (fill.x0 as f32 - 3.0 * s).round().max(0.0) as u32;
    let mut samples: Vec<[u8; 3]> = Vec::new();
    for y in fill.y0..=fill.y1.min(img.height() - 1) {
        for x in x0..=x1.min(img.width() - 1) {
            let p = img.get_pixel(x, y);
            if brightest(p) >= 110 {
                samples.push([p[0], p[1], p[2]]);
            }
        }
    }
    if samples.len() < 3 {
        return None;
    }
    let median = |c: usize| {
        let mut v: Vec<u8> = samples.iter().map(|p| p[c]).collect();
        v.sort_unstable();
        v[v.len() / 2] as f32
    };
    let (r, g, b) = (median(0), median(1), median(2));
    if b >= r && g >= 150.0 {
        Some(2)
    } else if r >= b + 60.0 && r >= g {
        Some(if g / r < 0.74 { 1 } else { 3 })
    } else {
        None
    }
}

/// A full bar's fill, reference units: 80 to 84 wide as measured.
const FULL_FILL: f32 = 80.0;

/// Whether a bar shows lost health: its fill stops short and the frame's dark empty part goes on
/// after it. A bar cut short by something drawn over it (another bar, a tooltip) shows no empty
/// part, so it doesn't count.
pub fn is_hurt(img: &RgbaImage, fill: &BarFill, s: f32) -> bool {
    (fill.width() as f32) < (FULL_FILL - 4.0) * s && empty_after(img, fill, s)
}

/// Whether the bar's dark empty part follows its fill.
fn empty_after(img: &RgbaImage, fill: &BarFill, s: f32) -> bool {
    let y = (fill.y0 + fill.y1) / 2;
    let (x0, x1) = (
        fill.x1 + (2.0 * s).ceil() as u32,
        fill.x1 + (8.0 * s).ceil() as u32,
    );
    let xs: Vec<u32> = (x0..=x1).filter(|&x| x < img.width()).collect();
    !xs.is_empty()
        && xs
            .iter()
            .filter(|&&x| is_bar_frame(&img.get_pixel(x, y).0))
            .count()
            * 4
            >= xs.len() * 3
}

/// The furthest a bar's frame ends past its fill's left end, reference units.
const FRAME_FROM_FILL: f32 = 100.0;

/// Right end of the bar's dark frame, which stays full width when the unit is damaged.
pub fn frame_right(img: &RgbaImage, fill: &BarFill, s: f32) -> u32 {
    let y = (fill.y0 + fill.y1) / 2;
    let mut x = fill.x1 + 1;
    // No bar's frame runs further than this past its fill's left end: past it lie other bars and
    // dark floor.
    let limit = (fill.x0 as f32 + FRAME_FROM_FILL * s) as u32;
    let mut misses = 0;
    while x < img.width().min(limit) {
        let p = img.get_pixel(x, y).0;
        if is_bar_frame(&p) || is_ally_fill(&p) || is_enemy_fill(&p) {
            misses = 0;
        } else {
            misses += 1;
            if misses > (2.0 * s).max(2.0) as u32 {
                break;
            }
        }
        x += 1;
    }
    x.saturating_sub(misses + 1).max(fill.x1)
}

/// Paints health bars for tests: the dark frame, the star tick and the fill, as the game draws
/// them at 1440 tall.
#[cfg(test)]
pub(crate) mod paint {
    use image::{Rgba, RgbaImage};

    pub const FLOOR: Rgba<u8> = Rgba([92, 78, 104, 255]);
    const FRAME: Rgba<u8> = Rgba([18, 24, 40, 255]);
    const ALLY: Rgba<u8> = Rgba([16, 254, 16, 255]);
    const ENEMY: Rgba<u8> = Rgba([215, 35, 30, 255]);

    pub fn tick(star: u8) -> Rgba<u8> {
        match star {
            1 => Rgba([205, 127, 50, 255]),
            2 => Rgba([180, 200, 230, 255]),
            _ => Rgba([240, 200, 60, 255]),
        }
    }

    pub fn rect(img: &mut RgbaImage, x0: u32, y0: u32, x1: u32, y1: u32, c: Rgba<u8>) {
        for y in y0..=y1 {
            for x in x0..=x1 {
                img.put_pixel(x, y, c);
            }
        }
    }

    /// A bar whose fill starts at (`x0`, `y0`), `fill` of its 82 pixels full.
    pub fn bar(img: &mut RgbaImage, x0: u32, y0: u32, star: u8, fill: u32, ally: bool) {
        rect(img, x0 - 30, y0 - 3, x0 + 84, y0 + 9, FRAME);
        rect(img, x0 - 7, y0, x0 - 2, y0 + 5, tick(star));
        let c = if ally { ALLY } else { ENEMY };
        rect(img, x0, y0, x0 + fill - 1, y0 + 5, c);
    }
}

#[cfg(test)]
mod tests {
    use super::paint::{FLOOR, bar, rect, tick};
    use super::*;
    use image::Rgba;

    fn floor() -> RgbaImage {
        RgbaImage::from_pixel(400, 120, FLOOR)
    }

    #[test]
    fn a_bar_reads_whose_it_is_and_its_star() {
        for star in 1..=3 {
            let mut img = floor();
            bar(&mut img, 100, 50, star, 82, true);
            let fills = find_fills(&img, 1.0);
            assert_eq!(fills.len(), 1);
            assert_eq!(fills[0].color, BarColor::Ally);
            assert_eq!(read_star(&img, &fills[0], 1.0), Some(star));
            assert!(!is_hurt(&img, &fills[0], 1.0));
        }
    }

    /// Rows of runs as a scan makes them: left to right, apart, of either colour.
    fn random_rows(seed: &mut u64, rows: u32) -> (Vec<Run>, Vec<usize>) {
        let mut next = |n: u64| {
            *seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            (*seed >> 33) % n
        };
        let (mut runs, mut starts) = (Vec::new(), Vec::new());
        for y in 0..rows {
            starts.push(runs.len());
            let mut x = next(6) as u32;
            while x < 200 {
                let w = 1 + next(12) as u32;
                let color = if next(3) == 0 {
                    BarColor::Enemy
                } else {
                    BarColor::Ally
                };
                runs.push(Run {
                    color,
                    y,
                    x0: x,
                    x1: x + w - 1,
                    pixels: w,
                    pale: false,
                });
                x += w + 1 + next(8) as u32;
            }
        }
        starts.push(runs.len());
        (runs, starts)
    }

    #[test]
    fn the_row_sweep_joins_the_runs_that_every_pair_check_joins() {
        let mut seed = 7;
        for _ in 0..200 {
            let (runs, starts) = random_rows(&mut seed, 6);
            let mut swept: Vec<usize> = (0..runs.len()).collect();
            let mut paired = swept.clone();
            for row in 1..starts.len() - 1 {
                let (above, here) = (starts[row - 1]..starts[row], starts[row]..starts[row + 1]);
                join_rows(&runs, above.clone(), here.clone(), &mut swept);
                for i in here {
                    for j in above.clone() {
                        let (a, b) = (runs[i], runs[j]);
                        if a.color == b.color && a.x0 <= b.x1 && a.x1 >= b.x0 {
                            union(&mut paired, i, j);
                        }
                    }
                }
            }
            for i in 0..runs.len() {
                for j in 0..runs.len() {
                    let same = |p: &mut Vec<usize>| find_root(p, i) == find_root(p, j);
                    assert_eq!(same(&mut swept), same(&mut paired), "runs {i} and {j}");
                }
            }
        }
    }

    #[test]
    fn a_finder_reused_on_another_image_finds_that_images_bars() {
        let mut finder = FillFinder::default();
        let mut img = floor();
        bar(&mut img, 100, 50, 2, 82, true);
        bar(&mut img, 250, 20, 1, 82, false);
        assert_eq!(finder.find(&img, 1.0), find_fills(&img, 1.0));
        assert_eq!(finder.find(&img, 1.0).len(), 2);
        assert!(finder.find(&floor(), 1.0).is_empty());
    }

    #[test]
    fn a_short_fill_before_the_empty_frame_is_hurt() {
        let mut img = floor();
        bar(&mut img, 100, 50, 2, 40, true);
        let fills = find_fills(&img, 1.0);
        assert_eq!(fills.len(), 1);
        assert!(is_hurt(&img, &fills[0], 1.0));
    }

    /// Green floor as the brightest arenas have it.
    const GREEN: Rgba<u8> = Rgba([72, 184, 64, 255]);

    #[test]
    fn a_bar_on_bright_green_floor_ends_at_its_frame() {
        let mut img = RgbaImage::from_pixel(400, 120, GREEN);
        bar(&mut img, 100, 50, 2, 82, true);
        let fills = find_fills(&img, 1.0);
        assert_eq!(fills.len(), 1);
        assert_eq!((fills[0].x0, fills[0].x1), (100, 181));
        assert!(!is_pale(&img, &fills[0]));
    }

    #[test]
    fn a_strip_of_green_floor_is_pale() {
        let mut img = floor();
        rect(&mut img, 90, 40, 140, 60, Rgba([18, 24, 40, 255]));
        rect(&mut img, 100, 50, 106, 54, GREEN);
        rect(&mut img, 111, 50, 117, 54, GREEN);
        let fills = find_fills(&img, 1.0);
        assert_eq!(fills.len(), 1);
        assert!(is_pale(&img, &fills[0]));
    }

    #[test]
    fn a_bar_half_lit_up_is_one_bar() {
        let mut img = floor();
        bar(&mut img, 100, 50, 2, 82, true);
        rect(&mut img, 140, 50, 181, 55, Rgba([70, 220, 70, 255]));
        // A divider where the light starts.
        rect(&mut img, 139, 50, 139, 55, Rgba([3, 19, 35, 255]));
        let fills = find_fills(&img, 1.0);
        assert_eq!(fills.len(), 1);
        assert_eq!(fills[0].width(), 82);
    }

    #[test]
    fn red_without_a_bar_around_it_is_no_enemy() {
        // A red stripe on a golden sword, just under a bar: dark above, a bright tick-like
        // left end, but no empty frame after it.
        let mut img = floor();
        bar(&mut img, 100, 30, 1, 82, true);
        rect(&mut img, 140, 40, 170, 44, Rgba([215, 35, 30, 255]));
        rect(&mut img, 130, 40, 139, 44, tick(3));
        rect(&mut img, 171, 40, 200, 44, tick(3));
        let fills = find_fills(&img, 1.0);
        assert_eq!(fills.len(), 1, "{fills:?}");
        assert_eq!(fills[0].color, BarColor::Ally);

        let mut img = floor();
        bar(&mut img, 100, 50, 1, 30, false);
        assert_eq!(find_fills(&img, 1.0)[0].color, BarColor::Enemy);
    }
}
