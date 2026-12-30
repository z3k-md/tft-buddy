//! One comp opened up in the Meta list: its board with the best items on each champion, and what
//! changes it: an emblem and who holds it, a champion swapped for another, and who joins at the next
//! team sizes. The player's picks among those come back as the board they make
//! ([`Boards::open_comp`]).
//!
//! Every delta stays inside the comp and is shrunk by its noise. An emblem is compared with boards
//! without any, a swap with the board it changes, and a champion who joins with the others who do.

mod builds;
mod variants;

use std::cmp::Reverse;
use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::numbers::{BoardNo, CompNo, ItemNo, UnitNo};
use super::tally::{Finish, Placed, Tally};
use super::units::Units;
use super::{Boards, LevelGrid, UnitCopy};
use builds::Worn;
use variants::Swapped;

/// Fewest boards for a build or a variant to be listed.
const MIN_BOARDS: u32 = 25;
/// Fewest boards that played a lineup with an emblem for the emblem to change the board to it.
const MIN_REARRANGED: u32 = 10;
/// The largest team a champion joins.
const LARGEST_TEAM: usize = 10;

/// A comp and what the player picked to change its board.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
pub struct CompAsk {
    pub key: String,
    /// The board it starts from.
    pub lineup: Vec<String>,
    /// Only its boards with an emblem, or only those without one.
    pub with_emblem: Option<bool>,
    /// An emblem's item id.
    pub emblem: Option<String>,
    pub swap: Option<Swap>,
    /// Champions who join, in order.
    pub adds: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Swap {
    pub out: String,
    pub into: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CompView {
    /// The board the picks make.
    pub board: Vec<BoardUnit>,
    /// The ranked boards with exactly it, and how they placed.
    pub games: u32,
    pub avg_place: Option<f64>,
    /// How all the comp's boards placed, by final level and its carry's star.
    pub levels: LevelGrid,
    /// Best first.
    pub emblems: Vec<EmblemPick>,
    /// Best first.
    pub swaps: Vec<SwapPick>,
    /// Who joins: at the team size after the board's, then after each one picked.
    pub adds: Vec<AddList>,
    /// The components a board uses, the most first.
    pub components: Vec<ComponentUse>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct BoardUnit {
    pub unit_id: String,
    /// Its best build in the comp, a picked emblem last; empty for one that seldom holds items.
    pub item_ids: Vec<String>,
    /// On the board because of a pick.
    pub new: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct EmblemPick {
    pub item_id: String,
    pub games: u32,
    /// `None` when too few boards compare.
    pub delta: Option<f64>,
    /// Who holds it most, at most two.
    pub holders: Vec<EmblemHolderShare>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct EmblemHolderShare {
    pub unit_id: String,
    pub share: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SwapPick {
    pub out: String,
    pub into: String,
    pub games: u32,
    pub delta: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct AddList {
    /// The team's size with one of these.
    pub size: u8,
    pub picked: Option<String>,
    /// Best first.
    pub units: Vec<AddPick>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct AddPick {
    pub unit_id: String,
    pub games: u32,
    /// Of the boards that size.
    pub share: f64,
    pub delta: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ComponentUse {
    pub item_id: String,
    pub per_board: f64,
}

/// One of the comp's boards.
struct Game {
    board: BoardNo,
    finish: Finish,
    /// Champions on it, copies too.
    size: usize,
    units: Units,
    /// No champion twice.
    distinct: bool,
    emblem: bool,
}

impl Boards {
    /// The comp with the player's picks. `None` when these boards don't know the comp, or the board
    /// it starts from. A pick they don't know changes nothing.
    pub fn open_comp(&self, ask: &CompAsk) -> Option<CompView> {
        let at = self.comps.iter().position(|c| c.name.key == ask.key)?;
        let comp = &self.comps[at];
        let unit = |id: &String| self.unit(id);
        let base: Vec<UnitNo> = ask.lineup.iter().map(unit).collect::<Option<_>>()?;
        if base.is_empty() {
            return None;
        }
        let emblem = ask.emblem.as_ref().and_then(|id| self.item(id));
        let emblem = emblem.filter(|&i| self.kind(i).emblem);
        let swap = ask.swap.as_ref().and_then(|s| {
            let (out, into) = (unit(&s.out)?, unit(&s.into)?);
            (base.contains(&out) && !base.contains(&into)).then_some(Swapped { out, into })
        });

        let games: Vec<Game> = comp.boards.iter().map(|&b| self.game(b)).collect();
        let wanted = |g: &&Game| ask.with_emblem.is_none_or(|with| g.emblem == with);
        let pool: Vec<&Game> = games.iter().filter(wanted).collect();
        // A swap is made on the board asked for, even with an emblem that would move it.
        let mut board = match (swap, emblem) {
            (Some(swap), _) => swap.on(&base),
            (None, Some(emblem)) => self.rearranged(&pool, emblem, &base),
            (None, None) => base.clone(),
        };
        let start = board.len();
        for unit in ask.adds.iter().filter_map(unit) {
            if board.len() < LARGEST_TEAM && !board.contains(&unit) {
                board.push(unit);
            }
        }
        let adds = (start..=board.len())
            .filter_map(|n| self.joining(&pool, &board[..n], board.get(n).copied(), emblem))
            .collect();

        let exact = self.exactly(&pool, &board, emblem);
        let worn = emblem.and_then(|emblem| {
            let by = self.holder(&games, emblem, &board)?;
            Some(Worn { emblem, by })
        });
        let builds = self.best_builds(&pool, &board, worn);
        let carry = self.explorer.carry(CompNo(at as u8));
        Some(CompView {
            games: exact.boards,
            avg_place: exact.average(),
            levels: self.comp_levels(carry, pool.iter().map(|g| g.board)),
            emblems: if ask.with_emblem == Some(false) {
                Vec::new()
            } else {
                self.emblem_picks(&games, emblem)
            },
            swaps: self.swaps(&pool, &base, swap),
            adds,
            components: self.components(&pool),
            board: board
                .iter()
                .zip(builds)
                .map(|(unit, items)| BoardUnit {
                    unit_id: self.unit_id(*unit).to_owned(),
                    item_ids: items.iter().map(|&i| self.item_id(i).to_owned()).collect(),
                    new: !base.contains(unit),
                })
                .collect(),
        })
    }

    fn game(&self, b: BoardNo) -> Game {
        let on = self.units_of(b);
        let units = Units::of(on);
        Game {
            board: b,
            finish: self.finish(b),
            size: on.len(),
            units,
            distinct: units.len() == on.len(),
            emblem: self.has_emblem(b),
        }
    }

    fn holds_item(&self, b: BoardNo, item: ItemNo) -> bool {
        self.items_of(b).contains(&item)
    }

    /// How the boards with just these champions placed, holding the emblem if one is picked.
    fn exactly(&self, pool: &[&Game], board: &[UnitNo], emblem: Option<ItemNo>) -> Placed {
        let fielded = Units::of(board);
        let exact = pool.iter().filter(|g| {
            g.size == board.len()
                && g.units == fielded
                && emblem.is_none_or(|e| self.holds_item(g.board, e))
        });
        exact.map(|g| g.finish).collect::<Tally>().total()
    }

    /// The board of `base`'s size played most with an emblem: `base` itself unless enough boards
    /// moved to another.
    fn rearranged(&self, pool: &[&Game], emblem: ItemNo, base: &[UnitNo]) -> Vec<UnitNo> {
        let mut played: BTreeMap<Units, u32> = BTreeMap::new();
        for g in pool
            .iter()
            .filter(|g| g.distinct && g.size == base.len() && self.holds_item(g.board, emblem))
        {
            *played.entry(g.units).or_default() += 1;
        }
        let own = Units::of(base);
        match played
            .into_iter()
            .max_by_key(|&(units, n)| (n, units == own))
        {
            Some((units, n)) if n >= MIN_REARRANGED && units != own => {
                // The champions that stay keep their order.
                let stay = base
                    .iter()
                    .copied()
                    .filter(|&u| units.holds(Units::of(&[u])));
                stay.chain(units.without(own).iter()).collect()
            }
            _ => base.to_vec(),
        }
    }

    /// Who on `board` holds an emblem most, by the boards that field all of it when there are
    /// enough, else by all of the comp's.
    fn holder(&self, games: &[Game], emblem: ItemNo, board: &[UnitNo]) -> Option<UnitNo> {
        let fielded = Units::of(board);
        let mut on = self.holders(
            games.iter().filter(|g| g.units.holds(fielded)),
            emblem,
            board,
        );
        if on.values().sum::<u32>() < MIN_BOARDS {
            on = self.holders(games.iter(), emblem, board);
        }
        let most = on.into_iter().max_by_key(|&(unit, n)| (n, Reverse(unit)));
        most.map(|(unit, _)| unit)
    }

    /// How often each champion of `board` holds the emblem.
    fn holders<'a>(
        &self,
        games: impl Iterator<Item = &'a Game>,
        emblem: ItemNo,
        board: &[UnitNo],
    ) -> BTreeMap<UnitNo, u32> {
        let mut on = BTreeMap::new();
        for UnitCopy { unit, items, .. } in games.flat_map(|g| self.copies_of(g.board)) {
            if items.contains(&emblem) && board.contains(&unit) {
                *on.entry(unit).or_default() += 1;
            }
        }
        on
    }
}

#[cfg(test)]
mod tests {
    use super::super::items::THIEFS_GLOVES;
    use super::super::testing::{Fielded, Sample, strings};
    use super::*;

    /// `n` boards of the comp "c" placed `places` in turn, at the level of their team's size.
    fn add(boards: &mut Sample, n: usize, places: &[u8], units: Fielded) {
        boards.add(n, "c", units.len() as u8, places, units);
    }

    fn open(sample: &Sample, lineup: &[&str], ask: CompAsk) -> CompView {
        let ask = CompAsk {
            key: "c".into(),
            lineup: strings(lineup),
            ..ask
        };
        sample.boards().open_comp(&ask).unwrap()
    }

    /// "carry: blade edge; tank:", a new champion starred.
    fn board(view: &CompView) -> String {
        let units = view.board.iter().map(|u| {
            let star = if u.new { "*" } else { "" };
            format!("{star}{}: {}", u.unit_id, u.item_ids.join(" "))
        });
        units.collect::<Vec<_>>().join("; ")
    }

    const FULL: &[&str] = &["blade", "edge", "slayer"];

    #[test]
    fn it_opens_on_the_board_asked_for_with_each_champions_best_build() {
        let mut b = Sample::default();
        add(&mut b, 300, &[3, 4], &[("carry", FULL), ("tank", &[])]);
        let other = &["blade", "edge", "whisper"];
        add(&mut b, 400, &[5, 6], &[("carry", other), ("tank", &[])]);
        // A handful of lucky boards, and a build nobody can make on purpose.
        let lucky = &["edge", "slayer", "whisper"];
        add(&mut b, 20, &[1], &[("carry", lucky), ("tank", &[])]);
        let radiant = &["blade", "edge", "radiant"];
        add(&mut b, 90, &[1], &[("carry", radiant), ("tank", &[])]);
        let v = open(&b, &["carry", "tank"], CompAsk::default());
        assert_eq!(board(&v), "carry: blade edge slayer; tank: ");
        assert_eq!(v.games, 810);
        assert!(v.emblems.is_empty() && v.adds.is_empty() && v.swaps.is_empty());
    }

    #[test]
    fn what_the_boards_dont_know_opens_nothing_and_changes_nothing() {
        let mut b = Sample::default();
        add(&mut b, 50, &[4], &[("carry", FULL)]);
        let boards = b.boards();
        let ask = |key: &str, lineup: &[&str]| CompAsk {
            key: key.into(),
            lineup: strings(lineup),
            ..CompAsk::default()
        };
        for ask in [ask("gone", &["carry"]), ask("c", &["gone"]), ask("c", &[])] {
            assert_eq!(boards.open_comp(&ask), None, "{ask:?}");
        }
        let known = ask("c", &["carry"]);
        let odd = CompAsk {
            emblem: Some("gone".into()),
            swap: Some(Swap {
                out: "carry".into(),
                into: "gone".into(),
            }),
            adds: strings(&["gone"]),
            ..known.clone()
        };
        assert_eq!(boards.open_comp(&odd), boards.open_comp(&known));
    }

    #[test]
    fn thiefs_gloves_are_a_whole_build_of_two_components() {
        let mut b = Sample::default();
        // Held by few, but they fill every slot of the ones who do.
        let few: Fielded = &[("carry", &[]), ("thief", &THIEFS_GLOVES[..1])];
        add(&mut b, 40, &[4], few);
        add(&mut b, 60, &[4], &[("carry", &[]), ("thief", &[])]);
        let v = open(&b, &["carry", "thief"], CompAsk::default());
        assert!(board(&v).ends_with("thief: DA_ThiefsGloves"));

        let mut b = Sample::default();
        add(&mut b, 50, &[4], &[("carry", FULL)]);
        add(&mut b, 50, &[4], &[("carry", &THIEFS_GLOVES[..1])]);
        let v = open(&b, &["carry"], CompAsk::default());
        let used: Vec<_> = v
            .components
            .iter()
            .map(|c| (c.item_id.as_str(), c.per_board))
            .collect();
        assert_eq!(
            used,
            [("glove", 1.5), ("bow", 1.0), ("sword", 1.0), ("rod", 0.5)]
        );
    }

    #[test]
    fn an_emblem_goes_on_its_usual_holder_and_moves_the_board_when_players_did() {
        let mut b = Sample::default();
        let pair = |b: &mut Sample, n, places: &[u8], on: &[&str], tank: &[&str]| {
            add(b, n, places, &[("carry", on), ("tank", tank)]);
        };
        pair(&mut b, 300, &[4, 5], FULL, &[]);
        pair(&mut b, 60, &[2, 3], &["blade", "edge", "jazz"], &[]);
        pair(&mut b, 10, &[2, 3], &["blade", "edge"], &["jazz"]);
        let with = |emblem: &str| CompAsk {
            emblem: Some(emblem.into()),
            ..CompAsk::default()
        };
        let v = open(&b, &["carry", "tank"], with("jazz"));
        assert_eq!(board(&v), "carry: blade edge jazz; tank: ");
        assert_eq!((v.games, v.avg_place), (70, Some(2.5)));
        let [jazz] = &v.emblems[..] else {
            panic!("{v:?}")
        };
        assert!(jazz.delta.unwrap() < -1.0);
        assert_eq!(jazz.holders[0].unit_id, "carry");
        assert!((jazz.holders[0].share - 60.0 / 70.0).abs() < 1e-9);

        // With this one they field someone else.
        let rocker: Fielded = &[("carry", &["blade", "edge", "rock"]), ("rocker", &[])];
        add(&mut b, 40, &[4], rocker);
        let v = open(&b, &["carry", "tank"], with("rock"));
        assert_eq!(board(&v), "carry: blade edge rock; *rocker: ");

        let mut only = with("jazz");
        only.with_emblem = Some(false);
        only.emblem = None;
        let v = open(&b, &["carry", "tank"], only);
        assert_eq!((v.games, v.emblems.len()), (300, 0));
        let only = CompAsk {
            with_emblem: Some(true),
            ..CompAsk::default()
        };
        assert_eq!(open(&b, &["carry", "tank"], only).games, 70);
    }

    #[test]
    fn a_picked_variant_is_listed_however_few_boards_have_it() {
        let mut b = Sample::default();
        add(&mut b, 300, &[4], &[("a", &[]), ("b", &[])]);
        add(&mut b, 24, &[4], &[("a", &[]), ("c", &[])]);
        let swaps = |ask| {
            let v = open(&b, &["a", "b"], ask);
            v.swaps.iter().map(|s| s.games).collect::<Vec<_>>()
        };
        assert!(swaps(CompAsk::default()).is_empty());
        let picked = CompAsk {
            swap: Some(Swap {
                out: "b".into(),
                into: "c".into(),
            }),
            ..CompAsk::default()
        };
        assert_eq!(swaps(picked), [24]);
    }

    #[test]
    fn who_joins_an_emblem_is_told_by_its_own_boards_once_there_are_enough() {
        let mut b = Sample::default();
        let with: Fielded = &[("a", &["jazz"]), ("b", &[])];
        add(&mut b, 199, &[4], with);
        add(&mut b, 100, &[4], &[("a", &[]), ("c", &[])]);
        let joins = |b: &Sample| {
            let ask = CompAsk {
                emblem: Some("jazz".into()),
                ..CompAsk::default()
            };
            let view = open(b, &["a"], ask);
            view.adds[0].units.iter().map(|u| u.games).sum::<u32>()
        };
        assert_eq!(joins(&b), 299);
        add(&mut b, 1, &[4], with);
        assert_eq!(joins(&b), 200);
    }

    #[test]
    fn a_seldom_held_emblem_takes_the_weakest_slot_of_the_usual_build() {
        let mut b = Sample::default();
        add(&mut b, 300, &[3, 4], &[("carry", FULL)]);
        add(
            &mut b,
            300,
            &[5, 6],
            &[("carry", &["blade", "edge", "whisper"])],
        );
        add(
            &mut b,
            300,
            &[4],
            &[("carry", &["edge", "slayer", "whisper"])],
        );
        // Too few to say what goes beside it.
        add(&mut b, 10, &[1], &[("carry", &["whisper", "edge", "jazz"])]);
        let ask = CompAsk {
            emblem: Some("jazz".into()),
            ..CompAsk::default()
        };
        // The usual build is blade, edge and slayer, and boards did better without blade.
        let v = open(&b, &["carry"], ask);
        assert_eq!(board(&v), "carry: slayer edge jazz");
    }

    #[test]
    fn swaps_compare_with_the_board_and_adds_with_each_other() {
        let mut b = Sample::default();
        add(&mut b, 300, &[4, 5], &[("a", &[]), ("b", &[])]);
        add(&mut b, 100, &[6], &[("a", &[]), ("c", &[])]);
        // Two away from the board: no swap.
        add(&mut b, 100, &[1], &[("d", &[]), ("c", &[])]);
        add(&mut b, 200, &[4], &[("a", &[]), ("b", &[]), ("c", &[])]);
        add(&mut b, 100, &[2], &[("a", &[]), ("b", &[]), ("e", &[])]);
        let four: Fielded = &[("a", &[]), ("b", &[]), ("e", &[]), ("c", &[])];
        add(&mut b, 100, &[1], four);
        let v = open(&b, &["a", "b"], CompAsk::default());
        let [swap] = &v.swaps[..] else {
            panic!("{v:?}")
        };
        assert_eq!((swap.out.as_str(), swap.into.as_str()), ("b", "c"));
        assert!(swap.delta.unwrap() > 1.0);
        let ids = |l: &AddList| {
            l.units
                .iter()
                .map(|u| u.unit_id.clone())
                .collect::<Vec<_>>()
        };
        assert_eq!(v.adds.len(), 1);
        assert_eq!((v.adds[0].size, ids(&v.adds[0])), (3, strings(&["e", "c"])));

        // One picked asks for the next; one already there is ignored.
        let ask = CompAsk {
            adds: strings(&["a", "e"]),
            ..CompAsk::default()
        };
        let v = open(&b, &["a", "b"], ask);
        assert_eq!(board(&v), "a: ; b: ; *e: ");
        assert_eq!((v.games, v.avg_place), (100, Some(2.0)));
        assert_eq!(v.adds[0].picked.as_deref(), Some("e"));
        assert_eq!((v.adds[1].size, ids(&v.adds[1])), (4, strings(&["c"])));

        let ask = CompAsk {
            swap: Some(Swap {
                out: "b".into(),
                into: "c".into(),
            }),
            ..CompAsk::default()
        };
        assert_eq!(board(&open(&b, &["a", "b"], ask)), "a: ; *c: ");
    }

    #[test]
    fn nobody_joins_a_full_team() {
        let ids = ["a", "b", "c", "d", "e", "f", "g", "h", "i", "j", "k"];
        let team = |n| {
            let units = ids.iter().take(n).map(|&id| (id, &[][..]));
            units.collect::<Vec<(&str, &[&str])>>()
        };
        let mut b = Sample::default();
        add(&mut b, 100, &[4], &team(10));
        add(&mut b, 100, &[4], &team(11));
        let ask = CompAsk {
            adds: strings(&["j", "k"]),
            ..CompAsk::default()
        };
        let v = open(&b, &ids[..9], ask);
        assert_eq!((v.board.len(), v.games), (10, 100));
        let sizes: Vec<_> = v.adds.iter().map(|a| a.size).collect();
        assert_eq!(sizes, [10]);
    }
}
