//! What the ranked boards say of one board, whoever built it: how it placed, the best items on each
//! champion, its usual board at each final level, and what would change it: an emblem, a champion
//! swapped for another, and one who joins ([`Boards::breakdown`]).
//!
//! Few ranked boards are exactly the player's, so most of it comes from those close to it
//! ([`Game::near`]). Every delta is shrunk by its noise. An emblem is compared with boards without any,
//! a swap and a champion who joins with the board as it is.

mod builds;
mod variants;

use std::cmp::Reverse;
use std::collections::BTreeMap;

use serde::Serialize;

use super::numbers::{BoardNo, ItemNo, UnitNo};
use super::tally::{Finish, Placed};
use super::units::Units;
use super::{Boards, LevelCell, Levels, UnitCopy};
use builds::Worn;

/// Fewest boards for an average, a build or a variant.
const MIN_BOARDS: u32 = 25;
/// Fewest boards for a level's usual board.
const MIN_USUAL: u32 = 10;
/// Fewest boards with the board's emblems for only those to count.
const MIN_EMBLEM_BOARDS: usize = 200;
/// Fewest champions for a board to be told from others: hardly a game ends on fewer.
const MIN_TEAM: usize = 6;
/// The largest team a champion joins.
const LARGEST_TEAM: usize = 10;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Breakdown {
    /// The ranked boards with exactly this one's champions, and its emblems. With too few of those,
    /// the ones of its size with a champion or two changed.
    pub games: u32,
    pub exact: bool,
    pub avg_place: f64,
    /// Everyone on the board, in the order asked.
    pub units: Vec<Holder>,
    /// By [`Levels::EACH`].
    pub levels: Vec<LevelBoard>,
    /// Best first, as the lists below.
    pub emblems: Vec<EmblemPick>,
    pub joins: Vec<JoinPick>,
    pub swaps: Vec<SwapPick>,
    /// The components a board uses, the most first.
    pub components: Vec<ComponentUse>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Holder {
    pub unit_id: String,
    /// Its best build, an emblem of the board last; empty for one that seldom holds items.
    pub item_ids: Vec<String>,
}

/// How the board and those close to it placed at a final level.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct LevelBoard {
    #[serde(flatten)]
    pub cell: LevelCell,
    /// The one played most there; empty when none stands out.
    pub unit_ids: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct EmblemPick {
    pub item_id: String,
    pub games: u32,
    pub delta: f64,
    /// Who on the board holds it most.
    pub holder: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct JoinPick {
    pub unit_id: String,
    pub games: u32,
    pub delta: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SwapPick {
    pub out: String,
    pub into: String,
    pub games: u32,
    pub delta: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ComponentUse {
    pub item_id: String,
    pub per_board: f64,
}

/// A ranked board close to the one asked about.
struct Game {
    board: BoardNo,
    finish: Finish,
    /// Champions on it, copies too.
    size: usize,
    units: Units,
    /// Who it lacks of the one asked about, at most [`changes`].
    missing: Units,
}

/// How many champions of a team another board can lack and still be close to it.
fn changes(team: usize) -> usize {
    if team > MIN_TEAM { 2 } else { 1 }
}

impl Boards {
    /// The board with these champions, and an emblem for each of `bonus_traits`. `None` when it's
    /// hardly begun, has a champion these boards don't know, or too few are close to it.
    pub fn breakdown(&self, unit_ids: &[String], bonus_traits: &[String]) -> Option<Breakdown> {
        let units: Vec<UnitNo> = unit_ids
            .iter()
            .map(|id| self.unit(id))
            .collect::<Option<_>>()?;
        let team = Units::of(&units);
        if team.len() < MIN_TEAM {
            return None;
        }
        let emblems: Vec<ItemNo> = bonus_traits
            .iter()
            .filter_map(|id| self.emblem_of(id))
            .collect();

        let near = self.near(team);
        let with = |g: &&Game| self.holds_all(g.board, &emblems);
        let mut pool: Vec<&Game> = near.iter().filter(with).collect();
        let exactly = |g: &&&Game| g.missing == Units::default() && g.size == units.len();
        let exact = placed(pool.iter().filter(exactly));
        if pool.len() < MIN_EMBLEM_BOARDS {
            pool = near.iter().collect();
        }
        let whole = exact.boards >= MIN_BOARDS;
        let shown = if whole {
            exact
        } else {
            placed(pool.iter().filter(|g| g.size == units.len()))
        };
        let avg_place = shown.average().filter(|_| shown.boards >= MIN_BOARDS)?;

        let worn = self.worn(&near, &emblems, &units);
        let builds = self.best_builds(&near, &units, &worn);
        let holder = |(id, items): (&String, Vec<ItemNo>)| Holder {
            unit_id: id.clone(),
            item_ids: items.iter().map(|&i| self.item_id(i).to_owned()).collect(),
        };
        Some(Breakdown {
            games: shown.boards,
            exact: whole,
            avg_place,
            units: unit_ids.iter().zip(builds).map(holder).collect(),
            levels: self.level_boards(&pool, team),
            emblems: self.emblem_picks(&near, &units),
            joins: if units.len() < LARGEST_TEAM {
                self.joins(&pool, team)
            } else {
                Vec::new()
            },
            swaps: self.swaps(&pool, team),
            components: self.components(&pool),
        })
    }

    fn near(&self, team: Units) -> Vec<Game> {
        let most = changes(team.len());
        let game = |board| {
            let on = self.units_of(board);
            let units = Units::of(on);
            let missing = team.without(units);
            (missing.len() <= most).then(|| Game {
                board,
                finish: self.finish(board),
                size: on.len(),
                units,
                missing,
            })
        };
        self.all().filter_map(game).collect()
    }

    fn emblem_of(&self, trait_id: &str) -> Option<ItemNo> {
        let emblem = self.rules.emblems.iter().find(|e| e.trait_id == trait_id)?;
        self.item(&emblem.item)
    }

    /// Whether a board has every one of the items, two of one if it's there twice.
    fn holds_all(&self, b: BoardNo, items: &[ItemNo]) -> bool {
        let count = |of: &[ItemNo], item| of.iter().filter(|&&i| i == item).count();
        let on = self.items_of(b);
        items.iter().all(|&i| count(on, i) >= count(items, i))
    }

    /// How the boards placed at each final level, and the one played most at each.
    fn level_boards(&self, pool: &[&Game], team: Units) -> Vec<LevelBoard> {
        let level = |levels: &Levels| {
            let at = pool.iter().filter(|g| levels.has(self.level(g.board)));
            let mut played: BTreeMap<Units, u32> = BTreeMap::new();
            for g in at.clone().filter(|g| g.units.len() == g.size) {
                *played.entry(g.units).or_default() += 1;
            }
            let most = played
                .into_iter()
                .max_by_key(|&(units, n)| (n, units == team))
                .filter(|&(_, n)| n >= MIN_USUAL);
            let on = most.map(|(units, _)| units).unwrap_or_default();
            LevelBoard {
                cell: placed(at).into(),
                unit_ids: on.iter().map(|u| self.unit_id(u).to_owned()).collect(),
            }
        };
        Levels::EACH.iter().map(level).collect()
    }

    /// Who on the board holds each of its emblems: whoever does most, one each.
    fn worn(&self, near: &[Game], emblems: &[ItemNo], board: &[UnitNo]) -> Vec<Worn> {
        let mut worn: Vec<Worn> = Vec::new();
        for &emblem in emblems {
            let on = self.holders(near, emblem);
            let free = board.iter().filter(|&&u| worn.iter().all(|w| w.by != u));
            let most = free
                .filter_map(|&unit| Some((on.get(&unit)?, Reverse(unit))))
                .max();
            if let Some((_, Reverse(by))) = most {
                worn.push(Worn { emblem, by });
            }
        }
        worn
    }

    /// How often each champion holds an emblem.
    fn holders(&self, near: &[Game], emblem: ItemNo) -> BTreeMap<UnitNo, u32> {
        let mut on = BTreeMap::new();
        for UnitCopy { unit, items, .. } in near.iter().flat_map(|g| self.copies_of(g.board)) {
            if items.contains(&emblem) {
                *on.entry(unit).or_default() += 1;
            }
        }
        on
    }
}

fn placed<'a, G: std::borrow::Borrow<&'a Game>>(games: impl Iterator<Item = G>) -> Placed {
    let mut placed = Placed::default();
    games.for_each(|g| placed.add(g.borrow().finish.place));
    placed
}

#[cfg(test)]
mod tests {
    use super::super::items::THIEFS_GLOVES;
    use super::super::testing::{Sample, strings};
    use super::*;

    const TEAM: [&str; 6] = ["carry", "tank", "a", "b", "c", "d"];
    const FULL: &[&str] = &["blade", "edge", "slayer"];

    /// `n` boards at the level of their size, placed `places` in turn, the first champion holding
    /// `items`.
    fn add(boards: &mut Sample, n: usize, places: &[u8], items: &[&str], units: &[&str]) {
        let held = |(at, &unit)| (unit, if at == 0 { items } else { &[][..] });
        let units: Vec<(&str, &[&str])> = units.iter().enumerate().map(held).collect();
        boards.add(n, "c", units.len() as u8, places, &units);
    }

    /// [`TEAM`] with some of it changed and more after it.
    fn team<'a>(changed: &[(&str, &'a str)], more: &[&'a str]) -> Vec<&'a str> {
        let change = |unit: &'a str| {
            let new = changed.iter().find(|(out, _)| *out == unit);
            new.map_or(unit, |&(_, into)| into)
        };
        TEAM.into_iter()
            .map(change)
            .chain(more.iter().copied())
            .collect()
    }

    fn open(boards: &Sample, team: &[&str], bonus: &[&str]) -> Option<Breakdown> {
        boards.boards().breakdown(&strings(team), &strings(bonus))
    }

    fn items<'a>(found: &'a Breakdown, unit: &str) -> Vec<&'a str> {
        let on = found.units.iter().find(|u| u.unit_id == unit).unwrap();
        on.item_ids.iter().map(String::as_str).collect()
    }

    #[test]
    fn a_board_has_its_own_games_or_with_too_few_those_a_champion_off() {
        let mut b = Sample::default();
        add(&mut b, 24, &[2], &[], &TEAM);
        assert_eq!(open(&b, &TEAM, &[]), None);
        add(&mut b, 36, &[6], &[], &team(&[("d", "e")], &[]));
        // Two off, and of another size: neither says how this one places.
        add(&mut b, 90, &[8], &[], &team(&[("d", "e"), ("c", "f")], &[]));
        add(&mut b, 90, &[1], &[], &team(&[], &["e"]));
        let found = open(&b, &TEAM, &[]).unwrap();
        assert_eq!(
            (found.exact, found.games, found.avg_place),
            (false, 60, 4.4)
        );
        add(&mut b, 1, &[2], &[], &TEAM);
        let found = open(&b, &TEAM, &[]).unwrap();
        assert_eq!((found.exact, found.games, found.avg_place), (true, 25, 2.0));
    }

    #[test]
    fn there_is_nothing_to_say_of_a_board_hardly_begun_or_with_someone_unknown() {
        let mut b = Sample::default();
        add(&mut b, 100, &[4], &[], &TEAM);
        assert_eq!(open(&b, &TEAM[..5], &[]), None);
        assert_eq!(open(&b, &team(&[("d", "gone")], &[]), &[]), None);
        assert_eq!(open(&b, &[], &[]), None);
    }

    #[test]
    fn each_champion_has_its_best_build() {
        let mut b = Sample::default();
        add(&mut b, 300, &[3, 4], FULL, &TEAM);
        add(&mut b, 400, &[5, 6], &["blade", "edge", "whisper"], &TEAM);
        // A handful of lucky boards, and a build nobody can make on purpose.
        add(&mut b, 20, &[1], &["edge", "slayer", "whisper"], &TEAM);
        add(&mut b, 90, &[1], &["blade", "edge", "radiant"], &TEAM);
        let found = open(&b, &TEAM, &[]).unwrap();
        assert_eq!(items(&found, "carry"), FULL);
        assert_eq!(items(&found, "tank"), [""; 0]);
        // Everyone is there in the order asked.
        let ids: Vec<&str> = found.units.iter().map(|u| u.unit_id.as_str()).collect();
        assert_eq!(ids, TEAM);
    }

    #[test]
    fn thiefs_gloves_are_a_whole_build_of_two_components() {
        let mut b = Sample::default();
        add(&mut b, 50, &[4], FULL, &TEAM);
        add(&mut b, 60, &[3], &THIEFS_GLOVES[..1], &TEAM);
        let found = open(&b, &TEAM, &[]).unwrap();
        assert_eq!(items(&found, "carry"), THIEFS_GLOVES[..1]);
        let used = |id: &str| found.components.iter().find(|c| c.item_id == id);
        assert!((used("glove").unwrap().per_board - 170.0 / 110.0).abs() < 1e-9);
    }

    #[test]
    fn an_emblem_goes_on_its_usual_holder_and_is_compared_with_boards_without_any() {
        let mut b = Sample::default();
        add(&mut b, 300, &[4, 5], FULL, &TEAM);
        add(&mut b, 60, &[2, 3], &["blade", "edge", "jazz"], &TEAM);
        let found = open(&b, &TEAM, &[]).unwrap();
        let [jazz] = &found.emblems[..] else {
            panic!("{found:?}")
        };
        assert!(jazz.delta < -1.0 && jazz.games == 60);
        assert_eq!(jazz.holder.as_deref(), Some("carry"));
        assert_eq!(items(&found, "carry"), FULL);

        // Counted on the board, it's worn, and its own games are the ones that count.
        let found = open(&b, &TEAM, &["Jazz"]).unwrap();
        assert_eq!((found.exact, found.games, found.avg_place), (true, 60, 2.5));
        assert_eq!(items(&found, "carry"), ["blade", "edge", "jazz"]);
        // Two of them are on none of these.
        let found = open(&b, &TEAM, &["Jazz", "Jazz"]).unwrap();
        assert_eq!((found.exact, found.games), (false, 360));
    }

    #[test]
    fn a_seldom_held_emblem_takes_the_weakest_slot_of_the_usual_build() {
        let mut b = Sample::default();
        add(&mut b, 300, &[3, 4], FULL, &TEAM);
        add(&mut b, 300, &[5, 6], &["blade", "edge", "whisper"], &TEAM);
        add(&mut b, 300, &[4], &["edge", "slayer", "whisper"], &TEAM);
        // Too few to say what goes beside it.
        add(&mut b, 10, &[1], &["whisper", "edge", "jazz"], &TEAM);
        // The usual build is blade, edge and slayer, and boards did better without blade.
        let found = open(&b, &TEAM, &["Jazz"]).unwrap();
        assert_eq!(items(&found, "carry"), ["slayer", "edge", "jazz"]);
    }

    #[test]
    fn a_swap_and_who_joins_are_compared_with_the_board_as_it_is() {
        let mut b = Sample::default();
        add(&mut b, 300, &[4, 5], &[], &TEAM);
        add(&mut b, 100, &[6], &[], &team(&[("d", "e")], &[]));
        add(&mut b, 24, &[1], &[], &team(&[("d", "f")], &[]));
        add(&mut b, 200, &[4], &[], &team(&[], &["e"]));
        add(&mut b, 100, &[2], &[], &team(&[], &["f"]));
        let found = open(&b, &TEAM, &[]).unwrap();
        let swaps: Vec<_> = found
            .swaps
            .iter()
            .map(|s| (s.out.as_str(), s.into.as_str(), s.games, s.delta > 1.0))
            .collect();
        assert_eq!(swaps, [("d", "e", 100, true)]);
        let joins: Vec<_> = found
            .joins
            .iter()
            .map(|j| (j.unit_id.as_str(), j.games, j.delta < 0.0))
            .collect();
        assert_eq!(joins, [("f", 100, true), ("e", 200, false)]);
    }

    #[test]
    fn a_swap_moves_the_board_as_the_search_says_it_does() {
        let mut b = Sample::default();
        add(&mut b, 300, &[4, 5], &[], &TEAM);
        add(&mut b, 100, &[2, 3], &[], &team(&[("d", "e")], &[]));
        add(&mut b, 80, &[3], &[], &team(&[], &["e"]));
        add(&mut b, 80, &[4], &[], &team(&[], &["f"]));
        let found = open(&b, &TEAM, &[]).unwrap();
        let fit = b.boards().fit(&strings(&TEAM), "e", Levels::default());
        assert_eq!(found.swaps[0].delta, fit.replaces[0].change.delta);
        let joins = found.joins.iter().find(|j| j.unit_id == "e");
        assert_eq!(joins.unwrap().delta, fit.joins.unwrap().delta);
    }

    #[test]
    fn nobody_joins_a_full_team() {
        let mut b = Sample::default();
        let ten = team(&[], &["e", "f", "g", "h"]);
        add(&mut b, 100, &[5], &[], &ten[..9]);
        add(&mut b, 100, &[4], &[], &ten);
        add(&mut b, 100, &[3], &[], &[&ten[..9], &["i"]].concat());
        add(&mut b, 100, &[2], &[], &[&ten[..], &["i"]].concat());
        assert!(open(&b, &ten, &[]).unwrap().joins.is_empty());
        assert!(!open(&b, &ten[..9], &[]).unwrap().joins.is_empty());
    }

    #[test]
    fn a_level_has_the_board_played_most_there() {
        let mut b = Sample::default();
        let eight = team(&[], &["e", "f"]);
        let nine = team(&[], &["e", "f", "g"]);
        add(&mut b, 40, &[5], &[], &eight);
        add(&mut b, 30, &[3], &[], &nine);
        add(&mut b, 9, &[1], &[], &team(&[], &["e", "f", "g", "h"]));
        let found = open(&b, &eight, &[]).unwrap();
        let sizes: Vec<_> = found
            .levels
            .iter()
            .map(|l| (l.unit_ids.len(), l.cell.boards))
            .collect();
        assert_eq!(sizes, [(0, 0), (8, 40), (9, 30), (0, 9)]);
        assert_eq!(found.levels[2].cell.average, Some(3.0));
    }
}
