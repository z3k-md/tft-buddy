//! The shop odds by level. They're fixed for the set, so the level says them and nothing is read
//! off the screen. Checked against the odds the game showed in eight labelled matches (Dec 23,
//! 2026).

/// The chance of each cost, percent, 1-cost first.
pub type Odds = [u8; 5];

/// By level, level 1 first.
const BY_LEVEL: [Odds; 10] = [
    [100, 0, 0, 0, 0],
    [100, 0, 0, 0, 0],
    [75, 25, 0, 0, 0],
    [55, 30, 15, 0, 0],
    [45, 33, 20, 2, 0],
    [30, 40, 25, 5, 0],
    [16, 30, 43, 10, 1],
    [15, 20, 32, 30, 3],
    [10, 17, 25, 33, 15],
    [5, 10, 20, 40, 25],
];

/// The shop odds at `level`; `None` past the levels there are.
pub fn at(level: u32) -> Option<Odds> {
    let index = usize::try_from(level).ok()?.checked_sub(1)?;
    BY_LEVEL.get(index).copied()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_level_has_odds_that_add_up() {
        for level in 1..=10 {
            let odds = at(level).expect("odds");
            assert_eq!(odds.iter().sum::<u8>(), 100, "level {level}");
        }
        assert_eq!(at(5), Some([45, 33, 20, 2, 0]));
        assert_eq!((at(0), at(11)), (None, None));
    }
}
