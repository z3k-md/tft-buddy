//! How boards are compared.
//!
//! Final level and the number of items drive placement more than which items they are, so every
//! comparison is between boards alike in both ([`cell`]).

/// Fewest boards without it in a cell for the cell to be compared.
const MIN_CONTROL: u32 = 10;
/// The variance of placements in a lobby (1 to 8, one each).
const PLACEMENT_VARIANCE: f64 = 5.25;

/// Boards alike enough to compare: their final level, and their items two by two.
const CELLS: usize = 13 * 7;
pub(super) fn cell(level: u8, items: usize) -> u8 {
    level.min(12) * 7 + items.min(12) as u8 / 2
}

/// Boards and their placements added up, by [`cell`].
#[derive(Clone)]
pub(super) struct Tally([(u32, u32); CELLS]);

impl Default for Tally {
    fn default() -> Self {
        Self([(0, 0); CELLS])
    }
}

/// A difference in average placement and its standard error.
#[derive(Clone, Copy)]
pub(super) struct Delta {
    mean: f64,
    noise: f64,
}

impl Delta {
    /// Moved towards none, the more so the noisier it is.
    pub(super) fn shrunk(self, spread: f64) -> f64 {
        let spread = spread * spread;
        self.mean * spread / (spread + self.noise * self.noise)
    }

    /// Moved towards what is known already.
    pub(super) fn shrunk_towards(self, prior: f64, spread: f64) -> f64 {
        let mean = self.mean - prior;
        prior + Self { mean, ..self }.shrunk(spread)
    }
}

impl Tally {
    pub(super) fn add(&mut self, cell: u8, place: u8) {
        let (n, sum) = &mut self.0[usize::from(cell)];
        *n += 1;
        *sum += u32::from(place);
    }

    /// (boards, placements added up) over every cell.
    pub(super) fn total(&self) -> (u32, u32) {
        self.0
            .iter()
            .fold((0, 0), |(n, sum), l| (n + l.0, sum + l.1))
    }

    pub(super) fn boards(&self) -> u32 {
        self.total().0
    }

    /// These boards and those of `other`.
    pub(super) fn plus(&self, other: &Self) -> Self {
        let mut both = self.clone();
        for (a, b) in both.0.iter_mut().zip(&other.0) {
            *a = (a.0 + b.0, a.1 + b.1);
        }
        both
    }

    /// These boards against the rest of `whole`, which contains them, each cell weighted by its
    /// share of these. Cells with too few other boards are skipped; `None` when none compares.
    pub(super) fn against_rest(&self, whole: &Self) -> Option<Delta> {
        let (mut boards, mut sum, mut variance) = (0.0, 0.0, 0.0);
        for (&(n, places), &(all, all_places)) in self.0.iter().zip(&whole.0) {
            let others = all - n;
            if n == 0 || others < MIN_CONTROL {
                continue;
            }
            let (n, others) = (f64::from(n), f64::from(others));
            boards += n;
            sum += f64::from(places) - n * f64::from(all_places - places) / others;
            variance += n * n * (1.0 / n + 1.0 / others);
        }
        (boards > 0.0).then(|| Delta {
            mean: sum / boards,
            noise: (PLACEMENT_VARIANCE * variance).sqrt() / boards,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `n` boards at a level with six items, all placed the same.
    fn placed(n: usize, level: u8, place: u8) -> Tally {
        let mut tally = Tally::default();
        for _ in 0..n {
            tally.add(cell(level, 6), place);
        }
        tally
    }

    /// The difference before it's shrunk.
    fn mean(some: &Tally, others: &Tally) -> Option<f64> {
        some.against_rest(&some.plus(others)).map(|d| d.mean)
    }

    #[test]
    fn boards_compare_only_with_others_at_their_level_and_number_of_items() {
        // Better boards, but only for being a level higher more often.
        let some = placed(300, 9, 3).plus(&placed(100, 8, 5));
        let others = placed(100, 9, 3).plus(&placed(300, 8, 5));
        assert_eq!(mean(&some, &others), Some(0.0));
        // One place better on three of four boards.
        let others = placed(100, 9, 4).plus(&placed(300, 8, 5));
        assert_eq!(mean(&some, &others), Some(-0.75));
        // Nine boards are too few to compare with: only level 8 counts.
        let others = placed(9, 9, 8).plus(&placed(10, 8, 4));
        assert_eq!(mean(&some, &others), Some(1.0));
        assert_eq!(mean(&some, &placed(300, 10, 8)), None);
        // Items count two by two.
        assert!(cell(9, 6) == cell(9, 7) && cell(9, 7) != cell(9, 8));
    }

    #[test]
    fn a_difference_shrinks_by_its_noise_against_the_usual_spread() {
        let shrunk = |n| {
            let (some, others) = (placed(n, 9, 3), placed(n, 9, 4));
            let delta = some.against_rest(&some.plus(&others)).unwrap();
            delta.shrunk(0.5_f64.sqrt())
        };
        // Placements vary by 5.25, so 21 boards against 21 have a noise of the square root of 0.5.
        assert!((shrunk(21) + 0.5).abs() < 1e-12);
        // Four times the boards halve it.
        assert!((shrunk(84) + 0.8).abs() < 1e-12);
    }
}
