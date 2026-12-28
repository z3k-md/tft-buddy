//! One comp opened up in the Meta list, worked out from the ranked boards on this machine
//! ([`Boards`]): its board with the best items on each champion, and what changes it: an emblem and
//! who holds it, a champion swapped for another, and who joins at the next team sizes. The player's
//! picks among those come back as the board they make ([`Boards::open_comp`]).
//!
//! Every delta compares the comp's own boards, at the same final level and number of items
//! ([`cell`]), and is shrunk by its noise. An emblem is compared with boards without any, a swap
//! with the board it changes, and a champion who joins with the others who do.

use std::cmp::Reverse;
use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::Boards;
use super::explorer::{Recipe, SLOTS};
use super::lineup::MAX_FIELDED;
use super::tally::{Tally, cell};
use crate::stats::StatsLineup;

/// How far a build, or an emblem or a champion, usually moves a comp's placement (a standard
/// deviation), which its delta is shrunk against.
const BUILD_SPREAD: f64 = 0.2;
const VARIANT_SPREAD: f64 = 0.4;
/// Fewest boards for a build or a variant to be listed.
const MIN_BOARDS: u32 = 25;
/// The share of a comp's boards an emblem needs, of a team size's boards a champion who joins
/// needs, and of the board's own size a swap needs.
const MIN_EMBLEM: f64 = 0.01;
const MIN_ADD: f64 = 0.015;
const MIN_SWAP: f64 = 0.01;
/// The most of each listed: the most played, then best first.
const EMBLEMS: usize = 8;
const ADDS: usize = 5;
const SWAPS: usize = 4;
/// Fewest boards that played a lineup with an emblem for the emblem to change the board to it.
const MIN_REARRANGED: u32 = 10;
/// Fewest boards with the picked emblem for who joins to be worked out from those alone.
const MIN_EMBLEM_BOARDS: usize = 200;
/// The best build is one of this many most played: among hundreds, the best by its numbers is a
/// lucky one.
const BUILDS: usize = 10;
/// Items a champion holds on average for the board to show a build on it.
const MIN_HELD: f64 = 1.0;
/// The largest team a champion joins.
const LARGEST_TEAM: usize = 10;
/// A component is listed when a board uses this many.
const MIN_COMPONENTS: f64 = 0.5;
/// It fills its holder's other slots with items nobody built.
const THIEFS_GLOVES: &str = "DA_ThiefsGloves";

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

/// A comp's numbers over its boards with an emblem and over those without.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct EmblemSplit {
    pub key: String,
    pub with: Option<CompSlice>,
    pub without: Option<CompSlice>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CompSlice {
    pub count: u32,
    pub avg_place: f64,
    pub top4_rate: f64,
    pub win_rate: f64,
    pub lineup: Option<StatsLineup>,
}

/// A set of champions.
#[derive(Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
struct Units([u64; 4]);

impl Units {
    fn of(units: &[u8]) -> Self {
        let mut set = Self::default();
        for &u in units {
            set.0[usize::from(u >> 6)] |= 1 << (u & 63);
        }
        set
    }

    fn without(self, other: Self) -> Self {
        Self(std::array::from_fn(|i| self.0[i] & !other.0[i]))
    }

    fn holds(self, all: Self) -> bool {
        all.without(self) == Self::default()
    }

    /// The only one in it.
    fn single(self) -> Option<u8> {
        let mut units = self.iter();
        units.next().filter(|_| units.next().is_none())
    }

    fn iter(self) -> impl Iterator<Item = u8> {
        (0..=u8::MAX).filter(move |u| self.0[usize::from(u >> 6)] >> (u & 63) & 1 == 1)
    }
}

/// One of the comp's boards.
struct Game {
    board: usize,
    cell: u8,
    place: u8,
    /// Champions on it, copies too.
    size: usize,
    units: Units,
    /// No champion twice.
    distinct: bool,
    emblem: bool,
}

fn tally<'a>(games: impl IntoIterator<Item = &'a Game>) -> Tally {
    let mut all = Tally::default();
    for g in games {
        all.add(g.cell, g.place);
    }
    all
}

/// `with` against `rest`, which holds none of its boards.
fn against(with: &Tally, rest: &Tally) -> Option<f64> {
    with.against_rest(&with.plus(rest))
        .map(|d| d.shrunk(VARIANT_SPREAD))
}

/// Best first, what can't be compared last.
fn best_first<T>(rows: &mut [T], delta: impl Fn(&T) -> Option<f64>) {
    rows.sort_by(|a, b| {
        delta(a)
            .unwrap_or(f64::INFINITY)
            .total_cmp(&delta(b).unwrap_or(f64::INFINITY))
    });
}

/// The `most` played with enough boards, and the picked one however few it has.
fn listed<K: Copy + PartialEq + Ord>(
    found: BTreeMap<K, Tally>,
    fewest: f64,
    most: usize,
    picked: Option<K>,
) -> Vec<(K, Tally)> {
    let mut rows: Vec<_> = found
        .into_iter()
        .filter(|(k, t)| {
            Some(*k) == picked || (t.boards() >= MIN_BOARDS && f64::from(t.boards()) >= fewest)
        })
        .collect();
    rows.sort_by_key(|(k, t)| (Some(*k) != picked, Reverse(t.boards())));
    rows.truncate(most);
    rows
}

/// Builds by their items, sorted, and all of them added up.
#[derive(Default)]
struct Builds {
    all: Tally,
    each: BTreeMap<Vec<u8>, Tally>,
}

impl Builds {
    fn add(&mut self, items: Vec<u8>, cell: u8, place: u8) {
        self.all.add(cell, place);
        self.each.entry(items).or_default().add(cell, place);
    }

    fn best(&self) -> Option<Vec<u8>> {
        let mut played: Vec<_> = self
            .each
            .iter()
            .filter(|(_, t)| t.boards() >= MIN_BOARDS)
            .collect();
        played.sort_by_key(|(_, t)| Reverse(t.boards()));
        played
            .into_iter()
            .take(BUILDS)
            .filter_map(|(items, t)| Some((items, t.against_rest(&self.all)?.shrunk(BUILD_SPREAD))))
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(items, _)| items.clone())
    }

    /// How the builds with an item did against those without it.
    fn worth(&self, item: u8) -> f64 {
        let with = self.each.iter().filter(|(items, _)| items.contains(&item));
        with.fold(Tally::default(), |sum, (_, t)| sum.plus(t))
            .against_rest(&self.all)
            .map_or(0.0, |d| d.shrunk(BUILD_SPREAD))
    }
}

/// What a champion's finished builds in the comp say.
#[derive(Default)]
struct Held {
    copies: u32,
    items: u32,
    /// Thief's Gloves alone is a build.
    whole: Builds,
    /// The other two items beside the picked emblem.
    beside: Builds,
}

impl Held {
    fn build(&self) -> Vec<u8> {
        if f64::from(self.items) < MIN_HELD * f64::from(self.copies) {
            return Vec::new();
        }
        let most = || {
            let most = self.whole.each.iter().max_by_key(|(_, t)| t.boards());
            most.map(|(items, _)| items.clone())
        };
        self.whole.best().or_else(most).unwrap_or_default()
    }

    /// The build with the picked emblem in one slot: the best two beside it, else the best two of
    /// the build without it.
    fn build_beside(&self) -> Vec<u8> {
        self.beside.best().unwrap_or_else(|| {
            let mut items = self.build();
            // Thief's Gloves leaves no slot.
            if items.len() < SLOTS {
                return Vec::new();
            }
            items.sort_by(|&a, &b| self.whole.worth(a).total_cmp(&self.whole.worth(b)));
            items.truncate(SLOTS - 1);
            items
        })
    }
}

impl Boards {
    /// The comp's numbers with an emblem on the board and without, for every comp.
    pub fn emblem_split(&self, emblems: &[String]) -> Vec<EmblemSplit> {
        let emblem = self.among(emblems);
        let mut sides = vec![[Vec::new(), Vec::new()]; self.comps().len()];
        for b in 0..self.len() {
            if let Some(comp) = self.comp(b) {
                sides[usize::from(comp)][usize::from(self.holds_any(b, &emblem))].push(b);
            }
        }
        let slice = |boards: &[usize]| {
            let count = boards.len() as u32;
            let share = |most: u8| {
                let placed = boards.iter().filter(|&&b| self.place(b) <= most).count();
                placed as f64 / f64::from(count)
            };
            let places: u32 = boards.iter().map(|&b| u32::from(self.place(b))).sum();
            (count >= MIN_BOARDS).then(|| CompSlice {
                count,
                avg_place: f64::from(places) / f64::from(count),
                top4_rate: share(4),
                win_rate: share(1),
                lineup: self.top_lineup(boards),
            })
        };
        self.comps()
            .iter()
            .zip(&sides)
            .map(|(comp, [without, with])| EmblemSplit {
                key: comp.key.clone(),
                with: slice(with),
                without: slice(without),
            })
            .collect()
    }

    /// The comp with the player's picks. `None` when these boards don't know the comp, or the board
    /// it starts from. A pick they don't know changes nothing.
    pub fn open_comp(
        &self,
        ask: &CompAsk,
        recipes: &[Recipe],
        emblems: &[String],
    ) -> Option<CompView> {
        let comp = self.comps().iter().position(|c| c.key == ask.key)? as u8;
        let unit = |id: &String| self.unit_at(id);
        let base: Vec<u8> = ask.lineup.iter().map(unit).collect::<Option<_>>()?;
        if base.is_empty() || base.len() > MAX_FIELDED {
            return None;
        }
        let is_emblem = self.among(emblems);
        let games: Vec<Game> = (0..self.len())
            .filter(|&b| self.comp(b) == Some(comp))
            .map(|b| self.game(b, &is_emblem))
            .collect();
        let pool: Vec<&Game> = games
            .iter()
            .filter(|g| ask.with_emblem.is_none_or(|with| g.emblem == with))
            .collect();
        let emblem = ask
            .emblem
            .as_ref()
            .and_then(|id| self.item_at(id))
            .filter(|&i| is_emblem[usize::from(i)]);
        let swap = ask
            .swap
            .as_ref()
            .and_then(|s| Some((unit(&s.out)?, unit(&s.into)?)))
            .filter(|(out, into)| base.contains(out) && !base.contains(into));

        let mut board = base.clone();
        if let Some((out, into)) = swap {
            board
                .iter_mut()
                .filter(|u| **u == out)
                .for_each(|u| *u = into);
        } else if let Some(e) = emblem {
            board = self.rearranged(&pool, e, &base);
        }
        let mut wanted: Vec<u8> = ask.adds.iter().filter_map(unit).collect();
        let mut seen = board.clone();
        wanted.retain(|u| {
            let new = !seen.contains(u);
            seen.push(*u);
            new
        });
        let adds = self.adds(&pool, &mut board, &wanted, emblem);

        let fielded = Units::of(&board);
        let exact = tally(pool.iter().copied().filter(|g| {
            g.size == board.len()
                && g.units == fielded
                && emblem.is_none_or(|e| self.holds_item(g.board, e))
        }));
        let (played, places) = exact.total();
        let holder = emblem.and_then(|e| self.holder(&games, e, &board));
        Some(CompView {
            board: self.items_on(&pool, &board, &base, emblem.zip(holder), recipes),
            games: played,
            avg_place: (played > 0).then(|| f64::from(places) / f64::from(played)),
            emblems: if ask.with_emblem == Some(false) {
                Vec::new()
            } else {
                self.emblem_picks(&games, &is_emblem, emblem)
            },
            swaps: self.swaps(&pool, &base, swap),
            adds,
            components: self.components(&pool, recipes),
        })
    }

    /// Which of the boards' items are among `ids`.
    fn among(&self, ids: &[String]) -> Vec<bool> {
        self.which_items(|item| ids.iter().any(|id| id == item))
    }

    fn holds_any(&self, b: usize, which: &[bool]) -> bool {
        self.items_of(b).iter().any(|&i| which[usize::from(i)])
    }

    fn holds_item(&self, b: usize, item: u8) -> bool {
        self.items_of(b).contains(&item)
    }

    fn game(&self, b: usize, is_emblem: &[bool]) -> Game {
        let on = self.units_of(b);
        let units = Units::of(on);
        Game {
            board: b,
            cell: cell(self.level(b), self.items_of(b).len()),
            place: self.place(b),
            size: on.len(),
            units,
            distinct: units.iter().count() == on.len(),
            emblem: self.holds_any(b, is_emblem),
        }
    }

    /// The board of `base`'s size played most with an emblem: `base` itself unless enough boards
    /// moved to another.
    fn rearranged(&self, pool: &[&Game], emblem: u8, base: &[u8]) -> Vec<u8> {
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

    /// Who joins `board` at each team size, `wanted` joining it in turn.
    fn adds(
        &self,
        pool: &[&Game],
        board: &mut Vec<u8>,
        wanted: &[u8],
        emblem: Option<u8>,
    ) -> Vec<AddList> {
        let mut lists = Vec::new();
        for at in 0..=wanted.len() {
            let picked = wanted.get(at).copied();
            let size = board.len() + 1;
            if size > LARGEST_TEAM {
                break;
            }
            let fielded = Units::of(board);
            let mut on: Vec<&Game> = pool
                .iter()
                .copied()
                .filter(|g| g.distinct && g.size == size && g.units.holds(fielded))
                .collect();
            if let Some(e) = emblem {
                let own = on.iter().filter(|g| self.holds_item(g.board, e)).count();
                if own >= MIN_EMBLEM_BOARDS {
                    on.retain(|g| self.holds_item(g.board, e));
                }
            }
            let mut joined: BTreeMap<u8, Tally> = BTreeMap::new();
            for g in &on {
                if let Some(u) = g.units.without(fielded).single() {
                    joined.entry(u).or_default().add(g.cell, g.place);
                }
            }
            if let Some(u) = picked {
                joined.entry(u).or_default();
            }
            let whole = tally(on.iter().copied());
            let all = f64::from(whole.boards().max(1));
            let mut units: Vec<AddPick> = listed(joined, all * MIN_ADD, ADDS, picked)
                .into_iter()
                .map(|(u, t)| AddPick {
                    unit_id: self.unit_id(u).to_owned(),
                    games: t.boards(),
                    share: f64::from(t.boards()) / all,
                    delta: t.against_rest(&whole).map(|d| d.shrunk(VARIANT_SPREAD)),
                })
                .collect();
            best_first(&mut units, |u| u.delta);
            if units.is_empty() {
                break;
            }
            lists.push(AddList {
                size: size as u8,
                picked: picked.map(|u| self.unit_id(u).to_owned()),
                units,
            });
            board.extend(picked);
        }
        lists
    }

    fn swaps(&self, pool: &[&Game], base: &[u8], picked: Option<(u8, u8)>) -> Vec<SwapPick> {
        let own = Units::of(base);
        let mut kept = Tally::default();
        let mut swapped: BTreeMap<(u8, u8), Tally> = BTreeMap::new();
        let mut boards = 0u32;
        for g in pool.iter().filter(|g| g.distinct && g.size == base.len()) {
            boards += 1;
            if g.units == own {
                kept.add(g.cell, g.place);
            } else if let (Some(out), Some(into)) =
                (own.without(g.units).single(), g.units.without(own).single())
            {
                let t = swapped.entry((out, into)).or_default();
                t.add(g.cell, g.place);
            }
        }
        if let Some(pair) = picked {
            swapped.entry(pair).or_default();
        }
        let name = |u: u8| self.unit_id(u).to_owned();
        let mut rows: Vec<SwapPick> = listed(swapped, f64::from(boards) * MIN_SWAP, SWAPS, picked)
            .into_iter()
            .map(|((out, into), t)| SwapPick {
                out: name(out),
                into: name(into),
                games: t.boards(),
                delta: against(&t, &kept),
            })
            .collect();
        best_first(&mut rows, |s| s.delta);
        rows
    }

    fn emblem_picks(
        &self,
        games: &[Game],
        is_emblem: &[bool],
        picked: Option<u8>,
    ) -> Vec<EmblemPick> {
        let none = tally(games.iter().filter(|g| !g.emblem));
        let mut with: BTreeMap<u8, Tally> = BTreeMap::new();
        let mut on: BTreeMap<u8, BTreeMap<u8, u32>> = BTreeMap::new();
        for g in games.iter().filter(|g| g.emblem) {
            for (unit, items) in self.copies_of(g.board) {
                for &i in items.iter().filter(|&&i| is_emblem[usize::from(i)]) {
                    *on.entry(i).or_default().entry(unit).or_default() += 1;
                }
            }
            let mut held = self.items_of(g.board).to_vec();
            held.retain(|&i| is_emblem[usize::from(i)]);
            held.sort_unstable();
            held.dedup();
            for i in held {
                with.entry(i).or_default().add(g.cell, g.place);
            }
        }
        if let Some(e) = picked {
            with.entry(e).or_default();
        }
        let mut rows: Vec<EmblemPick> =
            listed(with, games.len() as f64 * MIN_EMBLEM, EMBLEMS, picked)
                .into_iter()
                .map(|(i, t)| {
                    let mut holders: Vec<(u8, u32)> =
                        on.remove(&i).unwrap_or_default().into_iter().collect();
                    let held: u32 = holders.iter().map(|(_, n)| n).sum();
                    holders.sort_by_key(|&(_, n)| Reverse(n));
                    holders.truncate(2);
                    EmblemPick {
                        item_id: self.item_id(i).to_owned(),
                        games: t.boards(),
                        delta: against(&t, &none),
                        holders: holders
                            .into_iter()
                            .map(|(u, n)| EmblemHolderShare {
                                unit_id: self.unit_id(u).to_owned(),
                                share: f64::from(n) / f64::from(held),
                            })
                            .collect(),
                    }
                })
                .collect();
        best_first(&mut rows, |e| e.delta);
        rows
    }

    /// Who on `board` holds an emblem most, by the boards that field all of it when there are
    /// enough, else by all of the comp's.
    fn holder(&self, games: &[Game], emblem: u8, board: &[u8]) -> Option<u8> {
        let fielded = Units::of(board);
        let count = |all_of_it: bool| {
            let mut on: BTreeMap<u8, u32> = BTreeMap::new();
            for g in games
                .iter()
                .filter(|g| !all_of_it || g.units.holds(fielded))
            {
                for (unit, items) in self.copies_of(g.board) {
                    if items.contains(&emblem) && board.contains(&unit) {
                        *on.entry(unit).or_default() += 1;
                    }
                }
            }
            on
        };
        let mut on = count(true);
        if on.values().sum::<u32>() < MIN_BOARDS {
            on = count(false);
        }
        on.into_iter()
            .max_by_key(|&(unit, n)| (n, Reverse(unit)))
            .map(|(unit, _)| unit)
    }

    /// The board with the best build in the comp on each champion, the emblem on its holder.
    fn items_on(
        &self,
        pool: &[&Game],
        board: &[u8],
        base: &[u8],
        emblem: Option<(u8, u8)>,
        recipes: &[Recipe],
    ) -> Vec<BoardUnit> {
        let completed = self.completed(recipes);
        let gloves = self.item_at(THIEFS_GLOVES);
        let mut held: BTreeMap<u8, Held> = board.iter().map(|&u| (u, Held::default())).collect();
        for g in pool {
            for (unit, items) in self.copies_of(g.board) {
                let Some(h) = held.get_mut(&unit) else {
                    continue;
                };
                h.copies += 1;
                h.items += items.len() as u32;
                let mut build = items.to_vec();
                build.sort_unstable();
                if gloves.is_some_and(|i| build.contains(&i)) {
                    build = gloves.into_iter().collect();
                } else if build.len() != SLOTS {
                    continue;
                }
                let mut builds = &mut h.whole;
                if let Some((e, holder)) = emblem
                    && holder == unit
                    && let Some(at) = build.iter().position(|&i| i == e)
                {
                    build.remove(at);
                    builds = &mut h.beside;
                }
                if build.iter().all(|&i| completed[usize::from(i)]) {
                    builds.add(build, g.cell, g.place);
                }
            }
        }
        board
            .iter()
            .map(|unit| {
                let mine = emblem.filter(|(_, holder)| holder == unit).map(|(e, _)| e);
                let items = match mine {
                    Some(_) => held[unit].build_beside(),
                    None => held[unit].build(),
                };
                BoardUnit {
                    unit_id: self.unit_id(*unit).to_owned(),
                    item_ids: items
                        .into_iter()
                        .chain(mine)
                        .map(|i| self.item_id(i).to_owned())
                        .collect(),
                    new: !base.contains(unit),
                }
            })
            .collect()
    }

    fn components(&self, pool: &[&Game], recipes: &[Recipe]) -> Vec<ComponentUse> {
        let gloves = self.item_at(THIEFS_GLOVES);
        let mut made = [0u32; 256];
        for g in pool {
            for (_, items) in self.copies_of(g.board) {
                match gloves.filter(|i| items.contains(i)) {
                    Some(i) => made[usize::from(i)] += 1,
                    None => items.iter().for_each(|&i| made[usize::from(i)] += 1),
                }
            }
        }
        let mut used: BTreeMap<&str, u32> = BTreeMap::new();
        for r in recipes {
            if let Some(at) = self.item_at(&r.item) {
                for part in &r.components {
                    *used.entry(part).or_default() += made[usize::from(at)];
                }
            }
        }
        let mut used: Vec<ComponentUse> = used
            .into_iter()
            .map(|(id, n)| ComponentUse {
                item_id: id.to_owned(),
                per_board: f64::from(n) / pool.len().max(1) as f64,
            })
            .filter(|c| c.per_board >= MIN_COMPONENTS)
            .collect();
        used.sort_by(|a, b| b.per_board.total_cmp(&a.per_board));
        used
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    type Fielded<'a> = &'a [(&'a str, &'a [&'a str])];

    /// `n` boards of the comp "c" placed `places` in turn, at the level of their team's size.
    fn add(boards: &mut Boards, n: usize, places: &[u8], units: Fielded) {
        boards.add(n, "c", units.len() as u8, places, units);
    }

    fn strings(ids: &[&str]) -> Vec<String> {
        ids.iter().map(|&id| id.to_owned()).collect()
    }

    fn open(boards: &Boards, lineup: &[&str], ask: CompAsk) -> CompView {
        let recipe = |item: &str, [a, b]: [&str; 2], completed| Recipe {
            item: item.into(),
            components: [a.into(), b.into()],
            completed,
        };
        let recipes = [
            recipe("blade", ["bow", "rod"], true),
            recipe("edge", ["glove", "sword"], true),
            recipe("slayer", ["bow", "sword"], true),
            recipe("whisper", ["bow", "glove"], true),
            recipe(THIEFS_GLOVES, ["glove", "glove"], true),
            recipe("jazz", ["spatula", "sword"], false),
        ];
        let ask = CompAsk {
            key: "c".into(),
            lineup: strings(lineup),
            ..ask
        };
        boards
            .open_comp(&ask, &recipes, &strings(&["jazz", "rock"]))
            .unwrap()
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
        let mut b = Boards::default();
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
        let unknown = CompAsk {
            key: "gone".into(),
            ..CompAsk::default()
        };
        assert_eq!(b.open_comp(&unknown, &[], &[]), None);
    }

    #[test]
    fn components_count_what_was_built_not_what_thiefs_gloves_made_up() {
        let mut b = Boards::default();
        add(&mut b, 50, &[4], &[("carry", FULL)]);
        let gloves = &[THIEFS_GLOVES, "blade", "slayer"];
        add(&mut b, 50, &[4], &[("carry", gloves)]);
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
        let alone = CompAsk {
            lineup: vec![],
            key: "c".into(),
            ..CompAsk::default()
        };
        assert_eq!(b.open_comp(&alone, &[], &[]), None);
    }

    #[test]
    fn an_emblem_goes_on_its_usual_holder_and_moves_the_board_when_players_did() {
        let mut b = Boards::default();
        let pair = |b: &mut Boards, n, places: &[u8], on: &[&str], tank: &[&str]| {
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
    }

    #[test]
    fn a_seldom_held_emblem_takes_the_weakest_slot_of_the_usual_build() {
        let mut b = Boards::default();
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
        let mut b = Boards::default();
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
        let mut b = Boards::default();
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

    #[test]
    fn a_comps_numbers_split_by_whether_an_emblem_was_held() {
        let mut b = Boards::default();
        add(&mut b, 60, &[1, 4], &[("a", &["jazz"])]);
        add(&mut b, 24, &[8], &[("a", &["blade"])]);
        let [split] = &b.emblem_split(&strings(&["jazz"]))[..] else {
            panic!()
        };
        let with = split.with.as_ref().unwrap();
        assert_eq!((with.count, with.avg_place), (60, 2.5));
        assert_eq!((with.top4_rate, with.win_rate), (1.0, 0.5));
        // Too few to say.
        assert_eq!(split.without, None);
    }
}
