//! The way through every set of champions that fits a trait list, each found once.

use super::facts::{Champion, Facts, Row, Trait};
use crate::state::{TraitRow, TraitsRead};

/// The odds of an emblem against none: a natural logarithm.
pub const EMBLEM: f64 = -4.0;
/// The same of one for a trait the catalog has no emblem of: it may be behind the game.
const NO_EMBLEM: f64 = -12.0;
/// The most steps a search takes: a list that needs more says too little to name anyone.
const MOST_STEPS: u32 = 20_000;

/// A set of champions that fits the list.
pub struct Set<'a> {
    /// The ones not named yet.
    pub new: &'a [Champion],
    /// The odds of the emblems it takes.
    pub price: f64,
}

pub struct Search<'a> {
    facts: &'a Facts,
    /// How many champions of each trait the list still wants; `None` for one it doesn't show.
    wanted: Vec<Option<u8>>,
    /// The last row, and how many traits there are besides.
    last: Option<Row>,
    besides: u8,
    /// How many champions so far have each trait the list doesn't show.
    hidden: Vec<u8>,
    pub stars_shown: Option<u8>,
    collab_shown: Option<u8>,
    /// The champions taken: the named ones, then the rest, of which there is `room` for so many.
    taken: Vec<Champion>,
    named: usize,
    room: usize,
    /// Those taken or tried already.
    out: Vec<bool>,
    /// The price of the emblems taken, and how many more to take, no fewer.
    price: f64,
    emblems_left: u8,
    steps: u32,
}

impl<'a> Search<'a> {
    /// `None` when the list has a trait the catalog hasn't, or no place for the champions already
    /// `named`.
    pub fn new(
        facts: &'a Facts,
        list: &TraitsRead,
        named: &[Champion],
        room: usize,
    ) -> Option<Self> {
        let row = |row: &TraitRow| {
            let name = row.name.as_ref()?;
            Some(Row {
                of: facts.traits.iter().position(|t| t.name == *name)?,
                count: row.count,
                active: row.active,
            })
        };
        let rows: Vec<Row> = list.rows.iter().map(row).collect::<Option<_>>()?;
        let mut wanted = vec![None; facts.traits.len()];
        for row in &rows {
            wanted[row.of] = Some(row.count);
        }
        let mut shown = |t: Option<Trait>| t.and_then(|t| wanted[t].take());
        let (stars_shown, collab_shown) = (shown(facts.stars), shown(facts.collab));
        let mut search = Search {
            facts,
            wanted,
            last: rows.last().copied(),
            besides: list.more?,
            hidden: vec![0; facts.traits.len()],
            stars_shown,
            collab_shown,
            taken: Vec::new(),
            named: named.len(),
            room,
            out: vec![false; facts.champions.len()],
            price: 0.0,
            emblems_left: 0,
            steps: 0,
        };
        for &champion in named {
            if !search.fits(champion) {
                return None;
            }
            search.take(champion);
        }
        Some(search)
    }

    /// Hands every set that fits and takes just so many emblems to `found`. False when it gave up,
    /// or `found` did.
    pub fn sets(&mut self, emblems: u8, found: &mut impl FnMut(&Set) -> bool) -> bool {
        self.emblems_left = emblems;
        self.go(found)
    }

    fn go(&mut self, found: &mut impl FnMut(&Set) -> bool) -> bool {
        self.steps += 1;
        if self.steps > MOST_STEPS {
            return false;
        }
        if let Some((t, ways)) = self.narrowest() {
            // With all of them ruled out, only emblems are left.
            let ok = self.try_each(&ways, found) && self.with_emblems(t, found);
            self.allow(&ways);
            return ok;
        }
        if !self.settle(found) {
            return false;
        }
        if self.full() {
            return true;
        }
        // Champions with only traits the list doesn't show or counts otherwise.
        let ways: Vec<Champion> = (0..self.out.len())
            .filter(|&c| !self.out[c] && self.fits(c))
            .collect();
        let ok = self.try_each(&ways, found);
        self.allow(&ways);
        ok
    }

    /// The wanted trait with the fewest champions to go on with, and those.
    fn narrowest(&self) -> Option<(Trait, Vec<Champion>)> {
        let mut narrowest: Option<(Trait, Vec<Champion>)> = None;
        for t in (0..self.wanted.len()).filter(|&t| self.wanted[t].is_some_and(|n| n > 0)) {
            let ways = self.ways(t);
            if ways.is_empty() {
                return Some((t, ways));
            }
            if narrowest.as_ref().is_none_or(|(_, w)| ways.len() < w.len()) {
                narrowest = Some((t, ways));
            }
        }
        narrowest
    }

    fn ways(&self, t: Trait) -> Vec<Champion> {
        if self.full() {
            return Vec::new();
        }
        let having = self.facts.traits[t].champions.iter().copied();
        having.filter(|&c| !self.out[c] && self.fits(c)).collect()
    }

    fn full(&self) -> bool {
        self.taken.len() - self.named == self.room
    }

    /// Goes on with each of these in turn, and then without it.
    fn try_each(&mut self, ways: &[Champion], found: &mut impl FnMut(&Set) -> bool) -> bool {
        ways.iter().all(|&champion| {
            self.take(champion);
            let ok = self.go(found);
            self.taken.pop();
            self.count(champion, false);
            ok
        })
    }

    fn allow(&mut self, ways: &[Champion]) {
        for &champion in ways {
            self.out[champion] = false;
        }
    }

    /// Goes on with emblems for all that's still wanted of a trait, if there are so many.
    fn with_emblems(&mut self, t: Trait, found: &mut impl FnMut(&Set) -> bool) -> bool {
        let wanted = self.wanted[t].unwrap_or(0);
        if wanted > self.emblems_left {
            return true;
        }
        let each = if self.facts.traits[t].emblem {
            EMBLEM
        } else {
            NO_EMBLEM
        };
        let price = each * f64::from(wanted);
        self.price += price;
        self.wanted[t] = Some(0);
        self.emblems_left -= wanted;
        let ok = self.go(found);
        self.emblems_left += wanted;
        self.price -= price;
        self.wanted[t] = Some(wanted);
        ok
    }

    /// Whether the list has room for one more champion like this.
    fn fits(&self, champion: Champion) -> bool {
        let mut hidden = self.hidden_used();
        self.facts.champions[champion].traits.iter().all(|&t| {
            if self.counted_otherwise(t) {
                return true;
            }
            if let Some(n) = self.wanted[t] {
                return n > 0;
            }
            hidden += u8::from(self.hidden[t] == 0);
            hidden <= self.besides && self.may_be_left_out(t, self.hidden[t] + 1)
        })
    }

    /// Whether how many champions have the trait isn't what its row says.
    fn counted_otherwise(&self, t: Trait) -> bool {
        Some(t) == self.facts.collab || Some(t) == self.facts.stars && self.stars_shown.is_some()
    }

    fn may_be_left_out(&self, t: Trait, count: u8) -> bool {
        self.last
            .is_some_and(|last| self.facts.after(last, t, count))
    }

    /// How many traits the list doesn't show the champions so far have.
    fn hidden_used(&self) -> u8 {
        self.hidden.iter().filter(|n| **n > 0).count() as u8
    }

    fn take(&mut self, champion: Champion) {
        self.out[champion] = true;
        self.count(champion, true);
        self.taken.push(champion);
    }

    fn count(&mut self, champion: Champion, add: bool) {
        let facts = self.facts;
        for &t in &facts.champions[champion].traits {
            if self.counted_otherwise(t) {
                continue;
            }
            let (n, up) = match &mut self.wanted[t] {
                Some(n) => (n, !add),
                None => (&mut self.hidden[t], add),
            };
            *n = if up { *n + 1 } else { *n - 1 };
        }
    }

    /// Hands on the set taken, if the rest of the list fits it too.
    fn settle(&mut self, found: &mut impl FnMut(&Set) -> bool) -> bool {
        self.emblems_besides() != Some(self.emblems_left)
            || found(&Set {
                new: &self.taken[self.named..],
                price: self.price + EMBLEM * f64::from(self.emblems_left),
            })
    }

    /// The fewest emblems that give the list what the champions taken don't: Collab's count, and
    /// the traits it leaves out. `None` when nothing does.
    fn emblems_besides(&self) -> Option<u8> {
        let hidden = self.hidden_used();
        let Some(collab) = self.facts.collab else {
            return Some(self.besides - hidden);
        };
        // Some group has as many of them as the list says, shown, left out or none.
        let with_group = |group: &Vec<Champion>| {
            let n = group.iter().filter(|c| self.taken.contains(c)).count() as u8;
            let (hidden, emblems) = match self.collab_shown {
                Some(shown) => (hidden, shown.checked_sub(n)?),
                None if n == 0 => (hidden, 0),
                None if self.may_be_left_out(collab, n) => (hidden + 1, 0),
                None => return None,
            };
            Some(emblems + self.besides.checked_sub(hidden)?)
        };
        self.facts.groups.iter().filter_map(with_group).min()
    }
}
