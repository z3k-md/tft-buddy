//! Sets of boards and what they average: their comps' part as it is ([`super::score`]), and an
//! estimate of the rest ([`super::estimate`]).

use std::sync::{Arc, OnceLock};

use super::super::Boards;
use super::super::numbers::{BoardNo, UnitNo};
use super::atom::Atom;
use super::estimate::{Effect, Estimate, PART};
use super::index::Thing;
use super::levels::Levels;
use super::mask::Mask;
use super::score::{Baseline, Score, Sum};
use super::{MIN_BOARDS, rounded};

/// The boards with all of some terms that ended at some levels, counted.
#[derive(Debug)]
pub(super) struct Set {
    pub levels: Levels,
    /// What boards at those levels start from.
    from: Arc<Baseline>,
    pub atoms: Vec<Atom>,
    /// Lowest first.
    pub boards: Vec<BoardNo>,
    /// The same boards, once that's asked.
    mask: OnceLock<Mask>,
    pub sum: Sum,
    /// By code, the boards here that have it too.
    pub with: Arc<[Sum]>,
    each: Vec<Alone>,
    /// What each two of the terms do together: the second with the first, the third with the first
    /// and the second, and so on.
    pairs: Vec<Effect>,
    /// By item, who holds it most, once that's asked.
    pub holders: OnceLock<Vec<Option<UnitNo>>>,
}

/// One of a set's terms by itself, and by code the boards with it that have more.
#[derive(Debug, Clone)]
struct Alone {
    does: Effect,
    with: Arc<[Sum]>,
}

/// The boards with one thing more: of a set, of all that ended at its levels, and of those with each
/// of its terms alone.
pub(super) struct More<I> {
    pub here: Sum,
    pub every: Sum,
    pub each: I,
}

#[derive(Clone, Copy)]
pub(super) struct Added {
    pub average: f64,
    pub boards: u32,
}

/// An estimate added up from many parts can end up better than first.
fn placement(estimate: f64) -> f64 {
    estimate.clamp(1.0, 8.0)
}

impl Set {
    /// In bytes, all but what's only worked out once asked. What its terms' own sets have counts here
    /// too, as it may outlast them.
    pub fn size(&self) -> usize {
        let counts = match &self.each[..] {
            // The set's own.
            [_] => 1,
            each => 1 + each.len(),
        };
        size_of_val(&self.boards[..]) + counts * size_of_val(&self.with[..])
    }

    pub fn len(&self) -> usize {
        self.boards.len()
    }

    /// As some of all the `n` boards.
    pub fn mask(&self, n: usize) -> &Mask {
        self.mask.get_or_init(|| {
            let mut mask = Mask::new(n);
            self.boards.iter().for_each(|&b| mask.insert(b));
            mask
        })
    }

    /// Whether they're enough of the `n` boards for a [`Mask`] to be faster than going through them.
    pub fn is_many(&self, n: usize) -> bool {
        self.len() > n / 32
    }

    /// `None` without boards.
    pub fn average(&self) -> Option<f64> {
        if self.atoms.is_empty() {
            return Some(self.from.average);
        }
        let n = f64::from(self.sum.n);
        (self.sum.n > 0).then(|| placement(self.sum.comp / n + self.rest()))
    }

    /// `None` on too few boards to say.
    pub fn shown_average(&self) -> Option<f64> {
        self.average()
            .filter(|_| self.sum.n >= MIN_BOARDS)
            .map(rounded)
    }

    /// The part of the average that isn't the comps'.
    pub fn rest(&self) -> f64 {
        self.estimate(|_| true).of(self.sum)
    }

    /// Of only those of its terms that `count`.
    fn estimate(&self, count: impl Fn(&Atom) -> bool) -> Estimate {
        let mut estimate = Estimate::default();
        let mut pairs = self.pairs.iter();
        for (at, (a, alone)) in self.atoms.iter().zip(&self.each).enumerate() {
            let counts = count(a);
            if counts {
                estimate.add(alone.does);
            }
            for (b, does) in self.atoms[..at].iter().zip(&mut pairs) {
                if counts && count(b) {
                    estimate.add_pair(*does);
                }
            }
        }
        estimate
    }

    /// The average of some of its boards, measured against all of them as they were counted, so that
    /// the parts of a set add up to it.
    pub fn average_of(&self, some: Sum) -> f64 {
        let n = f64::from(some.n);
        let against = some.own / n - self.sum.own / f64::from(self.sum.n);
        placement(some.comp / n + self.rest() + against * n / (n + PART))
    }
}

/// The boards in all of some sets, lowest first, of `n` in all.
fn common(n: usize, mut sets: Vec<&Set>) -> Vec<BoardNo> {
    sets.sort_by_key(|s| s.len());
    let mut on = sets[0].boards.clone();
    for set in &sets[1..] {
        if set.is_many(n) {
            let mask = set.mask(n);
            on.retain(|&b| mask.has(b));
            continue;
        }
        let mut others = set.boards.iter().peekable();
        on.retain(|b| {
            while others.next_if(|o| o.0 < b.0).is_some() {}
            others.peek() == Some(&b)
        });
    }
    on
}

impl Boards {
    /// Every board that ended there.
    pub(super) fn every(&self, levels: Levels) -> Arc<Set> {
        self.set(levels, &[])
    }

    /// The boards with all of `atoms` that ended there.
    pub(super) fn set(&self, levels: Levels, atoms: &[Atom]) -> Arc<Set> {
        let mut atoms = atoms.to_vec();
        atoms.sort_unstable();
        atoms.dedup();
        let sets = &self.explorer.sets;
        sets.get((levels, atoms), |(levels, atoms)| {
            self.count(*levels, atoms)
        })
    }

    fn count(&self, levels: Levels, atoms: &[Atom]) -> Set {
        let index = &self.explorer;
        let from = index.scores.baseline(levels);
        // Of several terms, each one's own set. Held until this is done: they may not be kept as long.
        let terms: Vec<Arc<Set>> = match atoms {
            [] | [_] => vec![],
            atoms => {
                let alone = |atom| self.set(levels, std::slice::from_ref(atom));
                atoms.iter().map(alone).collect()
            }
        };
        let mut boards = match &terms[..] {
            [] => self.with_one(levels, atoms.first()),
            terms => common(self.len(), terms.iter().map(Arc::as_ref).collect()),
        };
        // It started as the smallest of the terms' sets, and is kept.
        boards.shrink_to_fit();
        let mut sum = Sum::default();
        let mut with = vec![Sum::default(); index.codes()];
        for &b in &boards {
            let score = index.scores.of(&from, b);
            sum.add(score);
            for &code in index.on.of(b) {
                with[usize::from(code)].add(score);
            }
        }
        let with: Arc<[Sum]> = with.into();
        let each = match atoms {
            [atom] => vec![Alone {
                does: Effect::alone(sum, self.is_item(atom)),
                with: with.clone(),
            }],
            _ => terms.iter().flat_map(|t| t.each.iter().cloned()).collect(),
        };
        let pairs = terms.iter().enumerate().flat_map(|(at, a)| {
            let before = terms[..at].iter();
            before.map(|b| self.pair(a, b))
        });
        Set {
            pairs: pairs.collect(),
            levels,
            from,
            atoms: atoms.to_vec(),
            boards,
            mask: OnceLock::new(),
            sum,
            with,
            each,
            holders: OnceLock::new(),
        }
    }

    /// The boards with `atom`, or every one, that ended there, lowest first.
    fn with_one(&self, levels: Levels, atom: Option<&Atom>) -> Vec<BoardNo> {
        let there = |b: &BoardNo| levels.has(self.level(*b));
        match atom {
            None => self.all().filter(there).collect(),
            Some(atom) if levels == Levels::default() => {
                self.all().filter(|&b| self.has(b, atom)).collect()
            }
            Some(atom) => {
                let anywhere = self.set(Levels::default(), std::slice::from_ref(atom));
                anywhere.boards.iter().copied().filter(there).collect()
            }
        }
    }

    /// What the terms of two sets, of one each, do together.
    fn pair(&self, a: &Set, b: &Set) -> Effect {
        let (first, second) = (&a.atoms[0], &b.atoms[0]);
        let both = match (self.code_of(first), self.code_of(second)) {
            (_, Some(code)) => a.with[usize::from(code)],
            (Some(code), None) => b.with[usize::from(code)],
            (None, None) => {
                let n = self.len();
                let mut sum = Sum::default();
                let mut add = |on| sum.add(self.explorer.scores.of(&a.from, on));
                if a.is_many(n) && b.is_many(n) {
                    a.mask(n).and(b.mask(n)).for_each(add);
                } else {
                    common(n, vec![a, b]).into_iter().for_each(&mut add);
                }
                sum
            }
        };
        let with_item = self.with_item(first, second);
        Effect::together(both, a.each[0].does, b.each[0].does, with_item)
    }

    pub(super) fn scored(&self, set: &Set) -> impl Iterator<Item = (BoardNo, Score)> {
        let boards = set.boards.iter();
        boards.map(|&b| (b, self.score(set, b)))
    }

    pub(super) fn score(&self, set: &Set, b: BoardNo) -> Score {
        self.explorer.scores.of(&set.from, b)
    }

    /// The set once this is added to its terms too; `None` when no board has it.
    pub(super) fn added(&self, set: &Set, thing: Thing) -> Option<Added> {
        let code = usize::from(self.explorer.code(thing)?);
        let here = set.with[code];
        if here.n == 0 {
            return None;
        }
        let more = More {
            here,
            every: self.every(set.levels).with[code],
            each: set.each.iter().map(|one| one.with[code]),
        };
        Some(Added {
            average: self.with_more(set, &self.atom_of(thing), more, |_| true),
            boards: here.n,
        })
    }

    /// The average of the set's boards with `thing` too, beside those of its terms that `count`.
    pub(super) fn with_more(
        &self,
        set: &Set,
        thing: &Atom,
        more: More<impl Iterator<Item = Sum>>,
        count: impl Fn(&Atom) -> bool,
    ) -> f64 {
        let alone = Effect::alone(more.every, self.is_item(thing));
        let mut estimate = set.estimate(&count);
        for ((atom, one), both) in set.atoms.iter().zip(&set.each).zip(more.each) {
            if count(atom) {
                let with_item = self.with_item(atom, thing);
                estimate.add_pair(Effect::together(both, one.does, alone, with_item));
            }
        }
        estimate.add(alone);
        placement(more.here.comp / f64::from(more.here.n) + estimate.of(more.here))
    }
}
