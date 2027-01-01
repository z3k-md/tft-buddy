//! What the ranked boards say of one board, whoever built it: how it placed, the best items on each
//! champion, its usual board at each final level, and what would change it: an emblem, a champion
//! swapped for another, and one who joins ([`Boards::breakdown`]).
//!
//! Few ranked boards are exactly the player's, so most of it comes from those close to it
//! ([`Boards::near`]). Every delta is shrunk by its noise. An emblem is compared with boards without any,
//! a swap and a champion who joins with the board as it is.

mod builds;
mod variants;

use std::cmp::Reverse;
use std::collections::BTreeMap;

use serde::Serialize;
use ts_rs::TS;

use super::fit::Change;
use super::items::SLOTS;
use super::numbers::{BoardNo, ItemNo, UnitNo};
use super::tally::{Ended, Placed};
use super::units::Units;
use super::{Boards, LevelCell, Levels, MIN_SHOWN, UnitCopy};
use builds::WornEmblem;

/// Fewest boards for a level's usual board.
const MIN_USUAL: u32 = 10;
/// Fewest boards with the board's emblems for only those to count.
const MIN_EMBLEM_BOARDS: usize = 200;
/// Fewest champions for a board to be told from others: hardly a game ends on fewer.
pub const MIN_TEAM: usize = 6;
/// The largest team a champion joins.
const LARGEST_TEAM: usize = 10;

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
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

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
pub struct Holder {
    pub unit_id: String,
    /// Its best build, an emblem of the board last; empty for one that seldom holds items.
    pub item_ids: Vec<String>,
}

/// How the board and those close to it placed at a final level.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
pub struct LevelBoard {
    #[serde(flatten)]
    pub cell: LevelCell,
    /// The one played most there; empty when none stands out.
    pub unit_ids: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
pub struct EmblemPick {
    pub item_id: String,
    #[serde(flatten)]
    pub change: Change,
    /// Who on the board holds it most.
    pub holder: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
pub struct JoinPick {
    pub unit_id: String,
    #[serde(flatten)]
    pub change: Change,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
pub struct SwapPick {
    pub out: String,
    pub into: String,
    #[serde(flatten)]
    pub change: Change,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
pub struct ComponentUse {
    pub item_id: String,
    pub per_board: f64,
}

/// The board asked about.
struct AskedBoard {
    units: Vec<UnitNo>,
    team: Units,
    /// `None` for one on none of these boards.
    emblems: Vec<Option<ItemNo>>,
}

impl AskedBoard {
    /// `None` when it's hardly begun, or has a champion these boards don't know.
    fn of(boards: &Boards, unit_ids: &[String], bonus_traits: &[String]) -> Option<Self> {
        let units = unit_ids.iter().map(|id| boards.unit(id));
        let units: Vec<UnitNo> = units.collect::<Option<_>>()?;
        let team = Units::of(&units);
        let emblems = bonus_traits.iter().map(|id| boards.emblem_of(id));
        (team.len() >= MIN_TEAM).then(|| Self {
            units,
            team,
            emblems: emblems.collect(),
        })
    }
}

/// How the board asked about placed.
struct Found<'a> {
    /// The boards close to it that say what goes with it: those with its emblems, if there are enough.
    pool: Vec<&'a Game>,
    games: u32,
    exact: bool,
    avg_place: f64,
}

/// A ranked board close to the one asked about.
struct Game {
    board: BoardNo,
    finish: Ended,
    /// Champions on it, copies too.
    size: usize,
    units: Units,
    /// Who it lacks of the one asked about, at most [`changes`].
    missing: Units,
}

/// How often each champion holds each emblem.
type EmblemHolders = BTreeMap<ItemNo, BTreeMap<UnitNo, u32>>;

/// Who of `among` holds an emblem most.
fn usual_holder(
    on: &EmblemHolders,
    emblem: ItemNo,
    among: impl Iterator<Item = UnitNo>,
) -> Option<UnitNo> {
    let on = on.get(&emblem)?;
    let most = among.filter_map(|unit| Some((on.get(&unit)?, Reverse(unit))));
    most.max().map(|(_, Reverse(unit))| unit)
}

/// How many champions of a team another board can lack and still be close to it.
fn changes(team: usize) -> usize {
    if team > MIN_TEAM { 2 } else { 1 }
}

impl Boards {
    /// The board with these champions, and an emblem for each of `bonus_traits`. `None` when it's
    /// hardly begun, has a champion these boards don't know, or too few are close to it.
    pub fn breakdown(&self, unit_ids: &[String], bonus_traits: &[String]) -> Option<Breakdown> {
        let asked = AskedBoard::of(self, unit_ids, bonus_traits)?;
        let near = self.near(asked.team);
        let found = self.found(&asked, &near)?;
        let holders = self.emblem_holders(&near);
        let (joins, swaps) = self.joins_and_swaps(&found.pool, asked.team);
        let builds = self.builds_on(&asked, &near, &holders);
        let holder = |(id, items): (&String, Vec<ItemNo>)| Holder {
            unit_id: id.clone(),
            item_ids: items.iter().map(|&i| self.item_id(i).to_owned()).collect(),
        };
        Some(Breakdown {
            games: found.games,
            exact: found.exact,
            avg_place: found.avg_place,
            units: unit_ids.iter().zip(builds).map(holder).collect(),
            levels: self.level_boards(&found.pool, asked.team),
            emblems: self.emblem_picks(&near, &holders, &asked.units),
            joins: if asked.units.len() < LARGEST_TEAM {
                joins
            } else {
                Vec::new()
            },
            swaps,
            components: self.components(&found.pool),
        })
    }

    /// Who of a team, given with its +1 traits, has a full build; nobody when it has no
    /// [`Self::breakdown`].
    pub fn full_builds(&self, unit_ids: &[String], bonus_traits: &[String]) -> Vec<String> {
        let builds = || {
            let asked = AskedBoard::of(self, unit_ids, bonus_traits)?;
            let near = self.near(asked.team);
            self.found(&asked, &near)?;
            Some(self.builds_on(&asked, &near, &self.emblem_holders(&near)))
        };
        let builds = builds().unwrap_or_default();
        // Thief's Gloves, one item, go on whoever is left.
        let full = unit_ids
            .iter()
            .zip(builds)
            .filter(|(_, b)| b.len() >= SLOTS);
        full.map(|(id, _)| id.clone()).collect()
    }

    /// What `near`, the boards close to the one asked about, say of it; `None` when they're too few.
    fn found<'a>(&self, asked: &AskedBoard, near: &'a [Game]) -> Option<Found<'a>> {
        // No board has an emblem these don't know.
        let emblems: Option<Vec<ItemNo>> = asked.emblems.iter().copied().collect();
        let with = |g: &&Game| emblems.as_ref().is_some_and(|e| self.holds_all(g.board, e));
        let mut pool: Vec<&Game> = near.iter().filter(with).collect();
        let units = sorted(&asked.units);
        let same = |g: &&Game| g.size == units.len() && sorted(self.units_of(g.board)) == units;
        let own = placed(pool.iter().copied().filter(same));
        let alike = |pool: &[&Game]| placed(pool.iter().copied().filter(|g| g.size == units.len()));
        if pool.len() < MIN_EMBLEM_BOARDS || alike(&pool).boards < MIN_SHOWN {
            pool = near.iter().collect();
        }
        let exact = own.boards >= MIN_SHOWN;
        let shown = if exact { own } else { alike(&pool) };
        let avg_place = shown.average().filter(|_| shown.boards >= MIN_SHOWN)?;
        Some(Found {
            pool,
            games: shown.boards,
            exact,
            avg_place,
        })
    }

    /// The best build on each champion of the board, its emblems on whoever usually holds them.
    fn builds_on(
        &self,
        asked: &AskedBoard,
        near: &[Game],
        holders: &EmblemHolders,
    ) -> Vec<Vec<ItemNo>> {
        let emblems: Vec<ItemNo> = asked.emblems.iter().flatten().copied().collect();
        let worn = worn(holders, &emblems, &asked.units);
        self.best_builds(near, &asked.units, &worn)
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
        self.item(&self.catalog.emblem(trait_id)?.id)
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
                // Averaged from MIN_BOARDS, not MIN_SHOWN as the rest is.
                cell: placed(at.copied()).into(),
                unit_ids: on.iter().map(|u| self.unit_id(u).to_owned()).collect(),
            }
        };
        Levels::EACH.iter().map(level).collect()
    }

    fn emblem_holders(&self, near: &[Game]) -> EmblemHolders {
        let mut on = EmblemHolders::new();
        for UnitCopy { unit, items, .. } in near.iter().flat_map(|g| self.copies_of(g.board)) {
            for &emblem in items.iter().filter(|&&i| self.about(i).emblem) {
                *on.entry(emblem).or_default().entry(unit).or_default() += 1;
            }
        }
        on
    }
}

/// Who on the board holds each of its emblems: whoever does most, one each.
fn worn(holders: &EmblemHolders, emblems: &[ItemNo], board: &[UnitNo]) -> Vec<WornEmblem> {
    let mut worn: Vec<WornEmblem> = Vec::new();
    for &emblem in emblems {
        let free = board.iter().copied();
        let free = free.filter(|&u| worn.iter().all(|w| w.by != u));
        if let Some(by) = usual_holder(holders, emblem, free) {
            worn.push(WornEmblem { emblem, by });
        }
    }
    worn
}

fn sorted(units: &[UnitNo]) -> Vec<UnitNo> {
    let mut units = units.to_vec();
    units.sort_unstable();
    units
}

fn placed<'a>(games: impl Iterator<Item = &'a Game>) -> Placed {
    let mut placed = Placed::default();
    games.for_each(|g| placed.add(g.finish.place));
    placed
}

#[cfg(test)]
mod tests {
    use super::super::items::THIEFS_GLOVES;
    use super::super::testing::{MadeUp, strings};
    use super::*;

    const TEAM: [&str; 6] = ["carry", "tank", "a", "b", "c", "d"];
    const FULL: &[&str] = &["blade", "edge", "slayer"];

    /// `n` boards at the level of their size, placed `places` in turn, the first champion holding
    /// `items`.
    fn add(boards: &mut MadeUp, n: usize, places: &[u8], items: &[&str], units: &[&str]) {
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

    fn open(boards: &MadeUp, team: &[&str], bonus: &[&str]) -> Option<Breakdown> {
        boards.boards().breakdown(&strings(team), &strings(bonus))
    }

    fn items<'a>(found: &'a Breakdown, unit: &str) -> Vec<&'a str> {
        let on = found.units.iter().find(|u| u.unit_id == unit).unwrap();
        on.item_ids.iter().map(String::as_str).collect()
    }

    #[test]
    fn a_board_has_its_own_games_or_with_too_few_those_a_champion_off() {
        let mut b = MadeUp::default();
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
    fn a_second_copy_makes_it_another_board_than_a_seventh_champion() {
        let mut b = MadeUp::default();
        let twice = team(&[], &["carry"]);
        add(&mut b, 40, &[6], &[], &team(&[], &["e"]));
        add(&mut b, 24, &[2], &[], &twice);
        assert!(!open(&b, &twice, &[]).unwrap().exact);
        add(&mut b, 1, &[2], &[], &twice);
        let found = open(&b, &twice, &[]).unwrap();
        assert_eq!((found.exact, found.games, found.avg_place), (true, 25, 2.0));
    }

    #[test]
    fn there_is_nothing_to_say_of_a_board_hardly_begun_or_with_someone_unknown() {
        let mut b = MadeUp::default();
        add(&mut b, 100, &[4], &[], &TEAM);
        assert_eq!(open(&b, &TEAM[..5], &[]), None);
        assert_eq!(open(&b, &team(&[("d", "gone")], &[]), &[]), None);
        assert_eq!(open(&b, &[], &[]), None);
    }

    #[test]
    fn each_champion_has_its_best_build() {
        let mut b = MadeUp::default();
        add(&mut b, 300, &[3, 4], FULL, &TEAM);
        add(&mut b, 400, &[5, 6], &["blade", "edge", "whisper"], &TEAM);
        // A handful of lucky boards, and a build nobody can make on purpose.
        add(&mut b, 20, &[1], &["edge", "slayer", "whisper"], &TEAM);
        add(&mut b, 90, &[1], &["blade", "edge", "radiant"], &TEAM);
        let found = open(&b, &TEAM, &[]).unwrap();
        assert_eq!(items(&found, "carry"), FULL);
        assert_eq!(items(&found, "tank"), [""; 0]);
        let full = |team: &[&str]| b.boards().full_builds(&strings(team), &[]);
        assert_eq!(full(&TEAM), ["carry"]);
        assert_eq!(full(&TEAM[..5]), [""; 0]);
        // Everyone is there in the order asked.
        let ids: Vec<&str> = found.units.iter().map(|u| u.unit_id.as_str()).collect();
        assert_eq!(ids, TEAM);
    }

    #[test]
    fn thiefs_gloves_are_a_whole_build_of_two_components() {
        let mut b = MadeUp::default();
        add(&mut b, 50, &[4], FULL, &TEAM);
        add(&mut b, 60, &[3], &THIEFS_GLOVES[..1], &TEAM);
        let found = open(&b, &TEAM, &[]).unwrap();
        assert_eq!(items(&found, "carry"), THIEFS_GLOVES[..1]);
        let used = |id: &str| found.components.iter().find(|c| c.item_id == id);
        assert!((used("glove").unwrap().per_board - 170.0 / 110.0).abs() < 1e-9);
    }

    #[test]
    fn an_emblem_goes_on_its_usual_holder_and_is_compared_with_boards_without_any() {
        let mut b = MadeUp::default();
        add(&mut b, 300, &[4, 5], FULL, &TEAM);
        add(&mut b, 60, &[2, 3], &["blade", "edge", "jazz"], &TEAM);
        let found = open(&b, &TEAM, &[]).unwrap();
        let [jazz] = &found.emblems[..] else {
            panic!("{found:?}")
        };
        assert!(jazz.change.delta < -1.0 && jazz.change.games == 60);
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
    fn boards_without_the_emblem_say_it_when_those_with_it_are_another_size() {
        let mut b = MadeUp::default();
        add(&mut b, 100, &[4], &[], &TEAM);
        let bigger = team(&[], &["e"]);
        add(&mut b, 200, &[2], &["blade", "edge", "jazz"], &bigger);
        let found = open(&b, &TEAM, &["Jazz"]).unwrap();
        assert_eq!((found.exact, found.games), (false, 100));
    }

    #[test]
    fn a_board_with_an_emblem_nobody_had_is_never_exact() {
        let mut b = MadeUp::default();
        add(&mut b, 100, &[4], &[], &TEAM);
        assert!(open(&b, &TEAM, &[]).unwrap().exact);
        let found = open(&b, &TEAM, &["Rock"]).unwrap();
        assert_eq!((found.exact, found.games), (false, 100));
    }

    #[test]
    fn of_a_champions_two_copies_one_wears_the_emblem() {
        let mut b = MadeUp::default();
        add(&mut b, 100, &[4], FULL, &team(&[], &["carry"]));
        add(&mut b, 50, &[3], &["blade", "edge", "jazz"], &TEAM);
        let found = open(&b, &team(&[], &["carry"]), &["Jazz"]).unwrap();
        let worn = |at: usize| found.units[at].item_ids.contains(&"jazz".to_owned());
        assert_eq!((worn(0), worn(6)), (true, false));
    }

    #[test]
    fn a_seldom_held_emblem_takes_the_weakest_slot_of_the_usual_build() {
        let mut b = MadeUp::default();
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
        let mut b = MadeUp::default();
        add(&mut b, 300, &[4, 5], &[], &TEAM);
        add(&mut b, 100, &[6], &[], &team(&[("d", "e")], &[]));
        add(&mut b, 24, &[1], &[], &team(&[("d", "f")], &[]));
        add(&mut b, 200, &[4], &[], &team(&[], &["e"]));
        add(&mut b, 100, &[2], &[], &team(&[], &["f"]));
        let found = open(&b, &TEAM, &[]).unwrap();
        let swaps: Vec<_> = found
            .swaps
            .iter()
            .map(|s| {
                (
                    s.out.as_str(),
                    s.into.as_str(),
                    s.change.games,
                    s.change.delta > 1.0,
                )
            })
            .collect();
        assert_eq!(swaps, [("d", "e", 100, true)]);
        let joins: Vec<_> = found
            .joins
            .iter()
            .map(|j| (j.unit_id.as_str(), j.change.games, j.change.delta < 0.0))
            .collect();
        assert_eq!(joins, [("f", 100, true), ("e", 200, false)]);
    }

    #[test]
    fn a_swap_moves_the_board_as_the_search_says_it_does() {
        let mut b = MadeUp::default();
        add(&mut b, 300, &[4, 5], &[], &TEAM);
        add(&mut b, 100, &[2, 3], &[], &team(&[("d", "e")], &[]));
        add(&mut b, 80, &[3], &[], &team(&[], &["e"]));
        add(&mut b, 80, &[4], &[], &team(&[], &["f"]));
        let found = open(&b, &TEAM, &[]).unwrap();
        let fit = b.boards().fit(&strings(&TEAM), "e", Levels::default());
        assert_eq!(found.swaps[0].change, fit.replaces[0].change);
        let joins = found.joins.iter().find(|j| j.unit_id == "e");
        assert_eq!(joins.unwrap().change, fit.joins.unwrap());
    }

    #[test]
    fn nobody_joins_a_full_team() {
        let mut b = MadeUp::default();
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
        let mut b = MadeUp::default();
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
