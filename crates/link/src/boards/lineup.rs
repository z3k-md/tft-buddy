use std::collections::HashMap;
use std::ops::Range;

use super::Boards;
use super::numbers::{BoardNo, UnitNo};
use super::units::Units;
use crate::stats::StatsLineup;

/// Fewest boards that played a lineup for it to be shown, and the levels one is shown for.
const MIN_LINEUP: u32 = 3;
const LEVELS: Range<u8> = 8..11;

impl Boards {
    /// The whole board played most among `boards`, the higher level on a tie. Boards with two of a
    /// unit are left out: the planner can't field them.
    pub(super) fn top_lineup(&self, boards: &[BoardNo]) -> Option<StatsLineup> {
        let mut counts: HashMap<(u8, Units), u32> = HashMap::new();
        for &b in boards {
            let (level, on) = (self.level(b), self.units_of(b));
            let units = Units::of(on);
            if LEVELS.contains(&level) && !on.is_empty() && units.len() == on.len() {
                *counts.entry((level, units)).or_default() += 1;
            }
        }
        // Lineups that still tie need an order that never moves.
        let order = |units: Units| units.iter().chain([UnitNo::NONE]);
        let ((level, units), count) = counts
            .into_iter()
            .filter(|&(_, n)| n >= MIN_LINEUP)
            .max_by(|&((level, units), n), &((other, others), m)| {
                let played = (n, level).cmp(&(m, other));
                played.then_with(|| order(units).cmp(order(others)))
            })?;
        let mut unit_ids: Vec<_> = units.iter().map(|u| self.unit_id(u).to_owned()).collect();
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
    use super::super::testing::Sample;
    use super::*;

    #[test]
    fn the_lineup_is_the_late_board_played_most_that_the_planner_can_field() {
        let mut sample = Sample::default();
        let mut add = |n, level, units: &[&str]| {
            let units: Vec<(&str, &[&str])> = units.iter().map(|&u| (u, &[][..])).collect();
            sample.add(n, "comp", level, &[4], &units);
        };
        add(9, 7, &["early"]);
        add(9, 8, &["twin", "twin"]);
        add(3, 8, &["z", "a"]);
        add(3, 9, &["c", "b"]);
        let boards = sample.boards();
        let all: Vec<BoardNo> = boards.all().collect();
        let lineup = |of: &[BoardNo]| {
            let lineup = boards.top_lineup(of)?;
            Some((lineup.level, lineup.unit_ids.join(" "), lineup.count))
        };
        // The higher level on a tie.
        assert_eq!(lineup(&all), Some((9, "b c".into(), 3)));
        assert_eq!(lineup(&all[..21]), Some((8, "a z".into(), 3)));
        assert_eq!(lineup(&all[..20]), None);
    }
}
