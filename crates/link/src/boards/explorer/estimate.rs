//! What the boards with some terms should average beyond their comps' part: what the terms do on
//! their own, then what each two of them do together, then what these very boards did.
//!
//! Each is moved towards the one before by as many boards as it takes for a thin set not to look
//! good by luck, measured on halves of the ranked boards held against each other.

use super::score::Sum;

/// How many boards of the estimate before each is weighed against. Champions and traits change each
/// other a lot, items hardly.
const ALONE: f64 = 100.0;
const PAIR: f64 = 110.0;
const ITEM_PAIR: f64 = 1300.0;
const MORE: f64 = 550.0;
const MORE_ITEM: f64 = 1600.0;
/// Some of a set's boards against all of them.
pub(super) const PART: f64 = 60.0;
/// How much of the pairs still counts with so many champions and traits: they overlap.
const SHARE: [f64; 7] = [1.0, 1.0, 1.0, 0.69, 0.37, 0.3, 0.3];

/// `value`, seen on `n` boards, moved towards `prior` as if that were seen on `by`.
pub(super) fn pulled(value: f64, prior: f64, n: f64, by: f64) -> f64 {
    prior + (value - prior) * n / (n + by)
}

/// How far a term, or two together, moves a placement, and whether it's an item that does.
#[derive(Debug, Clone, Copy)]
pub(super) struct Effect {
    does: f64,
    item: bool,
}

impl Effect {
    pub fn alone(on: Sum, item: bool) -> Self {
        let does = on.own / (f64::from(on.n) + ALONE);
        Self { does, item }
    }

    /// What two terms do on the boards with `both`, beyond what each does alone.
    pub fn together(both: Sum, a: Self, b: Self, item: bool) -> Self {
        let n = f64::from(both.n);
        let by = if item { ITEM_PAIR } else { PAIR };
        let does = if both.n == 0 {
            0.0
        } else {
            (both.own / n - a.does - b.does) * n / (n + by)
        };
        Self { does, item }
    }
}

/// The effects of some terms, added up.
#[derive(Default)]
pub(super) struct Estimate {
    terms: usize,
    alone: f64,
    pairs: f64,
    item_pairs: f64,
    champions: usize,
    has_item: bool,
}

impl Estimate {
    pub fn add(&mut self, Effect { does, item }: Effect) {
        self.terms += 1;
        self.alone += does;
        self.champions += usize::from(!item);
        self.has_item |= item;
    }

    pub fn add_pair(&mut self, Effect { does, item }: Effect) {
        if item {
            self.item_pairs += does;
        } else {
            self.pairs += does;
        }
    }

    /// For the boards `on` which there are all of the terms; one or two say it all by themselves.
    pub fn of(&self, on: Sum) -> f64 {
        let share = SHARE[self.champions.min(SHARE.len() - 1)];
        let guess = self.alone + share * self.pairs + self.item_pairs;
        if self.terms < 3 || on.n == 0 {
            return guess;
        }
        let n = f64::from(on.n);
        let by = if self.has_item { MORE_ITEM } else { MORE };
        pulled(on.own / n, guess, n, by)
    }
}
