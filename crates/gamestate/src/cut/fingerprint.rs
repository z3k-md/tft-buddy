//! Whether two cuts of a region show the same thing, by a coarse fingerprint of each.

use buddy_vision::{Frame, wide};

use super::Region;

/// How many cells of a fingerprint there are each way.
const GRID: u32 = 24;

pub(super) fn fingerprint(region: Region, image: Frame<'_>) -> Vec<u8> {
    let apart = if region == Region::Board { 2 } else { 1 };
    let (w, h) = image.dimensions();
    if w == 0 || h == 0 {
        return Vec::new();
    }
    let (gw, gh) = (GRID.min(w), GRID.min(h));
    // A pixel at x is in column x * gw / w of the grid: where each column starts, and the end.
    let starts = |cells: u32, side: u32| -> Vec<usize> {
        let start = |c: u32| (c * side).div_ceil(cells) as usize;
        (0..=cells).map(start).collect()
    };
    let (columns, rows) = (starts(gw, w), starts(gh, h));
    let mut print = Vec::with_capacity((gw * gh) as usize);
    for row in rows.windows(2) {
        let mut sums = vec![0u64; gw as usize];
        let counted = (row[0]..row[1]).step_by(apart);
        let lines = counted.len();
        for y in counted {
            add_lumas(&mut sums, &columns, image.row(y as u32));
        }
        let cells = sums.iter().zip(columns.windows(2));
        print.extend(cells.map(|(sum, column)| {
            let pixels = (column[1] - column[0]) * lines;
            (sum / pixels as u64) as u8
        }));
    }
    print
}

wide! {
    /// Adds a line's lumas to the sum of the column each is in: `columns` has where each starts,
    /// and the end.
    fn add_lumas(sums: &mut [u64], columns: &[usize], line: &[[u8; 4]]) {
        for (sum, column) in sums.iter_mut().zip(columns.windows(2)) {
            *sum += luma_sum(&line[column[0]..column[1]]);
        }
    }
}

/// The sum of some pixels' [`luma_fast`](crate::pixel::luma_fast). Whole words and no overflow
/// checks (a row's sum is far from one), so that the compiler does several pixels at once.
#[inline(always)]
fn luma_sum(pixels: &[[u8; 4]]) -> u64 {
    let luma = |p: &[u8; 4]| {
        let p = u32::from_le_bytes(*p);
        let red = (p & 0xff).wrapping_mul(77);
        let green = (p >> 8 & 0xff).wrapping_mul(150);
        let blue = (p >> 16 & 0xff).wrapping_mul(29);
        red.wrapping_add(green).wrapping_add(blue) >> 8
    };
    let sum = pixels.iter().fold(0u32, |sum, p| sum.wrapping_add(luma(p)));
    u64::from(sum)
}

/// How far apart two fingerprints are: the largest difference of any cell, or `None` when they
/// aren't of the same kind of crop.
pub fn difference(a: &[u8], b: &[u8]) -> Option<u8> {
    if a.len() != b.len() || a.is_empty() {
        return None;
    }
    a.iter().zip(b).map(|(x, y)| x.abs_diff(*y)).max()
}

/// Two fingerprints of a region's cuts show the same thing to its lane. Cheap and blind to the
/// game's shimmer, so a lane reads only when something changed:
///
/// - most regions are small, and a changed number moves the mean difference over the grid;
/// - the player list is tall, so one HP digit moves one cell and hardly the mean: there, any
///   cell that moved [`CELL_BELOW`] or more is a change, which is finer than any one row;
/// - a unit put down on the board, or a row of the trait list, moves a few cells and hardly the
///   mean either, but so do units standing idle: there, it takes [`MOVED_CELLS`] of them.
pub fn similar(region: Region, a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() || a.is_empty() {
        return false;
    }
    let differences = || a.iter().zip(b).map(|(x, y)| x.abs_diff(*y));
    let total: u32 = differences().map(u32::from).sum();
    let moved = || differences().filter(|d| *d >= CELL_BELOW).count();
    total as f32 / (a.len() as f32) < SIMILAR_BELOW
        && match region {
            Region::Players => moved() == 0,
            Region::Board | Region::Traits => moved() < MOVED_CELLS,
            _ => true,
        }
}

/// Mean luma difference under which two fingerprints are the same picture: the capture's own
/// flicker stays well under it, a changed number in a small crop doesn't.
const SIMILAR_BELOW: f32 = 1.5;
/// Luma difference of one cell under which a tall crop's cell is unchanged: past the flicker the
/// collector already calls the same picture (`collector::log::DUPLICATE_BELOW`).
const CELL_BELOW: u8 = 12;
/// Moved cells that make a change on the board and in the trait list. Over 1,700 seconds of three
/// recordings the mean alone missed 7 of 110 changes and this misses 1, for a tenth more reads of a
/// board that stood still.
const MOVED_CELLS: usize = 4;

#[cfg(test)]
mod tests {
    use image::{Rgba, RgbaImage};

    use super::*;
    use crate::pixel::luma_fast;
    use crate::testing::fill;

    fn print(region: Region, image: &RgbaImage) -> Vec<u8> {
        fingerprint(region, image.into())
    }

    /// The dataset's cuts are told apart by it, so the ones already kept must come out the same.
    #[test]
    fn a_fingerprint_is_the_mean_of_each_cells_pixels_whatever_the_size() {
        let sizes = [
            (1, 1),
            (7, 3),
            (23, 25),
            (24, 24),
            (25, 48),
            (100, 47),
            (135, 48),
            (302, 859),
        ];
        for (w, h) in sizes {
            let image = RgbaImage::from_fn(w, h, |x, y| {
                Rgba([x * 37 + y * 11, x * y * 5, y * 91 + x, 255].map(|v| v as u8))
            });
            let (gw, gh) = (w.min(24), h.min(24));
            let mut cells = vec![(0u64, 0u64); (gw * gh) as usize];
            for (x, y, p) in image.enumerate_pixels() {
                let (sum, n) = &mut cells[(y * gh / h * gw + x * gw / w) as usize];
                *sum += u64::from(luma_fast(p));
                *n += 1;
            }
            let means: Vec<u8> = cells.iter().map(|(sum, n)| (sum / n) as u8).collect();
            assert_eq!(print(Region::Gold, &image), means, "{w}x{h}");
        }
    }

    #[test]
    fn a_small_crop_changes_with_its_mean() {
        let (dark, light) = (vec![100; 400], vec![102; 400]);
        assert!(similar(Region::Gold, &dark, &vec![101; 400]), "flicker");
        assert!(!similar(Region::Gold, &dark, &light));
        assert!(!similar(Region::Gold, &dark, &dark[1..]), "another size");
    }

    #[test]
    fn a_changed_digit_in_a_tall_list_is_seen() {
        let before = RgbaImage::from_pixel(302, 858, Rgba([0, 0, 0, 255]));
        let still = print(Region::Players, &before);
        // One HP digit's worth of pixels.
        let mut after = before.clone();
        fill(&mut after, 180, 400, 8, 14, [255, 255, 255]);
        let after = print(Region::Players, &after);
        assert!(difference(&still, &after).is_some_and(|d| d > 20));
        assert!(!similar(Region::Players, &still, &after));
        let flicker = RgbaImage::from_pixel(302, 858, Rgba([1, 1, 1, 255]));
        assert!(similar(
            Region::Players,
            &still,
            &print(Region::Players, &flicker)
        ));
    }

    #[test]
    fn a_few_cells_moving_is_a_change_on_the_board_and_in_the_trait_list() {
        let still = vec![100; 400];
        let moved = |cells: usize, by: u8| {
            let mut print = still.clone();
            print[..cells].fill(100 + by);
            print
        };
        for region in [Region::Board, Region::Traits] {
            assert!(
                similar(region, &still, &moved(MOVED_CELLS - 1, 40)),
                "idling"
            );
            assert!(!similar(region, &still, &moved(MOVED_CELLS, CELL_BELOW)));
            assert!(
                similar(region, &still, &moved(40, CELL_BELOW - 1)),
                "flicker"
            );
        }
        assert!(similar(
            Region::Gold,
            &still,
            &moved(MOVED_CELLS, CELL_BELOW)
        ));
        assert!(!similar(Region::Players, &still, &moved(1, CELL_BELOW)));
    }
}
