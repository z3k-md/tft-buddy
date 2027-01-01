//! How far apart a region's cuts of a match are kept: at first [`MIN_GAP_MS`], and twice as far each
//! time [`PER_GAME`] of them are thinned out to every other one.

/// The least time between two kept cuts of a region at the start of a game.
pub const MIN_GAP_MS: u64 = 25_000;
/// The most cuts a region keeps from one game; reaching it thins them out.
pub const PER_GAME: usize = 80;

/// The gap at which cuts captured at `times` were kept: [`MIN_GAP_MS`] doubled as often as their mean
/// spacing allows, so a restart mid-game carries on as before. Only a thinned region's gap was
/// ever doubled, and thinning leaves half of [`PER_GAME`]: fewer cuts than that are far apart
/// because the screen was still, or some came over from the match before.
pub fn gap_for(times: &[u64]) -> u64 {
    let mut gap = MIN_GAP_MS;
    if times.len() < PER_GAME / 2 {
        return gap;
    }
    if let [first, .., last] = times {
        let mean = (last - first) / (times.len() as u64 - 1);
        while gap * 2 <= mean {
            gap *= 2;
        }
    }
    gap
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_thinned_region_carries_on_at_a_wider_gap() {
        let kept = |n: u64, gap: u64| (0..n).map(|i| i * gap).collect::<Vec<_>>();
        let thinned = PER_GAME as u64 / 2;
        assert_eq!(gap_for(&kept(thinned, MIN_GAP_MS * 2)), MIN_GAP_MS * 2);
        assert_eq!(gap_for(&kept(thinned, MIN_GAP_MS)), MIN_GAP_MS);
        // A cut from the end of the match before, and the new match's first.
        assert_eq!(gap_for(&kept(2, 900_000)), MIN_GAP_MS);
    }
}
