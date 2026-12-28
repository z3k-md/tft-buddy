//! Explorer: the strongest comps to play from the items and components a player has, and what each
//! comp's carry builds next, worked out from the ranked boards on this machine ([`Boards`]).
//!
//! Loose components are paired every way they can be, and each comp takes the pairing that does best
//! in it. A comp's boards holding everything are compared with its other boards, and only comps
//! that commonly hold it are listed ([`fits`]): a handful of lucky boards say little.
//!
//! Final level and the number of items drive placement more than which items they are, so every
//! comparison is between boards alike in both ([`cell`]).

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::ops::Range;
use std::sync::atomic::{AtomicUsize, Ordering};

use serde::{Deserialize, Serialize};

use crate::boards::Boards;
use crate::client::LinkError;

/// The most one selection may hold, and the most of it that may be components: eight pair up in
/// 105 ways.
pub(crate) const MAX_HELD: usize = 12;
pub(crate) const MAX_COMPONENTS: usize = 8;
/// Fewest boards without it in a cell for the cell to be compared.
const MIN_CONTROL: u32 = 10;
/// The variance of placements in a lobby (1 to 8, one each).
const PLACEMENT_VARIANCE: f64 = 5.25;
/// How far a whole selection, or one more item, usually moves a comp's placement (a standard
/// deviation). A difference is shrunk towards none by its noise against this.
const HELD_SPREAD: f64 = 0.25;
const ITEM_SPREAD: f64 = 0.2;
/// How far an item's worth to a champion usually differs from one comp to another.
const COMP_SPREAD: f64 = 0.1;
/// Fewest boards of a comp holding everything for it to be listed.
const MIN_BOARDS: u32 = 100;
/// The share of a comp's boards holding everything for it to be listed. What few boards hold at
/// all (an artifact, an emblem, four finished items) is asked of a comp only this fraction as
/// often as of the comp that holds it most.
const MIN_FIT: f64 = 0.1;
const MIN_FIT_OF_BEST: f64 = 1.0 / 3.0;
/// Fewest finished builds of a champion in a comp for the comp's own numbers to stand for it.
const MIN_BUILDS: u32 = 300;
/// The share of builds a next item needs, and the fewest of them.
const MIN_USE: f64 = 0.04;
const MIN_USES: u32 = 25;
/// Fewest boards that played a lineup for it to be shown, and the levels one is shown for.
const MIN_LINEUP: u32 = 3;
const LINEUP_LEVELS: Range<u8> = 8..11;
/// The most champions a lineup can have.
pub(crate) const MAX_FIELDED: usize = 16;
/// The threads one answer may use: the game is running beside it.
const THREADS: usize = 4;
/// A finished build.
pub(crate) const SLOTS: usize = 3;

/// What the player has. Ids may repeat.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
pub struct Holding {
    /// Finished items and emblems.
    pub items: Vec<String>,
    /// Loose components.
    pub components: Vec<String>,
    /// Champions the comp must field.
    pub units: Vec<String>,
}

/// A craftable item and the two components it is made from.
#[derive(Debug, Clone, PartialEq)]
pub struct Recipe {
    pub item: String,
    pub components: [String; 2],
    /// A completed item, not an emblem or the like: what a carry's build is finished with.
    pub completed: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Exploration {
    /// The ranked boards holding everything, with the components paired in any way.
    pub boards: u32,
    /// Best first.
    pub comps: Vec<CompFit>,
    /// Only when no comp is listed: what to let go of, the most comps then boards without it first.
    pub drops: Vec<Drop>,
}

/// A comp, and how it does with what the player has.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CompFit {
    pub key: String,
    pub name: String,
    /// Its average placement, moved by what the player's items add to it.
    pub expected: f64,
    /// Its boards holding everything, and the share of its boards they are.
    pub games: u32,
    pub fit: f64,
    /// What to make of the components, and the ones left over.
    pub crafted: Vec<String>,
    pub left: Vec<String>,
    /// The board most played with the items on their usual carries; `None` when none repeats.
    pub lineup: Option<FitLineup>,
    /// The champions usually holding the items, the one with the most first. With no items, the
    /// comp's main carry.
    pub carries: Vec<Carry>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FitLineup {
    pub level: u8,
    /// Sorted.
    pub unit_ids: Vec<String>,
    pub count: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Carry {
    pub unit_id: String,
    pub item_ids: Vec<String>,
    /// What finishes its build, best first; none once it holds three.
    pub next: Vec<NextItem>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct NextItem {
    pub item_id: String,
    /// Finished builds with it against those with something else.
    pub delta: f64,
    /// The share of finished builds with it.
    pub used: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Drop {
    pub id: String,
    /// The boards holding everything else.
    pub boards: u32,
}

/// Boards alike enough to compare: their final level, and their items two by two.
const CELLS: usize = 13 * 7;
pub(crate) fn cell(level: u8, items: usize) -> u8 {
    level.min(12) * 7 + items.min(12) as u8 / 2
}

/// Boards and their placements added up, by [`cell`].
#[derive(Clone)]
pub(crate) struct Tally([(u32, u32); CELLS]);

impl Default for Tally {
    fn default() -> Self {
        Self([(0, 0); CELLS])
    }
}

/// A difference in average placement and its standard error.
#[derive(Clone, Copy)]
pub(crate) struct Delta {
    mean: f64,
    noise: f64,
}

impl Delta {
    /// Moved towards none, the more so the noisier it is.
    pub(crate) fn shrunk(self, spread: f64) -> f64 {
        let spread = spread * spread;
        self.mean * spread / (spread + self.noise * self.noise)
    }
}

impl Tally {
    pub(crate) fn add(&mut self, cell: u8, place: u8) {
        let (n, sum) = &mut self.0[usize::from(cell)];
        *n += 1;
        *sum += u32::from(place);
    }

    /// (boards, placements added up) over every cell.
    pub(crate) fn total(&self) -> (u32, u32) {
        self.0
            .iter()
            .fold((0, 0), |(n, sum), l| (n + l.0, sum + l.1))
    }

    pub(crate) fn boards(&self) -> u32 {
        self.total().0
    }

    /// These boards and those of `other`.
    pub(crate) fn plus(&self, other: &Self) -> Self {
        let mut both = self.clone();
        for (a, b) in both.0.iter_mut().zip(&other.0) {
            *a = (a.0 + b.0, a.1 + b.1);
        }
        both
    }

    /// These boards against the rest of `whole`, which contains them, each cell weighted by its
    /// share of these. Cells with too few other boards are skipped; `None` when none compares.
    pub(crate) fn against_rest(&self, whole: &Self) -> Option<Delta> {
        let (mut boards, mut sum, mut variance) = (0.0, 0.0, 0.0);
        for (&(n, places), &(all, all_places)) in self.0.iter().zip(&whole.0) {
            let others = all - n;
            if n == 0 || others < MIN_CONTROL {
                continue;
            }
            let (n, others) = (f64::from(n), f64::from(others));
            boards += n;
            sum += f64::from(places) - n * f64::from(all_places - places) / others;
            variance += n * n * (1.0 / n + 1.0 / others);
        }
        (boards > 0.0).then(|| Delta {
            mean: sum / boards,
            noise: (PLACEMENT_VARIANCE * variance).sqrt() / boards,
        })
    }
}

/// One way to use the components: what they make, and which are left.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
struct Craft {
    items: Vec<String>,
    left: Vec<String>,
}

/// Every way to make the most items of the components, each once.
fn crafts(components: &[String], recipes: &[Recipe]) -> Vec<Craft> {
    let made: HashMap<[&str; 2], &str> = recipes
        .iter()
        .map(|r| (pair(&r.components[0], &r.components[1]), r.item.as_str()))
        .collect();
    fn go(rest: &[&str], made: &HashMap<[&str; 2], &str>, so_far: &Craft, all: &mut Vec<Craft>) {
        let Some((&first, rest)) = rest.split_first() else {
            let mut craft = so_far.clone();
            craft.items.sort_unstable();
            craft.left.sort_unstable();
            all.push(craft);
            return;
        };
        for at in 0..rest.len() {
            if let Some(&item) = made.get(&pair(first, rest[at])) {
                let mut rest = rest.to_vec();
                rest.remove(at);
                let mut next = so_far.clone();
                next.items.push(item.to_owned());
                go(&rest, made, &next, all);
            }
        }
        let mut next = so_far.clone();
        next.left.push(first.to_owned());
        go(rest, made, &next, all);
    }
    let mut all = Vec::new();
    let components: Vec<&str> = components.iter().map(String::as_str).collect();
    go(&components, &made, &Craft::default(), &mut all);
    let most = all.iter().map(|c| c.items.len()).max().unwrap_or(0);
    all.retain(|c| c.items.len() == most);
    all.sort_unstable();
    all.dedup();
    all
}

fn pair<'a>(a: &'a str, b: &'a str) -> [&'a str; 2] {
    if a <= b { [a, b] } else { [b, a] }
}

/// Item copies some set asks for, one bit each: the first copy of an item, its second and so on.
/// A board holds a set when its mask has all the set's bits.
#[derive(Default)]
struct Bits(Vec<(u8, u32)>);

impl Bits {
    /// The bits of a set of items, new ones added as needed.
    fn of_set(&mut self, set: &[u8]) -> Result<u64, LinkError> {
        let mut mask = 0;
        for (at, &item) in set.iter().enumerate() {
            let copy = set[..at].iter().filter(|&&i| i == item).count() as u32;
            let bit = match self.0.iter().position(|&b| b == (item, copy)) {
                Some(bit) => bit,
                None => {
                    self.0.push((item, copy));
                    self.0.len() - 1
                }
            };
            if bit >= 64 {
                return Err(LinkError::InvalidSelection);
            }
            mask |= 1 << bit;
        }
        Ok(mask)
    }

    /// For each item, the bits of its copies in order.
    fn by_item(&self) -> Vec<Vec<u64>> {
        let mut by_item = vec![Vec::new(); 256];
        // An item's first copy is always added before its second.
        for (bit, &(item, _)) in self.0.iter().enumerate() {
            by_item[usize::from(item)].push(1 << bit);
        }
        by_item
    }
}

fn mask_of(by_item: &[Vec<u64>], items: &[u8]) -> u64 {
    let mut mask = 0;
    for &item in items {
        if let Some(bit) = by_item[usize::from(item)].iter().find(|b| mask & **b == 0) {
            mask |= bit;
        }
    }
    mask
}

/// Everything the player would hold with the components crafted one way.
struct Set {
    craft: Craft,
    /// Sorted; equal ones are copies.
    items: Vec<u8>,
    mask: u64,
}

/// A comp with the set that does best in it.
struct Pick {
    comp: u8,
    set: usize,
    games: u32,
    fit: f64,
    expected: f64,
}

/// Which boards hold which sets.
struct Matches {
    sets: Vec<Set>,
    /// Per board, its [`Bits`]; 0 when it lacks a champion asked for.
    masks: Vec<u64>,
    fielded: Vec<bool>,
    boards: u32,
    picks: Vec<Pick>,
}

impl Matches {
    fn holds(&self, board: usize, set: usize) -> bool {
        let need = self.sets[set].mask;
        self.fielded[board] && self.masks[board] & need == need
    }
}

/// The comps to list: enough boards, and holding the items often enough.
fn fits(picks: impl IntoIterator<Item = Pick>) -> Vec<Pick> {
    let mut picks: Vec<Pick> = picks
        .into_iter()
        .filter(|p| p.games >= MIN_BOARDS)
        .collect();
    let best = picks.iter().map(|p| p.fit).fold(0.0, f64::max);
    let least = MIN_FIT.min(best * MIN_FIT_OF_BEST);
    picks.retain(|p| p.fit >= least);
    // One row a comp, with the set that does best in it.
    picks.sort_by(|a, b| a.expected.total_cmp(&b.expected));
    let mut listed = BTreeSet::new();
    picks.retain(|p| listed.insert(p.comp));
    picks
}

/// Finished builds of a champion holding some items: all of them, and those with each other item.
#[derive(Default)]
struct Builds {
    all: Tally,
    with: BTreeMap<u8, Tally>,
}

impl Builds {
    fn add(&mut self, others: &[u8], cell: u8, place: u8) {
        self.all.add(cell, place);
        for (at, &item) in others.iter().enumerate() {
            if !others[..at].contains(&item) {
                self.with.entry(item).or_default().add(cell, place);
            }
        }
    }
}

/// A champion and the items on it whose next one is asked for.
struct Ask {
    unit: u8,
    items: Vec<u8>,
    /// In any comp, and in each comp that asks.
    anywhere: Builds,
    in_comp: BTreeMap<u8, Builds>,
}

impl Ask {
    /// What finishes the build in `comp`, best first. An item's worth in the comp is read with its
    /// worth to the champion anywhere, which counts for more the fewer builds the comp has.
    fn next(&self, comp: u8, boards: &Boards) -> Vec<NextItem> {
        let own = &self.in_comp[&comp];
        let own = (own.all.boards() >= MIN_BUILDS).then_some(own);
        let base = own.unwrap_or(&self.anywhere);
        let builds = f64::from(base.all.boards());
        let mut next: Vec<NextItem> = base
            .with
            .iter()
            .filter_map(|(item, with)| {
                let uses = with.boards();
                let used = f64::from(uses) / builds;
                if uses < MIN_USES || used < MIN_USE {
                    return None;
                }
                let anywhere = self.anywhere.with[item].against_rest(&self.anywhere.all);
                let prior = anywhere.map_or(0.0, |d| d.shrunk(ITEM_SPREAD));
                let here = own.and_then(|own| with.against_rest(&own.all));
                let delta = here.map_or(prior, |d| {
                    prior
                        + Delta {
                            mean: d.mean - prior,
                            ..d
                        }
                        .shrunk(COMP_SPREAD)
                });
                Some(NextItem {
                    item_id: boards.item_id(*item).to_owned(),
                    delta,
                    used,
                })
            })
            .collect();
        next.sort_by(|a, b| a.delta.total_cmp(&b.delta));
        next
    }
}

/// The champion holding each of some items, in the items' order, then nothing.
type Way = [u8; MAX_HELD];
const NO_WAY: Way = [u8::MAX; MAX_HELD];

/// A comp's carries with their items, and the lineup they play in.
#[derive(Default)]
struct Usual {
    carries: Vec<(u8, Vec<u8>)>,
    lineup: Option<FitLineup>,
}

/// Every way `copies` hold `items` (sorted), added to `found`: `way` has the holders of the first
/// `at`. One way can be found more than once.
fn holders(copies: &[(u8, &[u8])], items: &[u8], way: &mut Way, at: usize, found: &mut Vec<Way>) {
    let Some(&item) = items.get(at) else {
        found.push(*way);
        return;
    };
    let earlier = items[..at].iter().filter(|&&i| i == item).count();
    for &(unit, on) in copies {
        let taken = way[at - earlier..at].iter().filter(|&&u| u == unit).count();
        let has = on.iter().filter(|&&i| i == item).count();
        // An item's copies go to champions in order: which copy one has says nothing.
        if has > taken && (earlier == 0 || way[at - 1] <= unit) {
            way[at] = unit;
            holders(copies, items, way, at + 1, found);
        }
    }
    way[at] = u8::MAX;
}

/// `f` of each, worked out on a few threads.
fn each<T: Sync, R: Send>(of: &[T], f: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let next = AtomicUsize::new(0);
    let work = || {
        let mut done = Vec::new();
        while let Some((at, one)) = {
            let at = next.fetch_add(1, Ordering::Relaxed);
            of.get(at).map(|one| (at, one))
        } {
            done.push((at, f(one)));
        }
        done
    };
    let mut done = std::thread::scope(|scope| {
        let threads: Vec<_> = (1..THREADS.min(of.len()))
            .map(|_| scope.spawn(work))
            .collect();
        let mut done = work();
        for thread in threads {
            done.extend(thread.join().expect("an Explorer thread panicked"));
        }
        done
    });
    done.sort_unstable_by_key(|(at, _)| *at);
    done.into_iter().map(|(_, r)| r).collect()
}

/// `items` without the copies in `held`; `None` when one isn't there.
fn without(items: &[u8], held: &[u8]) -> Option<Vec<u8>> {
    let mut rest = items.to_vec();
    for item in held {
        rest.swap_remove(rest.iter().position(|i| i == item)?);
    }
    Some(rest)
}

impl Boards {
    /// The strongest comps for what the player has, and what their carries build next.
    pub fn explore(&self, held: &Holding, recipes: &[Recipe]) -> Result<Exploration, LinkError> {
        if held.items.len() + held.components.len() + held.units.len() > MAX_HELD
            || held.components.len() > MAX_COMPONENTS
        {
            return Err(LinkError::InvalidSelection);
        }
        let cells: Vec<u8> = (0..self.len())
            .map(|b| cell(self.level(b), self.items_of(b).len()))
            .collect();
        let mut whole = vec![Tally::default(); self.comps().len()];
        for (b, &cell) in cells.iter().enumerate() {
            if let Some(comp) = self.comp(b) {
                whole[usize::from(comp)].add(cell, self.place(b));
            }
        }
        let matches = self.matches(held, recipes, &cells, &whole)?;
        let drops = if matches.picks.is_empty() {
            self.drops(held, recipes, &cells, &whole)?
        } else {
            Vec::new()
        };
        Ok(Exploration {
            boards: matches.boards,
            comps: self.comp_fits(&matches, recipes, &cells),
            drops,
        })
    }

    /// Finds the boards holding each set, and the comps they make strong.
    fn matches(
        &self,
        held: &Holding,
        recipes: &[Recipe],
        cells: &[u8],
        whole: &[Tally],
    ) -> Result<Matches, LinkError> {
        let mut bits = Bits::default();
        let mut sets = Vec::new();
        for craft in crafts(&held.components, recipes) {
            // An id on none of these boards: nothing can match.
            let items: Option<Vec<u8>> = held
                .items
                .iter()
                .chain(&craft.items)
                .map(|id| self.item_at(id))
                .collect();
            if let Some(mut items) = items {
                items.sort_unstable();
                let mask = bits.of_set(&items)?;
                sets.push(Set { craft, items, mask });
            }
        }
        let units: Option<Vec<u8>> = held.units.iter().map(|id| self.unit_at(id)).collect();
        let by_item = bits.by_item();
        let fielded: Vec<bool> = (0..self.len())
            .map(|b| {
                units.as_ref().is_some_and(|units| {
                    let on = self.units_of(b);
                    units.iter().all(|u| on.contains(u))
                })
            })
            .collect();
        let masks: Vec<u64> = (0..self.len())
            .map(|b| mask_of(&by_item, self.items_of(b)))
            .collect();

        let comps = self.comps().len();
        let mut with = vec![Tally::default(); sets.len() * comps];
        let mut boards = 0;
        for (b, &mask) in masks.iter().enumerate() {
            if !fielded[b] {
                continue;
            }
            let mut any = false;
            for (s, set) in sets.iter().enumerate() {
                if mask & set.mask == set.mask {
                    any = true;
                    if let Some(comp) = self.comp(b) {
                        with[s * comps + usize::from(comp)].add(cells[b], self.place(b));
                    }
                }
            }
            boards += u32::from(any);
        }
        let picks = with.iter().enumerate().map(|(at, with)| {
            let (set, comp) = (at / comps, at % comps);
            let (all, places) = whole[comp].total();
            let games = with.boards();
            let fit = f64::from(games) / f64::from(all.max(1));
            // The comp's average already holds the items' effect for the share of its boards that
            // had them.
            let moved = with
                .against_rest(&whole[comp])
                .map_or(0.0, |d| d.shrunk(HELD_SPREAD) * (1.0 - fit));
            Pick {
                comp: comp as u8,
                set,
                games,
                fit,
                expected: f64::from(places) / f64::from(all.max(1)) + moved,
            }
        });
        let picks = fits(picks);
        Ok(Matches {
            sets,
            masks,
            fielded,
            boards,
            picks,
        })
    }

    /// The comps listed without each thing held.
    fn drops(
        &self,
        held: &Holding,
        recipes: &[Recipe],
        cells: &[u8],
        whole: &[Tally],
    ) -> Result<Vec<Drop>, LinkError> {
        let mut drops: Vec<(usize, Drop)> = Vec::new();
        type Part = fn(&mut Holding) -> &mut Vec<String>;
        let parts: [Part; 3] = [|h| &mut h.items, |h| &mut h.components, |h| &mut h.units];
        for part in parts {
            for at in 0..part(&mut held.clone()).len() {
                let mut fewer = held.clone();
                let id = part(&mut fewer).remove(at);
                if drops.iter().any(|(_, d)| d.id == id) {
                    continue;
                }
                let without = self.matches(&fewer, recipes, cells, whole)?;
                if without.boards > 0 {
                    let boards = without.boards;
                    drops.push((without.picks.len(), Drop { id, boards }));
                }
            }
        }
        drops.sort_by_key(|(comps, d)| std::cmp::Reverse((*comps, d.boards)));
        Ok(drops.into_iter().map(|(_, d)| d).collect())
    }

    fn comp_fits(&self, matches: &Matches, recipes: &[Recipe], cells: &[u8]) -> Vec<CompFit> {
        let mut set_of = vec![None; self.comps().len()];
        for pick in &matches.picks {
            set_of[usize::from(pick.comp)] = Some(pick.set);
        }
        let mut hits = vec![Vec::new(); self.comps().len()];
        for b in 0..self.len() {
            if let Some(comp) = self.comp(b).map(usize::from)
                && set_of[comp].is_some_and(|set| matches.holds(b, set))
            {
                hits[comp].push(b);
            }
        }
        let usual = each(&matches.picks, |pick| {
            self.usual(&hits[usize::from(pick.comp)], &matches.sets[pick.set].items)
        });

        let mut asks: Vec<Ask> = Vec::new();
        for (pick, usual) in matches.picks.iter().zip(&usual) {
            for (unit, items) in usual
                .carries
                .iter()
                .filter(|(_, items)| items.len() < SLOTS)
            {
                let at = asks
                    .iter()
                    .position(|a| a.unit == *unit && a.items == *items)
                    .unwrap_or_else(|| {
                        asks.push(Ask {
                            unit: *unit,
                            items: items.clone(),
                            anywhere: Builds::default(),
                            in_comp: BTreeMap::new(),
                        });
                        asks.len() - 1
                    });
                asks[at].in_comp.insert(pick.comp, Builds::default());
            }
        }
        self.fill(&mut asks, recipes, cells);

        let ids = |items: &[u8]| items.iter().map(|&i| self.item_id(i).to_owned()).collect();
        let mut fits = Vec::new();
        for (pick, usual) in matches.picks.iter().zip(usual) {
            let comp = &self.comps()[usize::from(pick.comp)];
            let craft = &matches.sets[pick.set].craft;
            let mut carries: Vec<_> = usual
                .carries
                .into_iter()
                .map(|(unit, items)| {
                    let ask = asks.iter().find(|a| a.unit == unit && a.items == items);
                    let builds = ask.map_or(0, |a| a.in_comp[&pick.comp].all.boards());
                    let carry = Carry {
                        unit_id: self.unit_id(unit).to_owned(),
                        next: ask.map(|a| a.next(pick.comp, self)).unwrap_or_default(),
                        item_ids: ids(&items),
                    };
                    (builds, carry)
                })
                .collect();
            // Then the one the comp most often gives a finished build.
            carries.sort_by_key(|(builds, c)| std::cmp::Reverse((c.item_ids.len(), *builds)));
            fits.push(CompFit {
                key: comp.key.clone(),
                name: comp.name.clone(),
                expected: pick.expected,
                games: pick.games,
                fit: pick.fit,
                crafted: craft.items.clone(),
                left: craft.left.clone(),
                lineup: usual.lineup,
                carries: carries.into_iter().map(|(_, c)| c).collect(),
            });
        }
        fits
    }

    /// Who holds what on the most of `boards`, and the lineup played most when they do. With no
    /// items, the champion most often holding three.
    fn usual(&self, boards: &[usize], items: &[u8]) -> Usual {
        let mut ways: HashMap<Way, Vec<usize>> = HashMap::new();
        let mut found = Vec::new();
        for &b in boards {
            found.clear();
            if items.is_empty() {
                let mut way = NO_WAY;
                for (unit, _) in self.copies_of(b).filter(|(_, on)| on.len() == SLOTS) {
                    way[0] = unit;
                    found.push(way);
                }
            } else {
                let copies: Vec<(u8, &[u8])> = self
                    .copies_of(b)
                    .filter(|(_, on)| on.iter().any(|i| items.contains(i)))
                    .collect();
                let mut way = NO_WAY;
                holders(&copies, items, &mut way, 0, &mut found);
            }
            found.sort_unstable();
            found.dedup();
            for &way in &found {
                ways.entry(way).or_default().push(b);
            }
        }
        // The first of equals, so the answer doesn't move.
        let Some((way, on)) = ways
            .into_iter()
            .max_by_key(|(way, on)| (on.len(), std::cmp::Reverse(*way)))
        else {
            return Usual::default();
        };
        let mut carries: Vec<(u8, Vec<u8>)> = Vec::new();
        for (at, &unit) in way[..items.len().max(1)].iter().enumerate() {
            let item = items.get(at).copied();
            match carries.iter_mut().find(|(u, _)| *u == unit) {
                Some((_, held)) => held.extend(item),
                None => carries.push((unit, item.into_iter().collect())),
            }
        }
        Usual {
            carries,
            lineup: self.top_lineup(&on),
        }
    }

    /// Adds up the finished builds each ask is about, in one pass.
    fn fill(&self, asks: &mut [Ask], recipes: &[Recipe], cells: &[u8]) {
        let completed = self.completed(recipes);
        let mut of_unit = vec![Vec::new(); 256];
        for (at, ask) in asks.iter().enumerate() {
            of_unit[usize::from(ask.unit)].push(at);
        }
        for (b, &cell) in cells.iter().enumerate() {
            for (unit, on) in self.copies_of(b) {
                if on.len() != SLOTS {
                    continue;
                }
                for &at in &of_unit[usize::from(unit)] {
                    let ask = &mut asks[at];
                    let Some(others) = without(on, &ask.items) else {
                        continue;
                    };
                    if !others.iter().all(|&i| completed[usize::from(i)]) {
                        continue;
                    }
                    ask.anywhere.add(&others, cell, self.place(b));
                    if let Some(own) = self.comp(b).and_then(|c| ask.in_comp.get_mut(&c)) {
                        own.add(&others, cell, self.place(b));
                    }
                }
            }
        }
    }

    /// The whole board played most among `boards`, the higher level on a tie. Boards with two of a
    /// unit are left out: the planner can't field them.
    pub(crate) fn top_lineup(&self, boards: &[usize]) -> Option<FitLineup> {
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
        Some(FitLineup {
            level,
            unit_ids,
            count,
        })
    }

    /// By item number, whether it finishes a carry's build ([`Recipe::completed`]).
    pub(crate) fn completed(&self, recipes: &[Recipe]) -> Vec<bool> {
        self.which_items(|id| recipes.iter().any(|r| r.completed && r.item == id))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const COMPLETED: [(&str, [&str; 2]); 6] = [
        ("blade", ["bow", "rod"]),
        ("edge", ["glove", "sword"]),
        ("slayer", ["bow", "sword"]),
        ("gauntlet", ["glove", "rod"]),
        ("gunblade", ["rod", "sword"]),
        ("whisper", ["bow", "glove"]),
    ];

    fn recipes() -> Vec<Recipe> {
        let recipe = |item: &str, [a, b]: [&str; 2], completed| Recipe {
            item: item.into(),
            components: [a.into(), b.into()],
            completed,
        };
        COMPLETED
            .iter()
            .map(|&(item, of)| recipe(item, of, true))
            .chain([recipe("emblem", ["spatula", "sword"], false)])
            .collect()
    }

    fn strings(ids: &[&str]) -> Vec<String> {
        ids.iter().map(|&id| id.to_owned()).collect()
    }

    fn holding(items: &[&str], components: &[&str]) -> Holding {
        Holding {
            items: strings(items),
            components: strings(components),
            units: Vec::new(),
        }
    }

    /// `n` boards of a comp at level 8, placed `places` in turn, fielding units with their items.
    fn add(boards: &mut Boards, n: usize, comp: &str, places: &[u8], units: &[(&str, &[&str])]) {
        boards.add(n, comp, 8, places, units);
    }

    fn keys(e: &Exploration) -> Vec<&str> {
        e.comps.iter().map(|c| c.key.as_str()).collect()
    }

    /// `n` boards at a level with six items, all placed the same.
    fn placed(n: usize, level: u8, place: u8) -> Tally {
        let mut tally = Tally::default();
        for _ in 0..n {
            tally.add(cell(level, 6), place);
        }
        tally
    }

    /// The difference before it's shrunk.
    fn mean(some: &Tally, others: &Tally) -> Option<f64> {
        some.against_rest(&some.plus(others)).map(|d| d.mean)
    }

    #[test]
    fn boards_compare_only_with_others_at_their_level_and_number_of_items() {
        // Better boards, but only for being a level higher more often.
        let some = placed(300, 9, 3).plus(&placed(100, 8, 5));
        let others = placed(100, 9, 3).plus(&placed(300, 8, 5));
        assert_eq!(mean(&some, &others), Some(0.0));
        // One place better on three of four boards.
        let others = placed(100, 9, 4).plus(&placed(300, 8, 5));
        assert_eq!(mean(&some, &others), Some(-0.75));
        // Nine boards are too few to compare with: only level 8 counts.
        let others = placed(9, 9, 8).plus(&placed(10, 8, 4));
        assert_eq!(mean(&some, &others), Some(1.0));
        assert_eq!(mean(&some, &placed(300, 10, 8)), None);
        // Items count two by two.
        assert!(cell(9, 6) == cell(9, 7) && cell(9, 7) != cell(9, 8));
    }

    #[test]
    fn a_difference_shrinks_by_its_noise_against_the_usual_spread() {
        let shrunk = |n| {
            let (some, others) = (placed(n, 9, 3), placed(n, 9, 4));
            let delta = some.against_rest(&some.plus(&others)).unwrap();
            delta.shrunk(0.5_f64.sqrt())
        };
        // Placements vary by 5.25, so 21 boards against 21 have a noise of the square root of 0.5.
        assert!((shrunk(21) + 0.5).abs() < 1e-12);
        // Four times the boards halve it.
        assert!((shrunk(84) + 0.8).abs() < 1e-12);
    }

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

    #[test]
    fn components_pair_up_every_way_that_makes_the_most_items() {
        let made = |ids: &[&str]| {
            crafts(&strings(ids), &recipes())
                .into_iter()
                .map(|c| (c.items.join(" "), c.left.join(" ")))
                .collect::<Vec<_>>()
        };
        let pair = |a: &str, b: &str| (a.to_owned(), b.to_owned());
        assert_eq!(
            made(&["sword", "bow", "glove", "rod"]),
            [
                pair("blade edge", ""),
                pair("gauntlet slayer", ""),
                pair("gunblade whisper", ""),
            ]
        );
        assert_eq!(
            made(&["sword", "bow", "rod"]),
            [
                pair("blade", "sword"),
                pair("gunblade", "bow"),
                pair("slayer", "rod")
            ]
        );
        // Nothing here is made of two swords, or of a spatula and a bow.
        assert_eq!(made(&["sword", "sword"]), [pair("", "sword sword")]);
        assert_eq!(
            made(&["sword", "spatula", "bow"]),
            [pair("emblem", "bow"), pair("slayer", "spatula")]
        );
        assert_eq!(
            made(&["sword", "sword", "bow", "bow"]),
            [pair("slayer slayer", "")]
        );
        assert_eq!(made(&[]), [pair("", "")]);
    }

    #[test]
    fn a_comp_makes_what_does_best_in_it_and_shows_who_holds_it() {
        let mut b = Boards::default();
        add(
            &mut b,
            200,
            "ap",
            &[2, 3],
            &[("mage", &["gauntlet"]), ("tank", &["slayer"])],
        );
        add(&mut b, 200, "ap", &[4, 5], &[("mage", &["blade", "edge"])]);
        add(&mut b, 200, "ap", &[4, 5], &[("mage", &["x", "y"])]);
        add(
            &mut b,
            300,
            "ad",
            &[4, 5],
            &[("archer", &["blade", "edge"])],
        );
        add(&mut b, 300, "ad", &[4, 5], &[("archer", &["x", "y"])]);
        let e = b
            .explore(&holding(&[], &["sword", "bow", "glove", "rod"]), &recipes())
            .unwrap();
        assert_eq!(e.boards, 700);
        assert_eq!(keys(&e), ["ap", "ad"]);
        let [ap, ad] = &e.comps[..] else { panic!() };
        assert_eq!(ap.crafted, ["gauntlet", "slayer"]);
        assert_eq!(ad.crafted, ["blade", "edge"]);
        assert_eq!((ap.games, ad.games), (200, 300));
        assert!((ad.fit - 0.5).abs() < 1e-9);
        let on = |c: &CompFit| {
            c.carries
                .iter()
                .map(|c| (c.unit_id.clone(), c.item_ids.join(" ")))
                .collect::<Vec<_>>()
        };
        assert_eq!(on(ad), [("archer".into(), "blade edge".into())]);
        assert_eq!(ap.carries.len(), 2);
        assert!(ap.expected < 4.0 && (ad.expected - 4.5).abs() < 0.01);
        assert_eq!(ad.lineup.as_ref().unwrap().unit_ids, ["archer"]);
    }

    #[test]
    fn two_of_an_item_take_two_copies() {
        let mut b = Boards::default();
        add(&mut b, 150, "one", &[4], &[("a", &["blade"])]);
        add(&mut b, 150, "stacked", &[4], &[("a", &["blade", "blade"])]);
        add(
            &mut b,
            150,
            "split",
            &[4],
            &[("b", &["blade"]), ("a", &["blade"])],
        );
        let e = b
            .explore(&holding(&["blade", "blade"], &[]), &recipes())
            .unwrap();
        let mut on: Vec<_> = e
            .comps
            .iter()
            .map(|c| (c.key.as_str(), c.carries.len()))
            .collect();
        on.sort_unstable();
        assert_eq!(on, [("split", 2), ("stacked", 1)]);
        assert_eq!(e.boards, 300);
    }

    #[test]
    fn a_comp_that_seldom_holds_it_is_left_out_unless_every_comp_seldom_does() {
        let mut b = Boards::default();
        add(&mut b, 900, "usual", &[5], &[("a", &["blade"])]);
        add(&mut b, 100, "usual", &[1], &[("a", &["artifact"])]);
        add(&mut b, 100, "odd", &[1], &[("b", &["blade"])]);
        add(&mut b, 1900, "odd", &[5], &[("b", &["edge"])]);
        // Too few boards to say, however well they did.
        add(&mut b, 99, "rare", &[1], &[("c", &["blade"])]);
        let of = |item| keys(&b.explore(&holding(&[item], &[]), &recipes()).unwrap()).join(" ");
        assert_eq!(of("blade"), "usual");
        assert_eq!(of("artifact"), "usual");
        add(&mut b, 1900, "scarce", &[5], &[("d", &["edge"])]);
        add(&mut b, 100, "scarce", &[5], &[("d", &["relic"])]);
        let e = b.explore(&holding(&["relic"], &[]), &recipes()).unwrap();
        assert_eq!(keys(&e), ["scarce"]);
        assert!(e.drops.is_empty());
    }

    #[test]
    fn the_next_item_is_the_one_finished_builds_did_best_with() {
        let mut b = Boards::default();
        let build = |b: &mut Boards, n, place: &[u8], third| {
            add(b, n, "comp", place, &[("a", &["blade", "edge", third])]);
        };
        build(&mut b, 200, &[3, 4], "slayer");
        build(&mut b, 400, &[4, 5], "whisper");
        // A radiant or an emblem can't be made on purpose, and one odd build says nothing.
        build(&mut b, 200, &[1], "radiant");
        build(&mut b, 200, &[1], "emblem");
        build(&mut b, 5, &[1], "gunblade");
        // Unfinished.
        add(&mut b, 200, "comp", &[8], &[("a", &["blade", "edge"])]);
        let e = b
            .explore(&holding(&["edge"], &["bow", "rod"]), &recipes())
            .unwrap();
        let carry = &e.comps[0].carries[0];
        assert_eq!(carry.item_ids.len(), 2);
        let next: Vec<_> = carry.next.iter().map(|n| n.item_id.as_str()).collect();
        assert_eq!(next, ["slayer", "whisper"]);
        let [slayer, whisper] = &carry.next[..] else {
            panic!()
        };
        assert!(slayer.delta < -0.5 && whisper.delta > 0.5, "{carry:?}");
        assert!((slayer.used - 200.0 / 605.0).abs() < 1e-9);
        // Three items are a finished build.
        let e = b
            .explore(&holding(&["blade", "edge", "whisper"], &[]), &recipes())
            .unwrap();
        assert!(e.comps[0].carries[0].next.is_empty());
    }

    #[test]
    fn with_nothing_held_every_comp_shows_its_main_carry() {
        let mut b = Boards::default();
        let full: &[&str] = &["blade", "edge", "slayer"];
        add(
            &mut b,
            120,
            "late",
            &[5],
            &[("tank", &["edge"]), ("a", full)],
        );
        add(&mut b, 120, "strong", &[3], &[("b", full), ("tank", &[])]);
        let e = b.explore(&Holding::default(), &recipes()).unwrap();
        assert_eq!(keys(&e), ["strong", "late"]);
        assert_eq!(e.comps[1].carries[0].unit_id, "a");
        assert_eq!(e.comps[1].carries[0].next.len(), 3);
        let units = strings(&["b"]);
        let e = b
            .explore(
                &Holding {
                    units,
                    ..Holding::default()
                },
                &recipes(),
            )
            .unwrap();
        assert_eq!(keys(&e), ["strong"]);
    }

    #[test]
    fn with_no_comp_left_it_says_what_to_let_go_of() {
        let mut b = Boards::default();
        add(&mut b, 200, "comp", &[4], &[("a", &["blade", "edge"])]);
        add(&mut b, 10, "comp", &[4], &[("a", &["blade", "artifact"])]);
        let e = b
            .explore(
                &holding(&["blade", "artifact"], &["glove", "sword"]),
                &recipes(),
            )
            .unwrap();
        assert!(e.comps.is_empty() && e.boards == 0);
        let drops: Vec<_> = e.drops.iter().map(|d| (d.id.as_str(), d.boards)).collect();
        assert_eq!(drops, [("artifact", 200), ("glove", 10), ("sword", 10)]);
        // An id on none of the boards.
        let e = b
            .explore(&holding(&["blade", "gone"], &[]), &recipes())
            .unwrap();
        assert_eq!(e.drops.len(), 1);
    }
}
