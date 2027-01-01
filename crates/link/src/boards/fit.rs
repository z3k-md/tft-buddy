//! What a champion would change on a board: taking the place of each one there, or joining it.
//!
//! Few ranked boards are exactly the player's, so these are all that have the rest of it, whoever
//! else is with them, compared as [`Tally`] does: at the same final level with as many items.

use std::collections::BTreeMap;

use serde::Serialize;
use ts_rs::TS;

use super::numbers::UnitNo;
use super::tally::{Finish, Tally};
use super::units::Units;
use super::{Boards, Levels, MIN_SHOWN};

/// How far one champion usually moves a board's placement (a standard deviation).
const SPREAD: f64 = 0.4;
/// Fewest champions on a team for boards with it, or all but one of it, to be about that team.
const MIN_FIT_TEAM: usize = 3;

/// Against the board as it is. `None` and left out are those on too few boards.
#[derive(Debug, Clone, Default, PartialEq, Serialize, TS)]
pub struct Fit {
    pub joins: Option<Change>,
    /// By who leaves, best first.
    pub replaces: Vec<Replaced>,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
pub struct Replaced {
    pub unit_id: String,
    #[serde(flatten)]
    pub change: Change,
}

/// How much better boards with the change placed: below 0 is better.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, TS)]
pub struct Change {
    pub delta: f64,
    /// The boards with it.
    pub games: u32,
}

impl Change {
    pub(super) fn between(with: &Tally, without: &Tally) -> Option<Self> {
        let games = with.boards();
        let delta = with.against(without).map(|d| d.shrunk(SPREAD));
        delta
            .filter(|_| games >= MIN_SHOWN)
            .map(|delta| Self { delta, games })
    }
}

/// The boards with a team, or all but one of it, by who else is on them.
#[derive(Default)]
pub(super) struct Close {
    whole: Tally,
    /// The whole ones with each champion too.
    joined: BTreeMap<UnitNo, Tally>,
    /// By who's out and who's in.
    swapped: BTreeMap<(UnitNo, UnitNo), Tally>,
}

impl Close {
    /// A board without `missing` of the team and with `others` beside it.
    pub fn add(&mut self, missing: Units, others: Units, finish: Finish) {
        if missing == Units::default() {
            self.whole.add(finish);
            for unit in others.iter() {
                self.joined.entry(unit).or_default().add(finish);
            }
        } else if let Some(out) = missing.single() {
            for into in others.iter() {
                let swapped = self.swapped.entry((out, into));
                swapped.or_default().add(finish);
            }
        }
    }

    /// The whole ones without `unit`: what it's compared with, joining or swapped in.
    fn without(&self, unit: UnitNo) -> Tally {
        let joined = self.joined.get(&unit);
        joined.map_or(self.whole, |with| self.whole.less(with))
    }

    pub fn joins(&self) -> impl Iterator<Item = (UnitNo, Change)> {
        let joined = self.joined.iter();
        joined.filter_map(|(&unit, with)| Some((unit, Change::between(with, &self.without(unit))?)))
    }

    pub fn swaps(&self) -> impl Iterator<Item = ((UnitNo, UnitNo), Change)> {
        self.swapped.iter().filter_map(|(&swap, with)| {
            let without = self.without(swap.1);
            Some((swap, Change::between(with, &without)?))
        })
    }
}

impl Boards {
    /// `unit` on a board with `team`, by the ranked boards that ended at `levels`. Nothing when
    /// it's there already, or the boards don't know everyone.
    pub fn fit(&self, team: &[String], unit: &str, levels: Levels) -> Fit {
        let known: Option<Vec<UnitNo>> = team.iter().map(|id| self.unit(id)).collect();
        let (Some(team), Some(unit)) = (known, self.unit(unit)) else {
            return Fit::default();
        };
        let team = Units::of(&team);
        if team.has(unit) || team.len() < MIN_FIT_TEAM {
            return Fit::default();
        }

        let unit = Units::of(&[unit]);
        let mut close = Close::default();
        for b in self.all().filter(|&b| levels.has(self.level(b))) {
            let on = Units::of(self.units_of(b));
            close.add(team.without(on), on.shared(unit), self.finish(b));
        }
        let swaps = close.swaps().map(|((out, _), change)| Replaced {
            unit_id: self.unit_id(out).to_owned(),
            change,
        });
        let mut replaces: Vec<Replaced> = swaps.collect();
        replaces.sort_by(|a, b| a.change.delta.total_cmp(&b.change.delta));
        Fit {
            joins: close.joins().next().map(|(_, change)| change),
            replaces,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::testing::{MadeUp, strings};
    use super::*;

    /// `n` boards of these champions at level 8, placed `place`.
    fn add(boards: &mut MadeUp, n: usize, place: u8, units: &[&str]) {
        let units: Vec<(&str, &[&str])> = units.iter().map(|&u| (u, &[][..])).collect();
        boards.add(n, "c", 8, &[place], &units);
    }

    const TEAM: [&str; 3] = ["carry", "tank", "cheap"];

    fn fit(boards: &MadeUp, team: &[&str], unit: &str) -> Fit {
        boards.boards().fit(&strings(team), unit, Levels::default())
    }

    fn replaced(fit: &Fit) -> Vec<(&str, u32, bool)> {
        let rows = fit.replaces.iter();
        rows.map(|r| (r.unit_id.as_str(), r.change.games, r.change.delta < 0.0))
            .collect()
    }

    #[test]
    fn a_champion_joins_the_team_or_takes_a_place_in_it() {
        let mut b = MadeUp::default();
        add(&mut b, 100, 4, &TEAM);
        add(&mut b, 100, 4, &["carry", "tank", "cheap", "bass"]);
        // In for one of them, whoever else is there.
        add(&mut b, 20, 6, &["carry", "tank", "drum"]);
        add(&mut b, 20, 6, &["carry", "tank", "drum", "legend"]);
        add(&mut b, 30, 2, &["drum", "tank", "cheap"]);
        add(&mut b, 50, 3, &["carry", "tank", "cheap", "drum"]);
        // Too few, and ones that lack two of the team or have none of `drum`.
        add(&mut b, 24, 1, &["carry", "cheap", "drum"]);
        add(&mut b, 90, 1, &["carry", "drum"]);
        add(&mut b, 90, 1, &["carry", "tank", "legend"]);
        let fit = fit(&b, &TEAM, "drum");
        assert_eq!(replaced(&fit), [("carry", 30, true), ("cheap", 40, false)]);
        let joins = fit.joins.unwrap();
        assert_eq!(joins.games, 50);
        // A place better, less for the noise.
        assert!((-1.0..-0.4).contains(&joins.delta), "{}", joins.delta);
    }

    #[test]
    fn only_boards_that_ended_at_the_levels_count() {
        let mut b = MadeUp::default();
        add(&mut b, 100, 4, &TEAM);
        add(&mut b, 50, 3, &["carry", "tank", "cheap", "drum"]);
        let at = |level| {
            let levels = Levels {
                from: level,
                to: level,
            };
            b.boards().fit(&strings(&TEAM), "drum", levels).joins
        };
        assert_eq!(at(8).map(|c| c.games), Some(50));
        assert_eq!(at(9), None);
    }

    #[test]
    fn there_is_nothing_to_say_of_one_already_there_or_unknown_or_a_board_hardly_begun() {
        let mut b = MadeUp::default();
        add(&mut b, 100, 4, &TEAM);
        add(&mut b, 100, 3, &["carry", "tank", "cheap", "drum"]);
        assert_eq!(fit(&b, &TEAM, "tank"), Fit::default());
        assert_eq!(fit(&b, &TEAM, "nobody"), Fit::default());
        assert_eq!(
            fit(&b, &["carry", "tank", "nobody"], "drum"),
            Fit::default()
        );
        assert_eq!(fit(&b, &TEAM[..2], "drum"), Fit::default());
    }
}
