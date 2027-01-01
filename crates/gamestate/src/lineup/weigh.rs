//! How much of the weight of the sets found is each champion's, for each unit without a name.

use super::facts::{Champion, Facts};
use super::search::{EMBLEM, Set};
use super::{Answer, Guess, Member};

/// The odds of a unit that's a second copy or no champion, against none: a natural logarithm.
const SPARE: f64 = -4.0;
/// What a picture says for a champion: this for each cosine it's nearer than [`NEUTRAL`], where it
/// says nothing.
const NEAR_WEIGHT: f64 = 12.0;
const NEUTRAL: f32 = 0.4;
/// A champion with lower odds than this against a unit's likeliest one is ruled out.
const LEAST_ODDS: f64 = 1e-3;
/// What's left of the weight of one that an earlier list ruled out: it may have been wrong.
const RULED_OUT: f64 = 1e-3;
/// The most work in weighing the sets found: more say too little to name anyone.
const MOST_WORK: usize = 4_000_000;

/// What a unit without a name looks like, and its stars.
struct Look {
    /// How much its looks say for each champion: 1 for nothing.
    likely: Vec<f64>,
    /// And for a summon.
    summon: f64,
    star: Option<u8>,
}

impl Look {
    fn of(facts: &Facts, unit: &Member) -> Self {
        let mut likely = vec![1.0; facts.champions.len()];
        let mut summon = 1.0f64;
        for (id, near) in unit.near {
            let says = (NEAR_WEIGHT * f64::from(near - NEUTRAL)).exp();
            match facts.by_id.get(*id) {
                Some(&c) => likely[c] = says,
                None => summon = summon.max(says),
            }
        }
        if let Some(candidates) = unit.candidates {
            for (says, champion) in likely.iter_mut().zip(&facts.champions) {
                if !candidates.contains(&champion.id.as_str()) {
                    *says *= RULED_OUT;
                }
            }
        }
        Self {
            likely,
            summon,
            star: unit.star,
        }
    }
}

/// The ways to give a set's champions to the units without a name: each champion a unit, and a unit
/// left over is a second copy of one, or none. Units are bits of a mask, and the champions take
/// theirs in order, so a mask of so many units is where the first so many champions stand.
struct Ways<'a> {
    looks: &'a [Look],
    /// The champions: first the `starred` ones, whose stars the list counts.
    order: Vec<Champion>,
    starred: usize,
    /// How many stars it counts past those of the named, if that's known.
    stars_left: Option<i16>,
    /// The odds of each unit when it's left over.
    spare: Vec<f64>,
}

impl Ways<'_> {
    /// The masks of `n` units.
    fn masks(&self, n: usize) -> impl Iterator<Item = usize> + use<> {
        (0..1 << self.looks.len()).filter(move |mask: &usize| mask.count_ones() as usize == n)
    }

    fn free(&self, mask: usize) -> impl Iterator<Item = usize> + use<> {
        (0..self.looks.len()).filter(move |u| mask >> u & 1 == 0)
    }

    /// How many stars the list counts past those of the units in `mask`, if that's known.
    fn stars_over(&self, mask: usize) -> Option<i16> {
        let on = (0..self.looks.len()).filter(|u| mask >> u & 1 == 1);
        let stars = on.map(|u| self.looks[u].star).sum::<Option<u8>>()?;
        Some(self.stars_left? - i16::from(stars))
    }

    /// The odds of the stars the list counts, once the champions whose stars those are have their
    /// units and no other has: the first `n` stand in `mask`.
    fn stars_fit(&self, n: usize, mask: usize) -> f64 {
        if n != self.starred {
            return 1.0;
        }
        match self.stars_over(mask) {
            None | Some(0) => 1.0,
            // Those of a unit with an emblem.
            Some(1..=3) => EMBLEM.exp(),
            Some(_) => 0.0,
        }
    }

    /// Whether every way to place them takes an emblem for the stars the list counts.
    fn stars_take_an_emblem(&self) -> bool {
        let mut over = self.masks(self.starred).map(|mask| self.stars_over(mask));
        over.all(|over| over.is_some_and(|stars| stars != 0))
    }

    /// For each mask, the weight of the first champions standing there.
    fn first(&self) -> Vec<f64> {
        let mut first = vec![0.0; 1 << self.looks.len()];
        first[0] = 1.0;
        for n in 0..=self.order.len() {
            for mask in self.masks(n) {
                first[mask] *= self.stars_fit(n, mask);
                let Some(&next) = self.order.get(n) else {
                    continue;
                };
                for u in self.free(mask) {
                    first[mask | 1 << u] += first[mask] * self.looks[u].likely[next];
                }
            }
        }
        first
    }

    /// The weight of them all. Hands `found` that of the ways in which a unit is a champion, for
    /// each of both.
    fn weigh(&self, mut found: impl FnMut(usize, Champion, f64)) -> f64 {
        let first = self.first();
        // For each mask, the weight of the other champions and the units left over, when the first
        // stand there.
        let mut rest = vec![0.0; first.len()];
        let mut total = 0.0;
        for mask in self.masks(self.order.len()) {
            rest[mask] = self.free(mask).map(|u| self.spare[u]).product();
            total += rest[mask] * first[mask];
        }
        if total == 0.0 {
            return total;
        }
        for (n, &next) in self.order.iter().enumerate().rev() {
            for mask in self.masks(n + 1) {
                rest[mask] *= self.stars_fit(n + 1, mask);
            }
            for mask in self.masks(n) {
                for u in self.free(mask) {
                    let weight = self.looks[u].likely[next] * rest[mask | 1 << u];
                    rest[mask] += weight;
                    found(u, next, weight * first[mask]);
                }
            }
        }
        total
    }
}

/// The weight of each champion for each unit without a name, over the sets found.
pub struct Tally {
    facts: &'static Facts,
    looks: Vec<Look>,
    /// The champions with a name already.
    named: Vec<Champion>,
    /// How many more stars the list counts than theirs, if that's known.
    stars_left: Option<i16>,
    weights: Vec<Vec<f64>>,
    total: f64,
    /// The fewest emblems any of them takes; `None` before one is found.
    pub emblems: Option<u8>,
    work: usize,
}

impl Tally {
    pub fn new(
        facts: &'static Facts,
        unknown: &[&Member],
        named: Vec<Champion>,
        stars_left: Option<i16>,
    ) -> Self {
        Self {
            facts,
            looks: unknown.iter().map(|unit| Look::of(facts, unit)).collect(),
            named,
            stars_left,
            weights: vec![vec![0.0; facts.champions.len()]; unknown.len()],
            total: 0.0,
            emblems: None,
            work: 0,
        }
    }

    /// Adds every way to give the champions of a set that takes so many emblems to the units. False
    /// once that has been too much work.
    pub fn add(&mut self, set: &Set, emblems: u8) -> bool {
        let counts_stars = |c: &Champion| self.facts.counts_stars(*c);
        let (mut order, others): (Vec<_>, Vec<_>) = set.new.iter().copied().partition(counts_stars);
        let starred = order.len();
        order.extend(others);
        self.work += (self.looks.len() << self.looks.len()) * (order.len() + 1);
        let spare = self.looks.iter().map(|look| {
            let copy = set.new.iter().chain(&self.named).map(|&c| look.likely[c]);
            SPARE.exp() * copy.fold(look.summon, f64::max)
        });
        let ways = Ways {
            looks: &self.looks,
            order,
            starred,
            stars_left: self.stars_left,
            spare: spare.collect(),
        };
        let price = set.price.exp();
        let weight = price * ways.weigh(|u, c, weight| self.weights[u][c] += price * weight);
        self.total += weight;
        if weight > 0.0 {
            let emblems = emblems + u8::from(ways.stars_take_an_emblem());
            self.emblems = Some(self.emblems.map_or(emblems, |fewest| fewest.min(emblems)));
        }
        self.work <= MOST_WORK
    }

    /// What it comes to for each unit.
    pub fn answers(&self) -> impl Iterator<Item = Answer> {
        let each = self.weights.iter().zip(&self.looks);
        each.map(|(weights, look)| Answer {
            guess: self.likeliest(weights),
            candidates: self.candidates(weights, look),
        })
    }

    fn likeliest(&self, weights: &[f64]) -> Option<Guess> {
        let best = weights.iter().zip(&self.facts.champions);
        let (weight, champion) = best.max_by(|a, b| a.0.total_cmp(b.0))?;
        (*weight > 0.0).then(|| Guess {
            unit_id: &champion.id,
            sure: weight / self.total,
        })
    }

    /// Who the list doesn't rule out: the weights with the unit's looks taken out again.
    fn candidates(&self, weights: &[f64], look: &Look) -> Vec<&'static str> {
        let listed = weights.iter().zip(&look.likely).map(|(w, l)| w / l);
        let listed: Vec<f64> = listed.collect();
        let most = listed.iter().copied().fold(0.0, f64::max);
        let champions = self.facts.champions.iter().zip(listed);
        let may_be = champions.filter(|(_, weight)| *weight > most * LEAST_ODDS);
        may_be.map(|(c, _)| c.id.as_str()).collect()
    }
}
