//! Sets of boards and what they average.
//!
//! A set's average is its comps' part as it is ([`super::index`]), and an estimate of the rest: what
//! its terms do on their own, then what each two of them do together, then what these very boards
//! did. Each is moved towards the one before by as many boards as it takes for a thin set not to
//! look good by luck, measured on halves of the ranked boards held against each other.

use std::collections::HashMap;
use std::sync::{Arc, OnceLock};

use super::super::Boards;
use super::super::numbers::{BoardNo, ItemNo, UnitNo};
use super::index::{Baseline, Step, Thing};
use super::levels::Levels;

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
/// Sets kept to answer the next question faster, and the boards in all of them: four bytes each.
const KEPT: usize = 600;
const KEPT_BOARDS: usize = 15_000_000;

/// A term as a set of boards.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(super) enum Atom {
    Unit(Starred),
    /// So many of it.
    Item(ItemNo, u8),
    /// So many of it on this champion.
    Held(UnitNo, ItemNo, u8),
    Step(Step),
    /// Any of what the components make.
    Made(Vec<ItemNo>),
    /// Any of these.
    Any(Vec<Self>),
    /// Without it.
    Not(Box<Self>),
    /// Nothing the ranked boards have.
    Unknown,
}

/// A champion at a star or better, or whose best copy is at just that star. Three is four too.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(super) struct Starred {
    pub unit: UnitNo,
    pub star: u8,
    pub exact: bool,
}

impl Atom {
    /// Whether every board with this has `other`, so that asking for that too says nothing more. A
    /// champion and what it holds count apart, as in a search.
    pub fn implies(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Any(any), _) => any.iter().all(|a| a.implies(other)),
            (_, Self::Any(any)) => any.iter().any(|b| self.implies(b)),
            (Self::Not(a), Self::Not(b)) => b.implies(a),
            (Self::Unit(a), Self::Unit(b)) => {
                a.unit == b.unit && (1..=3).all(|star| !a.fits(star) || b.fits(star))
            }
            (Self::Item(a, n) | Self::Held(_, a, n), Self::Item(b, m)) => a == b && n >= m,
            (Self::Held(u, a, n), Self::Held(v, b, m)) => u == v && a == b && n >= m,
            _ => self == other,
        }
    }
}

impl Starred {
    /// At any star.
    pub fn is_any(self) -> bool {
        self.star <= 1 && !self.exact
    }

    pub fn fits(self, star: u8) -> bool {
        if self.exact {
            star.min(3) == self.star
        } else {
            star >= self.star
        }
    }
}

/// How many boards, and their two parts added up.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Sum {
    pub n: u32,
    pub comp: f64,
    pub own: f64,
}

impl Sum {
    pub fn add(&mut self, comp: f64, own: f64) {
        self.n += 1;
        self.comp += comp;
        self.own += own;
    }
}

/// Some of the boards, a bit for each: the fast way to ask about many of them.
#[derive(Debug, Clone)]
pub(super) struct Mask(Vec<u64>);

impl Mask {
    /// None of `n` boards.
    pub fn new(n: usize) -> Self {
        Self(vec![0; n.div_ceil(64)])
    }

    pub fn insert(&mut self, b: BoardNo) {
        self.0[b.0 as usize / 64] |= 1 << (b.0 % 64);
    }

    pub fn has(&self, b: BoardNo) -> bool {
        self.0[b.0 as usize / 64] & (1 << (b.0 % 64)) != 0
    }

    /// The boards in this and `other`, lowest first.
    pub fn and(&self, other: &Self) -> impl Iterator<Item = BoardNo> {
        let words = (0u32..).zip(self.0.iter().zip(&other.0));
        words.flat_map(|(at, (a, b))| {
            let mut left = a & b;
            std::iter::from_fn(move || {
                let bit = (left != 0).then(|| left.trailing_zeros())?;
                left &= left - 1;
                Some(BoardNo(at * 64 + bit))
            })
        })
    }
}

/// The boards with all of some terms that ended at some levels, counted.
#[derive(Debug)]
pub(super) struct Set {
    pub levels: Levels,
    /// What boards at those levels start from.
    pub from: Arc<Baseline>,
    pub atoms: Vec<Atom>,
    pub boards: Vec<BoardNo>,
    /// The same boards, once that's asked.
    mask: OnceLock<Mask>,
    pub sum: Sum,
    /// By code, the boards here that have it too.
    pub with: Arc<[Sum]>,
    /// The same of each of its terms alone.
    each: Vec<Alone>,
    /// What each two of the terms do together: the second with the first, the third with the first
    /// and the second, and so on.
    pairs: Vec<f64>,
    /// The part of `average` that isn't the comps'.
    pub rest: f64,
    /// `None` without boards.
    pub average: Option<f64>,
    /// By item, who holds it most, once that's asked.
    pub holders: OnceLock<Vec<Option<UnitNo>>>,
}

/// One of a set's terms by itself: what it does, and by code the boards with it that have more.
#[derive(Debug, Clone)]
struct Alone {
    does: f64,
    with: Arc<[Sum]>,
}

/// Sets counted before, and when each was last asked for.
#[derive(Debug, Default)]
pub(super) struct Kept {
    sets: HashMap<(Levels, Vec<Atom>), (Arc<Set>, u64)>,
    asks: u64,
}

impl Kept {
    fn get(&mut self, asked: &(Levels, Vec<Atom>)) -> Option<Arc<Set>> {
        self.asks += 1;
        let (set, last) = self.sets.get_mut(asked)?;
        *last = self.asks;
        Some(set.clone())
    }

    #[cfg(test)]
    pub(super) fn len(&self) -> usize {
        self.sets.len()
    }

    /// Those not asked for the longest make room. The sets of every board stay: all else is
    /// measured against them.
    fn insert(&mut self, asked: (Levels, Vec<Atom>), set: &Arc<Set>) {
        self.asks += 1;
        self.sets.insert(asked, (set.clone(), self.asks));
        let mut boards: usize = self.sets.values().map(|(set, _)| set.len()).sum();
        while self.sets.len() > KEPT || boards > KEPT_BOARDS {
            let some = self.sets.iter().filter(|((_, atoms), _)| !atoms.is_empty());
            let Some(oldest) = some.min_by_key(|(_, (_, last))| *last) else {
                return;
            };
            let oldest = oldest.0.clone();
            boards -= self.sets.remove(&oldest).map_or(0, |(set, _)| set.len());
        }
    }
}

impl Set {
    /// As some of all the `n` boards.
    pub fn mask(&self, n: usize) -> &Mask {
        self.mask.get_or_init(|| {
            let mut mask = Mask::new(n);
            self.boards.iter().for_each(|&b| mask.insert(b));
            mask
        })
    }

    pub fn len(&self) -> usize {
        self.boards.len()
    }

    /// Whether they're enough of the `n` boards for a [`Mask`] to be faster than going through them.
    pub fn is_many(&self, n: usize) -> bool {
        self.len() > n / 32
    }
}

/// `value`, seen on `n` boards, moved towards `prior` as if that were seen on `by`.
pub(super) fn pulled(value: f64, prior: f64, n: f64, by: f64) -> f64 {
    prior + (value - prior) * n / (n + by)
}

/// An estimate added up from many parts can end up better than first.
fn placement(estimate: f64) -> f64 {
    estimate.clamp(1.0, 8.0)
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

/// What two terms do together beyond what each does alone.
fn together(both: Sum, a: f64, b: f64, item: bool) -> f64 {
    if both.n == 0 {
        return 0.0;
    }
    let n = f64::from(both.n);
    let by = if item { ITEM_PAIR } else { PAIR };
    (both.own / n - a - b) * n / (n + by)
}

/// The estimate of a set's own part, from what `terms` things do alone, in pairs, and in pairs with
/// an item, each added up.
#[derive(Default)]
struct Parts {
    terms: usize,
    alone: f64,
    pairs: f64,
    item_pairs: f64,
    /// How many of them are no item.
    champions: usize,
    has_item: bool,
}

impl Parts {
    fn add(&mut self, does: f64, item: bool) {
        self.terms += 1;
        self.alone += does;
        self.champions += usize::from(!item);
        self.has_item |= item;
    }

    fn add_pair(&mut self, does: f64, item: bool) {
        if item {
            self.item_pairs += does;
        } else {
            self.pairs += does;
        }
    }

    fn estimate(&self, on: Sum) -> f64 {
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
        let asked = (levels, atoms);
        if let Some(set) = self.lock_kept().get(&asked) {
            return set.clone();
        }
        let set = Arc::new(self.count(levels, asked.1.clone()));
        self.lock_kept().insert(asked, &set);
        set
    }

    fn lock_kept(&self) -> std::sync::MutexGuard<'_, Kept> {
        let kept = self.explorer.kept.lock();
        // It only ever holds whole sets.
        kept.unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn count(&self, levels: Levels, atoms: Vec<Atom>) -> Set {
        let index = &self.explorer;
        // Held until this is done: they may not be kept as long.
        let terms: Vec<Arc<Set>> = match &atoms[..] {
            [] | [_] => vec![],
            atoms => atoms
                .iter()
                .map(|a| self.set(levels, std::slice::from_ref(a)))
                .collect(),
        };
        let mut set = Set {
            levels,
            from: index.baseline(levels),
            boards: match &terms[..] {
                [] => self.with_one(levels, atoms.first()),
                terms => common(self.len(), terms.iter().map(Arc::as_ref).collect()),
            },
            mask: OnceLock::new(),
            sum: Sum::default(),
            with: Arc::default(),
            each: Vec::new(),
            pairs: Vec::new(),
            rest: 0.0,
            average: None,
            holders: OnceLock::new(),
            atoms,
        };
        // It started as the smallest of the terms' sets, and is kept.
        set.boards.shrink_to_fit();
        let mut with = vec![Sum::default(); index.codes()];
        for &b in &set.boards {
            let (comp, own) = index.parts(&set.from, b);
            set.sum.add(comp, own);
            for &code in index.things_on(b) {
                with[usize::from(code)].add(comp, own);
            }
        }
        set.with = with.into();
        let n = set.len() as f64;
        match &terms[..] {
            [] if set.atoms.is_empty() => {
                set.average = Some(set.from.average);
                return set;
            }
            [] => set.each.push(Alone {
                does: set.sum.own / (n + ALONE),
                with: set.with.clone(),
            }),
            terms => {
                for (at, a) in terms.iter().enumerate() {
                    set.each.extend(a.each.iter().cloned());
                    set.pairs
                        .extend(terms[..at].iter().map(|b| self.pair(a, b)));
                }
            }
        }
        set.rest = self.parts(&set, |_| true).estimate(set.sum);
        set.average = (n > 0.0).then(|| placement(set.sum.comp / n + set.rest));
        set
    }

    /// What the set's terms do, only those that `count`.
    fn parts(&self, set: &Set, count: impl Fn(&Atom) -> bool) -> Parts {
        let mut parts = Parts::default();
        let mut pairs = set.pairs.iter();
        for (at, a) in set.atoms.iter().enumerate() {
            let counts = count(a);
            if counts {
                parts.add(set.each[at].does, self.is_item(a));
            }
            for (b, does) in set.atoms[..at].iter().zip(&mut pairs) {
                if counts && count(b) {
                    parts.add_pair(*does, self.with_item(a, b));
                }
            }
        }
        parts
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

    fn has(&self, b: BoardNo, atom: &Atom) -> bool {
        if let Atom::Unit(asked) = atom {
            let there = self.explorer.with[usize::from(asked.unit.0)].has(b);
            if !there || asked.is_any() {
                return there;
            }
        }
        if let Some(code) = self.code_of(atom) {
            return self.explorer.things_on(b).contains(&code);
        }
        let times = |items: &[ItemNo], item: ItemNo| items.iter().filter(|i| **i == item).count();
        match *atom {
            Atom::Unit(asked) => {
                let best = self.best_star(b, asked.unit);
                best.is_some_and(|star| asked.fits(star))
            }
            Atom::Item(item, n) => times(self.items_of(b), item) >= usize::from(n),
            Atom::Held(unit, item, n) => {
                let mut copies = self.copies_of(b).filter(|c| c.unit == unit);
                copies.any(|c| times(c.items, item) >= usize::from(n))
            }
            Atom::Made(ref items) => self.items_of(b).iter().any(|i| items.contains(i)),
            Atom::Any(ref any) => any.iter().any(|atom| self.has(b, atom)),
            Atom::Not(ref atom) => !self.has(b, atom),
            Atom::Step(_) | Atom::Unknown => false,
        }
    }

    /// The code of what every set counts anyway.
    fn code_of(&self, atom: &Atom) -> Option<u16> {
        let index = &self.explorer;
        index.code(match *atom {
            Atom::Unit(Starred { unit, star, exact })
                if !exact && star == index.unit_info(unit).usual_star() =>
            {
                Thing::Unit(unit)
            }
            Atom::Item(item, 1) => Thing::Item(item),
            Atom::Step(step) => Thing::Step(step),
            _ => return None,
        })
    }

    /// An emblem counts with the traits: it moves placement as they do.
    fn is_item(&self, atom: &Atom) -> bool {
        match atom {
            Atom::Item(item, _) | Atom::Held(_, item, _) => self.about(*item).completed,
            Atom::Made(_) => true,
            Atom::Any(any) => any.iter().all(|a| self.is_item(a)),
            Atom::Not(atom) => self.is_item(atom),
            _ => false,
        }
    }

    /// Whether two terms change each other as little as an item changes a board. A champion and what
    /// it holds go together as two champions do.
    fn with_item(&self, a: &Atom, b: &Atom) -> bool {
        let holds = |a: &Atom, b: &Atom| matches!((a, b), (Atom::Held(by, ..), Atom::Unit(u)) if *by == u.unit);
        (self.is_item(a) || self.is_item(b)) && !holds(a, b) && !holds(b, a)
    }

    /// What the terms of two sets, of one each, do together.
    fn pair(&self, a: &Set, b: &Set) -> f64 {
        let (first, second) = (&a.atoms[0], &b.atoms[0]);
        let both = match (self.code_of(first), self.code_of(second)) {
            (_, Some(code)) => a.with[usize::from(code)],
            (Some(code), None) => b.with[usize::from(code)],
            (None, None) => {
                let n = self.len();
                let mut sum = Sum::default();
                let mut add = |on| {
                    let (comp, own) = self.explorer.parts(&a.from, on);
                    sum.add(comp, own);
                };
                if a.is_many(n) && b.is_many(n) {
                    a.mask(n).and(b.mask(n)).for_each(add);
                } else {
                    common(n, vec![a, b]).into_iter().for_each(&mut add);
                }
                sum
            }
        };
        together(
            both,
            a.each[0].does,
            b.each[0].does,
            self.with_item(first, second),
        )
    }

    /// The average once this is added to the set's terms too, and over how many boards.
    pub(super) fn added(&self, set: &Set, thing: Thing) -> (Option<f64>, u32) {
        let Some(code) = self.explorer.code(thing) else {
            return (None, 0);
        };
        let code = usize::from(code);
        let on = set.with[code];
        if on.n == 0 {
            return (None, 0);
        }
        let each = set.each.iter().map(|one| one.with[code]);
        let every = self.every(set.levels).with[code];
        let thing = match thing {
            Thing::Unit(unit) => Atom::Unit(Starred {
                unit,
                star: self.explorer.unit_info(unit).usual_star(),
                exact: false,
            }),
            Thing::Item(item) => Atom::Item(item, 1),
            Thing::Step(step) => Atom::Step(step),
        };
        let average = self.with_more(set, |_| true, &thing, on, every, each);
        (Some(average), on.n)
    }

    /// The average of the set's boards `on` which there is `more` too, beside those of its terms that
    /// `count`: from all the boards there that have it, `every`, and those of `each` of the terms.
    pub(super) fn with_more(
        &self,
        set: &Set,
        count: impl Fn(&Atom) -> bool,
        more: &Atom,
        on: Sum,
        every: Sum,
        each: impl Iterator<Item = Sum>,
    ) -> f64 {
        let alone = every.own / (f64::from(every.n) + ALONE);
        let mut parts = self.parts(set, &count);
        for ((atom, one), both) in set.atoms.iter().zip(&set.each).zip(each) {
            if count(atom) {
                let with_item = self.with_item(atom, more);
                parts.add_pair(together(both, one.does, alone, with_item), with_item);
            }
        }
        parts.add(alone, self.is_item(more));
        placement(on.comp / f64::from(on.n) + parts.estimate(on))
    }

    /// The average of some of a set's boards, measured against the whole set as it was counted, so
    /// that its parts add up to it.
    pub(super) fn some_of(&self, set: &Set, on: Sum) -> Option<f64> {
        let n = f64::from(on.n);
        (on.n > 0).then(|| {
            let against = on.own / n - set.sum.own / set.len() as f64;
            placement(on.comp / n + set.rest + against * n / (n + PART))
        })
    }
}
