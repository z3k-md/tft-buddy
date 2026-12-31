//! How much of the weight of the sets found is each champion's, for each unit without a name.

use super::facts::{Champion, Facts};
use super::search::{EMBLEM, Set};
use super::{Guess, Member};

/// The odds of a unit that's a second copy or no champion, against none: a natural logarithm.
const SPARE: f64 = -4.0;
/// What a picture says for a champion: this for each cosine it's nearer than [`NEUTRAL`], where it
/// says nothing.
const NEAR_WEIGHT: f64 = 12.0;
const NEUTRAL: f32 = 0.4;
/// The odds of a champion against a unit's likeliest one below which it's ruled out, and what's left
/// of its weight when an earlier list did that.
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
        if let Some(left) = unit.left {
            for (says, champion) in likely.iter_mut().zip(&facts.champions) {
                if !left.contains(&champion.id.as_str()) {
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

/// The weight of each champion for each unit without a name, over the sets found.
pub struct Tally {
    facts: &'static Facts,
    looks: Vec<Look>,
    /// The champions with a name already.
    named: Vec<Champion>,
    /// How many more stars the list counts than theirs, if that's known.
    stars_left: Option<i16>,
    weights: Vec<Vec<f64>>,
    pub total: f64,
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
            work: 0,
        }
    }

    /// Adds every way to give the set's champions to the units: each champion a unit, and a unit
    /// left over is a second copy of one, or none. False once that has been too much work.
    pub fn add(&mut self, set: &Set) -> bool {
        let looks = &self.looks;
        // Those whose stars count first: once they have their units, the stars must be the list's.
        let counts_stars = |c: &Champion| self.facts.counts_stars(*c);
        let (mut order, others): (Vec<_>, Vec<_>) = set.new.iter().copied().partition(counts_stars);
        let starred = order.len();
        order.extend(others);
        let spare: Vec<f64> = looks
            .iter()
            .map(|look| {
                let copy = set.new.iter().chain(&self.named).map(|&c| look.likely[c]);
                SPARE.exp() * copy.fold(look.summon, f64::max)
            })
            .collect();

        // Units are bits of a mask. The champions take theirs in order, so a mask of so many units
        // is where the first so many champions stand.
        let masks = 1usize << looks.len();
        let with = |champions: usize| {
            (0..masks).filter(move |mask| mask.count_ones() as usize == champions)
        };
        let free = |mask: usize| (0..looks.len()).filter(move |u| mask >> u & 1 == 0);
        self.work += masks * looks.len() * (order.len() + 1);

        // The weight of the first champions standing there.
        let mut first = vec![0.0; masks];
        first[0] = 1.0;
        for n in 0..=order.len() {
            for mask in with(n) {
                if n == starred {
                    first[mask] *= self.stars_fit(mask);
                }
                let Some(&next) = order.get(n) else { continue };
                for u in free(mask) {
                    first[mask | 1 << u] += first[mask] * looks[u].likely[next];
                }
            }
        }
        // And of the rest, given that they do.
        let mut rest = vec![0.0; masks];
        let mut total = 0.0;
        for mask in with(order.len()) {
            rest[mask] = free(mask).map(|u| spare[u]).product();
            total += rest[mask] * first[mask];
        }
        if total > 0.0 {
            let price = set.price.exp();
            self.total += price * total;
            for (n, &next) in order.iter().enumerate().rev() {
                if n + 1 == starred {
                    for mask in with(starred) {
                        rest[mask] *= self.stars_fit(mask);
                    }
                }
                for mask in with(n) {
                    for u in free(mask) {
                        let weight = looks[u].likely[next] * rest[mask | 1 << u];
                        rest[mask] += weight;
                        self.weights[u][next] += price * weight * first[mask];
                    }
                }
            }
        }
        self.work <= MOST_WORK
    }

    /// The odds that the units of a mask have the stars the list counts: those it has besides may be
    /// an emblem's.
    fn stars_fit(&self, mask: usize) -> f64 {
        let on = (0..self.looks.len()).filter(|u| mask >> u & 1 == 1);
        let stars = on.map(|u| self.looks[u].star).sum::<Option<u8>>();
        let Some((left, stars)) = self.stars_left.zip(stars) else {
            return 1.0;
        };
        match left - i16::from(stars) {
            0 => 1.0,
            1..=3 => EMBLEM.exp(),
            _ => 0.0,
        }
    }

    /// Each unit's likeliest champion, and those the list alone leaves it.
    pub fn answers(&self) -> Vec<(Option<Guess>, Vec<&'static str>)> {
        let each = self.weights.iter().zip(&self.looks);
        each.map(|(weights, look)| (self.likeliest(weights), self.left(weights, look)))
            .collect()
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
    fn left(&self, weights: &[f64], look: &Look) -> Vec<&'static str> {
        let listed = weights.iter().zip(&look.likely).map(|(w, l)| w / l);
        let listed: Vec<f64> = listed.collect();
        let most = listed.iter().copied().fold(0.0, f64::max);
        let champions = self.facts.champions.iter().zip(listed);
        let may_be = champions.filter(|(_, weight)| *weight > most * RULED_OUT);
        may_be.map(|(c, _)| c.id.as_str()).collect()
    }
}
