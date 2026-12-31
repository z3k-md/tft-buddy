//! How boards are compared.
//!
//! Final level and the number of items drive placement more than which items they are, so every
//! comparison is between boards alike in both ([`Cell`]).

use crate::stats::PLACEMENT_VARIANCE;

/// Fewest boards without it in a cell for the cell to be compared.
const MIN_CONTROL: u32 = 10;

/// Boards alike enough to compare: their final level, and their items two by two.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Cell(u8);

impl Cell {
    pub const COUNT: usize = 13 * 7;

    pub fn of(level: u8, items: usize) -> Self {
        Self(level.min(12) * 7 + items.min(12) as u8 / 2)
    }

    /// Below [`Cell::COUNT`].
    pub fn index(self) -> usize {
        self.0.into()
    }
}

/// How a board ended: the boards it compares with, and its placement.
#[derive(Debug, Clone, Copy)]
pub(super) struct Finish {
    pub cell: Cell,
    pub place: u8,
}

/// Boards, and their placements added up.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Placed {
    pub boards: u32,
    pub places: u32,
}

impl Placed {
    pub fn average(self) -> Option<f64> {
        (self.boards > 0).then(|| f64::from(self.places) / f64::from(self.boards))
    }

    pub fn add(&mut self, place: u8) {
        self.boards += 1;
        self.places += u32::from(place);
    }

    fn plus(self, other: Self) -> Self {
        Self {
            boards: self.boards + other.boards,
            places: self.places + other.places,
        }
    }
}

impl std::iter::Sum for Placed {
    fn sum<I: Iterator<Item = Self>>(all: I) -> Self {
        all.fold(Self::default(), Self::plus)
    }
}

/// How some boards placed, by [`Cell`].
#[derive(Debug, Clone, Copy)]
pub(super) struct Tally([Placed; Cell::COUNT]);

impl Default for Tally {
    fn default() -> Self {
        Self([Placed::default(); Cell::COUNT])
    }
}

impl FromIterator<Finish> for Tally {
    fn from_iter<I: IntoIterator<Item = Finish>>(finishes: I) -> Self {
        let mut tally = Self::default();
        finishes.into_iter().for_each(|f| tally.add(f));
        tally
    }
}

impl Tally {
    pub fn add(&mut self, finish: Finish) {
        self.0[usize::from(finish.cell.0)].add(finish.place);
    }

    pub fn total(&self) -> Placed {
        self.0.iter().copied().sum()
    }

    pub fn boards(&self) -> u32 {
        self.total().boards
    }

    /// These boards and those of `other`.
    pub fn plus(&self, other: &Self) -> Self {
        Self(std::array::from_fn(|cell| self.0[cell].plus(other.0[cell])))
    }

    /// These boards but for `some`, which are all among them.
    pub fn less(&self, some: &Self) -> Self {
        Self(std::array::from_fn(|cell| Placed {
            boards: self.0[cell].boards - some.0[cell].boards,
            places: self.0[cell].places - some.0[cell].places,
        }))
    }

    /// These boards against `others`, which hold none of them.
    pub fn against(&self, others: &Self) -> Option<Delta> {
        self.against_rest(&self.plus(others))
    }

    /// These boards against the rest of `whole`, which contains them, each cell weighted by its
    /// share of these. Cells with too few other boards are skipped; `None` when none compares.
    pub fn against_rest(&self, whole: &Self) -> Option<Delta> {
        let (mut boards, mut sum, mut variance) = (0.0, 0.0, 0.0);
        for (these, all) in self.0.iter().zip(&whole.0) {
            let others = all.boards - these.boards;
            if these.boards == 0 || others < MIN_CONTROL {
                continue;
            }
            let (n, others) = (f64::from(these.boards), f64::from(others));
            boards += n;
            sum += f64::from(these.places) - n * f64::from(all.places - these.places) / others;
            variance += n * n * (1.0 / n + 1.0 / others);
        }
        (boards > 0.0).then(|| Delta {
            mean: sum / boards,
            noise: (PLACEMENT_VARIANCE * variance).sqrt() / boards,
        })
    }
}

/// A difference in average placement and its standard error.
#[derive(Clone, Copy)]
pub(super) struct Delta {
    mean: f64,
    noise: f64,
}

impl Delta {
    /// Moved towards none, the more so the noisier it is against `spread`, how far such
    /// differences usually go (a standard deviation).
    pub fn shrunk(self, spread: f64) -> f64 {
        let spread = spread * spread;
        self.mean * spread / (spread + self.noise * self.noise)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `n` boards at a level with six items, all placed the same.
    fn placed(n: usize, level: u8, place: u8) -> Tally {
        let cell = Cell::of(level, 6);
        std::iter::repeat_n(Finish { cell, place }, n).collect()
    }

    /// The difference before it's shrunk.
    fn mean(these: &Tally, others: &Tally) -> Option<f64> {
        these.against(others).map(|d| d.mean)
    }

    #[test]
    fn boards_compare_only_with_others_at_their_level_and_number_of_items() {
        // Better boards, but only for being a level higher more often.
        let these = placed(300, 9, 3).plus(&placed(100, 8, 5));
        let others = placed(100, 9, 3).plus(&placed(300, 8, 5));
        assert_eq!(mean(&these, &others), Some(0.0));
        // One place better on three of four boards.
        let others = placed(100, 9, 4).plus(&placed(300, 8, 5));
        assert_eq!(mean(&these, &others), Some(-0.75));
        // Nine boards are too few to compare with: only level 8 counts.
        let others = placed(9, 9, 8).plus(&placed(10, 8, 4));
        assert_eq!(mean(&these, &others), Some(1.0));
        assert_eq!(mean(&these, &placed(300, 10, 8)), None);
        // Items count two by two.
        assert_eq!(Cell::of(9, 6), Cell::of(9, 7));
        assert_ne!(Cell::of(9, 7), Cell::of(9, 8));
    }

    #[test]
    fn a_difference_shrinks_by_its_noise_against_the_usual_spread() {
        let shrunk = |n| {
            let delta = placed(n, 9, 3).against(&placed(n, 9, 4)).unwrap();
            delta.shrunk(0.5_f64.sqrt())
        };
        // Placements vary by 5.25, so 21 boards against 21 have a noise of the square root of 0.5.
        assert!((shrunk(21) + 0.5).abs() < 1e-12);
        // Four times the boards halve it.
        assert!((shrunk(84) + 0.8).abs() < 1e-12);
    }
}
