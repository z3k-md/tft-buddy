//! Who the units on the board are, worked out from the trait list.
//!
//! The list says how many different champions of each trait are on the board, so few sets of
//! champions fit it, and fewer still have the champions already named among them. [`solve`] goes
//! through every set that fits, weighs each by how its champions look like the units with no name
//! yet, and says for each of those units who it is in most of the weight.
//!
//! What a set may explain otherwise, at a price each:
//! - **an emblem** gives its trait to a unit without it, so a count can be one more than the
//!   champions' ([`EMBLEM`]);
//! - **a second copy** of a champion counts for nothing, and neither does a unit that's no champion
//!   ([`SPARE`]).
//!
//! Two traits don't count champions with it. K/DA counts their stars. Collab belongs to one of a
//! few fixed groups of champions, another each match, so its count must fit one of the groups.
//!
//! The list shows nine rows, and says how many traits there are besides. Which they are is unknown,
//! but not all: started traits are in order, the nearest its first tier first and then by name, so
//! those left out come after the last one shown.

use std::cmp::Ordering;
use std::collections::BTreeMap;
use std::sync::LazyLock;

use buddy_set::{Catalog, CollabGroups, STAR_COUNTED};

use crate::set;
use crate::state::{TraitRow, TraitsRead};

/// The odds of an emblem, and of a unit that's a second copy or no champion, against none: natural
/// logarithms.
const EMBLEM: f64 = -4.0;
/// The same of one for a trait the catalog has no emblem of: it may be behind the game.
const NO_EMBLEM: f64 = -12.0;
const SPARE: f64 = -4.0;
/// The most emblems a set may take, and how many more than the fewest that fit: sets with more yet
/// weigh next to nothing.
const MOST_EMBLEMS: u8 = 5;
const SPARE_EMBLEMS: u8 = 1;
/// What a picture says for a champion: [`NEAR_WEIGHT`] for each cosine it's nearer than
/// [`NEUTRAL`], where it says nothing.
const NEAR_WEIGHT: f64 = 12.0;
const NEUTRAL: f32 = 0.4;
/// The odds of a champion against a unit's likeliest one below which it's ruled out, and what's left
/// of its weight when an earlier list did that.
const RULED_OUT: f64 = 1e-3;

/// The most units without a name, steps in the search, and work in weighing the sets found. A board
/// that needs more says too little to name anyone.
const MOST_UNKNOWN: usize = 9;
const MOST_STEPS: u32 = 20_000;
const MOST_WORK: usize = 4_000_000;

/// A unit on the board, as far as it's known.
#[derive(Debug, Clone, Default)]
pub struct Member<'a> {
    pub star: Option<u8>,
    /// Its champion's unit id, once it has a name.
    pub name: Option<&'a str>,
    /// How near its looks are to each champion sight was taught, by unit id, as a cosine. A champion
    /// that isn't there is one its looks say nothing about.
    pub near: &'a [(&'a str, f32)],
    /// Who earlier lists left it could be ([`Lineup::left`]), if any did.
    pub left: Option<&'a [&'static str]>,
}

/// Who a unit most likely is.
#[derive(Debug, Clone, PartialEq)]
pub struct Guess {
    pub unit_id: &'static str,
    /// How much of the weight says so, 0 to 1.
    pub sure: f64,
}

/// What a trait list and the units under it come to.
#[derive(Debug, Clone, PartialEq)]
pub struct Lineup {
    /// For each unit, who it is; `None` for one that had a name, and one nothing fits.
    pub guesses: Vec<Option<Guess>>,
    /// For each unit without a name, the champions the list doesn't rule out, whatever they look
    /// like.
    pub left: Vec<Vec<&'static str>>,
    /// The fewest emblems the list can be explained with. With a few, there are more ways to be
    /// wrong.
    pub emblems: u8,
}

/// A trait's place in [`Facts::traits`], and a champion's in [`Facts::champions`].
type Trait = usize;
type Champion = usize;

struct TraitFact {
    name: String,
    first: u8,
    /// An emblem gives it.
    emblem: bool,
}

struct ChampionFact {
    id: String,
    traits: Vec<Trait>,
}

/// What the catalog knows of who has which trait.
struct Facts {
    traits: Vec<TraitFact>,
    champions: Vec<ChampionFact>,
    by_id: BTreeMap<String, Champion>,
    /// The one that counts stars, and the one that belongs to a group.
    stars: Option<Trait>,
    collab: Option<Trait>,
    /// Collab's groups, each with whoever always has it.
    groups: Vec<Vec<Champion>>,
}

static FACTS: LazyLock<Facts> = LazyLock::new(|| Facts::of(set::catalog()));

impl Facts {
    fn of(catalog: &Catalog) -> Self {
        let at: BTreeMap<&str, Trait> = catalog
            .traits
            .iter()
            .enumerate()
            .map(|(i, t)| (t.id.as_str(), i))
            .collect();
        let champions: Vec<ChampionFact> = catalog
            .units
            .iter()
            .map(|u| ChampionFact {
                id: u.id.clone(),
                traits: u
                    .traits
                    .iter()
                    .filter_map(|t| at.get(t.as_str()).copied())
                    .collect(),
            })
            .collect();
        let by_id: BTreeMap<String, Champion> = champions
            .iter()
            .enumerate()
            .map(|(i, c)| (c.id.clone(), i))
            .collect();
        let collab = CollabGroups::for_catalog(catalog);
        let members = |ids: &[String]| {
            ids.iter()
                .filter_map(|id| by_id.get(id).copied())
                .collect::<Vec<_>>()
        };
        let groups = collab.as_ref().map_or(Vec::new(), |c| {
            c.groups
                .iter()
                .map(|g| [members(g), members(&c.always)].concat())
                .collect()
        });
        Facts {
            stars: catalog.traits.iter().position(|t| t.id == STAR_COUNTED),
            collab: collab.and_then(|c| at.get(c.trait_id.as_str()).copied()),
            groups,
            by_id,
            traits: catalog
                .traits
                .iter()
                .map(|t| TraitFact {
                    name: t.name.clone(),
                    first: set::first_tier(t),
                    emblem: catalog.has_emblem(&t.id),
                })
                .collect(),
            champions,
        }
    }

    /// Whether the champion has the trait that counts stars.
    fn counts_stars(&self, champion: Champion) -> bool {
        self.stars
            .is_some_and(|k| self.champions[champion].traits.contains(&k))
    }

    /// Whether a started trait at `count` stands after the row in the list.
    fn after(&self, of: Trait, count: u8, row: &TraitRow) -> bool {
        let t = &self.traits[of];
        if row.active {
            return true;
        }
        let first = self.first_of(row);
        let (a, b) = (
            u32::from(count) * u32::from(first),
            u32::from(row.count) * u32::from(t.first),
        );
        count < t.first
            && match a.cmp(&b) {
                Ordering::Less => true,
                Ordering::Equal => Some(t.name.as_str()) > row.name.as_deref(),
                Ordering::Greater => false,
            }
    }

    fn first_of(&self, row: &TraitRow) -> u8 {
        let named = self
            .traits
            .iter()
            .find(|t| Some(t.name.as_str()) == row.name.as_deref());
        named.map_or(1, |t| t.first)
    }
}

/// Names the units on the board that have no name yet, by the trait list. `None` when the list isn't
/// whole, no set of champions fits it with the names there are, or too many would.
pub fn solve(list: &TraitsRead, units: &[Member]) -> Option<Lineup> {
    let facts = &*FACTS;
    let unknown: Vec<usize> = (0..units.len())
        .filter(|&u| units[u].name.is_none())
        .collect();
    if !list.whole() || unknown.len() > MOST_UNKNOWN {
        return None;
    }
    let mut known: Vec<Champion> = Vec::new();
    let mut known_stars: Option<u8> = Some(0);
    for unit in units.iter().filter(|u| u.name.is_some()) {
        // A summon has a name too, and brings no trait.
        let Some(&champion) = unit.name.and_then(|name| facts.by_id.get(name)) else {
            continue;
        };
        if known.contains(&champion) {
            continue;
        }
        known.push(champion);
        if facts.counts_stars(champion) {
            known_stars = known_stars.zip(unit.star).map(|(a, b)| a + b);
        }
    }

    let mut search = Search::new(facts, list, unknown.len())?;
    for &champion in &known {
        if !search.fits(champion) {
            return None;
        }
        search.take(champion);
    }
    search.room = unknown.len();
    let looks = Looks::of(facts, units, &unknown);
    let mut tally = Tally {
        weights: vec![vec![0.0; facts.champions.len()]; unknown.len()],
        total: 0.0,
        work: 0,
    };
    let stars_left = search
        .stars_shown
        .zip(known_stars)
        .map(|(n, k)| i16::from(n) - i16::from(k));
    let mut fewest = None;
    for emblems in 0..=MOST_EMBLEMS {
        search.emblems_left = emblems;
        let ok = search.go(&mut |set: &Set| {
            tally.add(facts, &looks, set, &known, stars_left);
            tally.work <= MOST_WORK
        });
        if !ok {
            return None;
        }
        if tally.total > 0.0 && emblems == *fewest.get_or_insert(emblems) + SPARE_EMBLEMS {
            break;
        }
    }
    let emblems = fewest?;
    let (guesses, left) = tally.answer(facts, &looks, &unknown, units.len());
    Some(Lineup {
        guesses,
        left,
        emblems,
    })
}

/// A set of champions that fits the list.
struct Set<'a> {
    /// The ones not named yet.
    new: &'a [Champion],
    /// The odds of the emblems it takes.
    price: f64,
}

/// The way through every set of champions that fits a trait list, each found once.
struct Search<'a> {
    facts: &'a Facts,
    /// How many champions of each trait the list still wants; `None` for one it doesn't show.
    left: Vec<Option<u8>>,
    /// The last row, when there are traits besides, and how many of those.
    last: Option<&'a TraitRow>,
    besides: u8,
    /// How many champions so far have each trait the list doesn't show.
    hidden: Vec<u8>,
    stars_shown: Option<u8>,
    collab_shown: Option<u8>,
    /// The champions taken: the named ones, then the rest.
    taken: Vec<Champion>,
    named: usize,
    out: Vec<bool>,
    /// The price of the emblems taken, and how many more to take, no fewer.
    price: f64,
    emblems_left: u8,
    room: usize,
    steps: u32,
}

impl<'a> Search<'a> {
    fn new(facts: &'a Facts, list: &'a TraitsRead, room: usize) -> Option<Self> {
        let mut left = vec![None; facts.traits.len()];
        for row in &list.rows {
            let at = facts
                .traits
                .iter()
                .position(|t| Some(&t.name) == row.name.as_ref())?;
            left[at] = Some(row.count);
        }
        let mut shown = |t: Option<Trait>| t.and_then(|t| left[t].take());
        let (stars_shown, collab_shown) = (shown(facts.stars), shown(facts.collab));
        let besides = list.more?;
        Some(Search {
            facts,
            left,
            last: list.rows.last().filter(|_| besides > 0),
            besides,
            hidden: vec![0; facts.traits.len()],
            stars_shown,
            collab_shown,
            taken: Vec::new(),
            named: 0,
            out: vec![false; facts.champions.len()],
            price: 0.0,
            emblems_left: 0,
            room,
            steps: 0,
        })
    }

    fn special(&self, t: Trait) -> bool {
        Some(t) == self.facts.collab || Some(t) == self.facts.stars && self.stars_shown.is_some()
    }

    /// How many traits the list doesn't show the champions so far have.
    fn hidden_used(&self) -> u8 {
        self.hidden.iter().filter(|n| **n > 0).count() as u8
    }

    /// Whether the list has room for one more champion like this.
    fn fits(&self, champion: Champion) -> bool {
        let mut new_hidden = 0;
        self.facts.champions[champion].traits.iter().all(|&t| {
            if self.special(t) {
                return true;
            }
            match self.left[t] {
                Some(n) => n > 0,
                None => {
                    new_hidden += u8::from(self.hidden[t] == 0);
                    self.hidden_used() + new_hidden <= self.besides
                        && self
                            .last
                            .is_some_and(|row| self.facts.after(t, self.hidden[t] + 1, row))
                }
            }
        })
    }

    fn take(&mut self, champion: Champion) {
        self.count(champion, true);
        self.taken.push(champion);
        self.out[champion] = true;
        self.named += 1;
    }

    fn count(&mut self, champion: Champion, add: bool) {
        let facts = self.facts;
        for &t in &facts.champions[champion].traits {
            if self.special(t) {
                continue;
            }
            let (n, up) = match &mut self.left[t] {
                Some(n) => (n, !add),
                None => (&mut self.hidden[t], add),
            };
            *n = if up { *n + 1 } else { *n - 1 };
        }
    }

    /// Hands every set that fits to `found`. False when it gave up, or `found` did.
    fn go(&mut self, found: &mut impl FnMut(&Set) -> bool) -> bool {
        self.steps += 1;
        if self.steps > MOST_STEPS {
            return false;
        }
        let new = self.taken.len() - self.named;
        // The trait with the fewest ways to go on, each way tried and then ruled out.
        let mut next: Option<(Trait, Vec<Champion>)> = None;
        for t in 0..self.left.len() {
            if self.left[t].is_none_or(|n| n == 0) {
                continue;
            }
            let ways: Vec<Champion> = if new < self.room {
                self.having(t)
            } else {
                Vec::new()
            };
            if next.as_ref().is_none_or(|(_, w)| ways.len() < w.len()) {
                let none = ways.is_empty();
                next = Some((t, ways));
                if none {
                    break;
                }
            }
        }
        if let Some((t, ways)) = next {
            let mut ok = self.each(&ways, found);
            // With all of them ruled out, only emblems are left.
            let more = self.left[t].unwrap_or(0);
            if ok && more <= self.emblems_left {
                let price = if self.facts.traits[t].emblem {
                    EMBLEM
                } else {
                    NO_EMBLEM
                };
                let price = price * f64::from(more);
                self.price += price;
                self.left[t] = Some(0);
                self.emblems_left -= more;
                ok = self.go(found);
                self.emblems_left += more;
                self.price -= price;
                self.left[t] = Some(more);
            }
            self.allow(&ways);
            return ok;
        }
        if !self.settle(found) {
            return false;
        }
        // Champions with only traits the list doesn't show or counts otherwise.
        if new == self.room {
            return true;
        }
        let ways: Vec<Champion> = (0..self.out.len())
            .filter(|&c| !self.out[c] && self.fits(c))
            .collect();
        let ok = self.each(&ways, found);
        self.allow(&ways);
        ok
    }

    fn having(&self, t: Trait) -> Vec<Champion> {
        let all = 0..self.facts.champions.len();
        all.filter(|&c| !self.out[c] && self.facts.champions[c].traits.contains(&t) && self.fits(c))
            .collect()
    }

    fn each(&mut self, ways: &[Champion], found: &mut impl FnMut(&Set) -> bool) -> bool {
        for &c in ways {
            self.out[c] = true;
            self.count(c, true);
            self.taken.push(c);
            let ok = self.go(found);
            self.taken.pop();
            self.count(c, false);
            if !ok {
                return false;
            }
        }
        true
    }

    fn allow(&mut self, ways: &[Champion]) {
        for &c in ways {
            self.out[c] = false;
        }
    }

    /// Hands on the set taken, if the rest of the list fits it too.
    fn settle(&mut self, found: &mut impl FnMut(&Set) -> bool) -> bool {
        let facts = self.facts;
        let hidden = self.hidden_used();
        // Collab: some group has as many of them as the list says, shown, left out or none.
        let fewest = match facts.collab {
            None => Some(self.besides - hidden),
            Some(collab) => facts
                .groups
                .iter()
                .filter_map(|group| {
                    let n = group.iter().filter(|c| self.taken.contains(c)).count() as u8;
                    let (hidden, emblems) = match (self.collab_shown, n) {
                        (Some(shown), _) => (hidden, shown.checked_sub(n)?),
                        (None, 0) => (hidden, 0),
                        (None, _) => {
                            let after = self.last.is_some_and(|row| facts.after(collab, n, row));
                            (
                                hidden + u8::from(after),
                                if after { 0 } else { return None },
                            )
                        }
                    };
                    Some(emblems + self.besides.checked_sub(hidden)?)
                })
                .min(),
        };
        // Traits left out that no champion has are emblems'.
        fewest != Some(self.emblems_left)
            || found(&Set {
                new: &self.taken[self.named..],
                price: self.price + EMBLEM * f64::from(self.emblems_left),
            })
    }
}

/// What the units without a name look like, and their stars.
struct Looks {
    /// For each, how much its looks say for each champion: 1 for nothing.
    likely: Vec<Vec<f64>>,
    /// And for a summon.
    summon: Vec<f64>,
    stars: Vec<Option<u8>>,
}

impl Looks {
    fn of(facts: &Facts, units: &[Member], unknown: &[usize]) -> Self {
        let mut summon = vec![1.0; unknown.len()];
        let likely = |(u, summon): (&usize, &mut f64)| {
            let mut likely = vec![1.0; facts.champions.len()];
            for (id, near) in units[*u].near {
                let says = (NEAR_WEIGHT * f64::from(near - NEUTRAL)).exp();
                match facts.by_id.get(*id) {
                    Some(&c) => likely[c] = says,
                    None => *summon = summon.max(says),
                }
            }
            if let Some(left) = units[*u].left {
                for (says, champion) in likely.iter_mut().zip(&facts.champions) {
                    if !left.contains(&champion.id.as_str()) {
                        *says *= RULED_OUT;
                    }
                }
            }
            likely
        };
        Looks {
            likely: unknown.iter().zip(&mut summon).map(likely).collect(),
            summon,
            stars: unknown.iter().map(|&u| units[u].star).collect(),
        }
    }
}

/// The weight of each champion for each unit without a name, over the sets found.
struct Tally {
    weights: Vec<Vec<f64>>,
    total: f64,
    /// Steps it took.
    work: usize,
}

impl Tally {
    /// Adds every way to give the set's champions to the units: each champion a unit, and a unit
    /// left over is a second copy of one, or none.
    fn add(
        &mut self,
        facts: &Facts,
        looks: &Looks,
        set: &Set,
        known: &[Champion],
        stars_left: Option<i16>,
    ) {
        let units = looks.likely.len();
        // Those whose stars count first: once they have their units, the stars must be the list's.
        let mut order: Vec<Champion> = set
            .new
            .iter()
            .copied()
            .filter(|&c| facts.counts_stars(c))
            .collect();
        let starred = order.len();
        order.extend(set.new.iter().copied().filter(|&c| !facts.counts_stars(c)));

        let spare: Vec<f64> = (0..units)
            .map(|u| {
                let copy = set.new.iter().chain(known).map(|&c| looks.likely[u][c]);
                SPARE.exp() * copy.fold(looks.summon[u], f64::max)
            })
            .collect();
        let masks = 1usize << units;
        self.work += masks * units * (order.len() + 1);
        // Stars the list has besides may be an emblem's.
        let stars_fit = |mask: usize| {
            let Some(left) = stars_left else {
                return 1.0;
            };
            let on = (0..units)
                .filter(|u| mask >> u & 1 == 1)
                .map(|u| looks.stars[u]);
            match on.sum::<Option<u8>>().map(|sum| left - i16::from(sum)) {
                None | Some(0) => 1.0,
                Some(1..=3) => EMBLEM.exp(),
                Some(_) => 0.0,
            }
        };
        // Forward: the weight of the first champions standing on exactly these units.
        let mut forward = vec![vec![0.0; masks]; order.len() + 1];
        forward[0][0] = 1.0;
        for i in 0..=order.len() {
            if i == starred {
                for (mask, w) in forward[i].iter_mut().enumerate().filter(|(_, w)| **w > 0.0) {
                    *w *= stars_fit(mask);
                }
            }
            if i == order.len() {
                break;
            }
            for mask in 0..masks {
                let w = forward[i][mask];
                if w == 0.0 {
                    continue;
                }
                for u in (0..units).filter(|u| mask >> u & 1 == 0) {
                    forward[i + 1][mask | 1 << u] += w * looks.likely[u][order[i]];
                }
            }
        }
        // Backward: the weight of the rest, given the units the first ones stand on.
        let mut back = vec![0.0; masks];
        let mut total = 0.0;
        for (mask, w) in back.iter_mut().enumerate() {
            *w = (0..units)
                .filter(|u| mask >> u & 1 == 0)
                .map(|u| spare[u])
                .product();
            total += *w * forward[order.len()][mask];
        }
        if total == 0.0 {
            return;
        }
        let price = set.price.exp();
        self.total += price * total;
        for i in (0..order.len()).rev() {
            if i + 1 == starred {
                back.iter_mut()
                    .enumerate()
                    .for_each(|(mask, w)| *w *= stars_fit(mask));
            }
            let mut before = vec![0.0; masks];
            for (mask, before) in before.iter_mut().enumerate() {
                for u in (0..units).filter(|u| mask >> u & 1 == 0) {
                    let w = looks.likely[u][order[i]] * back[mask | 1 << u];
                    *before += w;
                    self.weights[u][order[i]] += price * w * forward[i][mask];
                }
            }
            back = before;
        }
    }

    /// Each unit's likeliest champion, and those the list alone leaves it: the weights with its
    /// looks taken out again.
    fn answer(
        &self,
        facts: &'static Facts,
        looks: &Looks,
        unknown: &[usize],
        units: usize,
    ) -> (Vec<Option<Guess>>, Vec<Vec<&'static str>>) {
        let mut guesses = vec![None; units];
        let mut left = vec![Vec::new(); units];
        for (i, &u) in unknown.iter().enumerate() {
            let listed = self.weights[i]
                .iter()
                .zip(&looks.likely[i])
                .map(|(w, l)| w / l);
            let listed: Vec<f64> = listed.collect();
            let most = listed.iter().copied().fold(0.0, f64::max);
            let may_be = listed
                .iter()
                .enumerate()
                .filter(|(_, w)| **w > most * RULED_OUT);
            left[u] = may_be
                .map(|(c, _)| facts.champions[c].id.as_str())
                .collect();
            let best = self.weights[i]
                .iter()
                .enumerate()
                .max_by(|a, b| a.1.total_cmp(b.1));
            guesses[u] = best.filter(|(_, w)| **w > 0.0).map(|(c, w)| Guess {
                unit_id: &facts.champions[c].id,
                sure: w / self.total,
            });
        }
        (guesses, left)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list(rows: &[(&str, u8, bool)], more: u8) -> TraitsRead {
        let row = |&(name, count, active): &(&str, u8, bool)| TraitRow {
            name: Some(name.into()),
            count,
            active,
        };
        TraitsRead {
            rows: rows.iter().map(row).collect(),
            more: Some(more),
        }
    }

    fn named(id: &str) -> Member<'_> {
        Member {
            star: Some(1),
            name: Some(id),
            near: &[],
            left: None,
        }
    }

    fn stranger<'a>(near: &'a [(&'a str, f32)]) -> Member<'a> {
        Member {
            star: Some(1),
            name: None,
            near,
            left: None,
        }
    }

    fn guess(line: &Lineup, unit: usize) -> (&str, bool) {
        let guess = line.guesses[unit].as_ref().expect("someone fits");
        (guess.unit_id, guess.sure > 0.95)
    }

    /// Amumu's one trait, which no one else has.
    fn amumus() -> String {
        let amumu = &FACTS.champions[FACTS.by_id["DA_Amumu19"]];
        FACTS.traits[amumu.traits[0]].name.clone()
    }

    #[test]
    fn a_trait_only_one_champion_has_names_it_without_a_picture() {
        // Braum has Illbeats and Juggernaut.
        let own = amumus();
        let rows = [
            (own.as_str(), 1, true),
            ("Illbeats", 1, false),
            ("Juggernaut", 1, false),
        ];
        let line = solve(&list(&rows, 0), &[named("DA_Braum19"), stranger(&[])]).unwrap();
        assert_eq!(guess(&line, 1), ("DA_Amumu19", true));
        assert_eq!(line.guesses[0], None, "it has a name");
    }

    #[test]
    fn twins_need_a_picture() {
        // Taric and Zac have the same two traits.
        let rows = [("Beach Pop", 1, false), ("Juggernaut", 1, false)];
        let traits = |id: &str| {
            let c = &FACTS.champions[FACTS.by_id[id]];
            c.traits
                .iter()
                .map(|&t| FACTS.traits[t].name.as_str())
                .collect::<Vec<_>>()
        };
        assert_eq!(traits("DA_Taric19"), traits("DA_Zac19"));
        let line = solve(&list(&rows, 0), &[stranger(&[])]).unwrap();
        assert!(!guess(&line, 0).1, "{line:?}");
        let near = [("DA_Taric19", 0.1), ("DA_Zac19", 0.7), ("DA_Jinx19", 0.8)];
        let line = solve(&list(&rows, 0), &[stranger(&near)]).unwrap();
        assert_eq!(
            guess(&line, 0),
            ("DA_Zac19", true),
            "whatever else it looks like"
        );
    }

    #[test]
    fn kda_counts_stars() {
        // Lillia has Bodyguard and K/DA, and two stars of it are only the second unit's.
        let own = amumus();
        let rows = [
            (own.as_str(), 1, true),
            ("K/DA", 2, false),
            ("Bodyguard", 1, false),
        ];
        let (one, mut two) = (stranger(&[]), stranger(&[]));
        two.star = Some(2);
        let line = solve(&list(&rows, 0), &[one, two]).unwrap();
        assert_eq!(guess(&line, 0), ("DA_Amumu19", true));
        assert_eq!(guess(&line, 1), ("DA_Lillia19", true));
    }

    #[test]
    fn traits_left_out_come_after_the_last_row() {
        let row = TraitRow {
            name: Some("Encore".into()),
            count: 1,
            active: false,
        };
        let at = |name: &str| FACTS.traits.iter().position(|t| t.name == name).unwrap();
        assert!(
            FACTS.after(at("Hitmaker"), 1, &row),
            "1 of 2 too, and later by name"
        );
        assert!(!FACTS.after(at("Arcanist"), 1, &row));
        assert!(FACTS.after(at("Beach Pop"), 1, &row), "1 of 3");
        assert!(!FACTS.after(at("Beach Pop"), 2, &row));
        assert!(
            !FACTS.after(at("Hitmaker"), 2, &row),
            "it's active, and those come first"
        );
    }

    #[test]
    fn a_list_the_names_dont_fit_says_nothing() {
        let rows = [("Beach Pop", 1, false), ("Juggernaut", 1, false)];
        assert_eq!(
            solve(&list(&rows, 0), &[named("DA_Braum19"), stranger(&[])]),
            None
        );
        let mut covered = list(&rows, 0);
        covered.rows.push(TraitRow::hidden());
        assert_eq!(solve(&covered, &[stranger(&[])]), None);
    }
}
