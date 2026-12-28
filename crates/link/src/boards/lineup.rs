use std::collections::HashMap;
use std::ops::Range;

use super::Boards;
use crate::stats::StatsLineup;

/// Fewest boards that played a lineup for it to be shown, and the levels one is shown for.
const MIN_LINEUP: u32 = 3;
const LINEUP_LEVELS: Range<u8> = 8..11;
/// The most champions a lineup can have.
pub(super) const MAX_FIELDED: usize = 16;

impl Boards {
    /// The whole board played most among `boards`, the higher level on a tie. Boards with two of a
    /// unit are left out: the planner can't field them.
    pub(super) fn top_lineup(&self, boards: &[usize]) -> Option<StatsLineup> {
        let mut counts: HashMap<(u8, [u8; MAX_FIELDED]), u32> = HashMap::new();
        for &b in boards
            .iter()
            .filter(|&&b| LINEUP_LEVELS.contains(&self.level(b)))
        {
            let on = self.units_of(b);
            if on.is_empty() || on.len() > MAX_FIELDED {
                continue;
            }
            // Past the last champion comes a number no champion has.
            let mut units = [u8::MAX; MAX_FIELDED];
            units[..on.len()].copy_from_slice(on);
            units.sort_unstable();
            if units[..on.len()].windows(2).all(|w| w[0] != w[1]) {
                *counts.entry((self.level(b), units)).or_default() += 1;
            }
        }
        let ((level, units), count) = counts
            .into_iter()
            .filter(|&(_, n)| n >= MIN_LINEUP)
            .max_by(|(a, n), (b, m)| n.cmp(m).then_with(|| a.cmp(b)))?;
        let mut unit_ids: Vec<_> = units
            .iter()
            .filter(|&&u| u != u8::MAX)
            .map(|&u| self.unit_id(u).to_owned())
            .collect();
        unit_ids.sort_unstable();
        Some(StatsLineup {
            level,
            unit_ids,
            count,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_lineup_is_the_late_board_played_most_that_the_planner_can_field() {
        let mut b = Boards::default();
        let mut add = |n, level, units: &[&str]| {
            let units: Vec<(&str, &[&str])> = units.iter().map(|&u| (u, &[][..])).collect();
            b.add(n, "comp", level, &[4], &units);
        };
        add(9, 7, &["early"]);
        add(9, 8, &["twin", "twin"]);
        add(3, 8, &["z", "a"]);
        add(3, 9, &["c", "b"]);
        let all: Vec<usize> = (0..b.len()).collect();
        let lineup = |boards: &[usize]| {
            let lineup = b.top_lineup(boards)?;
            Some((lineup.level, lineup.unit_ids.join(" "), lineup.count))
        };
        // The higher level on a tie.
        assert_eq!(lineup(&all), Some((9, "b c".into(), 3)));
        assert_eq!(lineup(&all[..21]), Some((8, "a z".into(), 3)));
        assert_eq!(lineup(&all[..20]), None);
    }
}
