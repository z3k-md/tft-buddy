//! Sets of boards and what they average.
//!
//! A set's average is its comps' part as it is ([`super::index`]), and an estimate of the rest: what
//! its terms do on their own, then what each two of them do together, then what these very boards
//! did. Each is moved towards the one before by as many boards as it takes for a thin set not to
//! look good by luck, measured on halves of the ranked boards held against each other.

use std::sync::Arc;

use super::super::Boards;
use super::super::numbers::{BoardNo, ItemNo, UnitNo};
use super::index::{Baseline, Kept, Step, Thing};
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
const KEPT: usize = 200;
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

impl Starred {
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

/// The boards with all of some terms that ended at some levels, counted.
#[derive(Debug)]
pub(super) struct Set {
    pub levels: Levels,
    /// What boards at those levels start from.
    pub from: Arc<Baseline>,
    pub atoms: Vec<Atom>,
    pub boards: Vec<BoardNo>,
    pub sum: Sum,
    /// By code, the boards here that have it too.
    pub with: Vec<Sum>,
    /// What the terms do alone, in pairs, and in pairs with an item, added up.
    alone: f64,
    pairs: f64,
    item_pairs: f64,
    /// How many of them are no item.
    champions: usize,
    has_item: bool,
    /// The part of `average` that isn't the comps'.
    pub rest: f64,
    /// `None` without boards.
    pub average: Option<f64>,
}

impl Set {
    pub fn len(&self) -> usize {
        self.boards.len()
    }
}

/// `value`, seen on `n` boards, moved towards `prior` as if that were seen on `by`.
pub(super) fn pulled(value: f64, prior: f64, n: f64, by: f64) -> f64 {
    prior + (value - prior) * n / (n + by)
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

/// The estimate of a set's own part, from what `terms` things do.
struct Parts {
    terms: usize,
    alone: f64,
    pairs: f64,
    item_pairs: f64,
    champions: usize,
    has_item: bool,
}

impl Parts {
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
        let mut all = self.lock_kept();
        let boards: usize = all.values().map(|set| set.len()).sum();
        if all.len() >= KEPT || boards >= KEPT_BOARDS {
            all.retain(|_, set| Self::keeps(set));
        }
        all.insert(asked, set.clone());
        set
    }

    /// Whether a set outlasts the rest: every other is worked out from those of a single term.
    fn keeps(set: &Set) -> bool {
        match &set.atoms[..] {
            [] => true,
            [Atom::Any(_) | Atom::Not(_)] => false,
            [_] => set.levels == Levels::default(),
            _ => false,
        }
    }

    fn lock_kept(&self) -> std::sync::MutexGuard<'_, Kept> {
        let kept = self.explorer.kept.lock();
        // It only ever holds whole sets.
        kept.unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn count(&self, levels: Levels, atoms: Vec<Atom>) -> Set {
        let index = &self.explorer;
        let boards = self.with_all(levels, &atoms);
        let mut set = Set {
            levels,
            from: index.baseline(levels),
            boards,
            sum: Sum::default(),
            with: vec![Sum::default(); index.codes()],
            alone: 0.0,
            pairs: 0.0,
            item_pairs: 0.0,
            champions: atoms.iter().filter(|a| !self.is_item(a)).count(),
            has_item: atoms.iter().any(|a| self.is_item(a)),
            rest: 0.0,
            average: None,
            atoms,
        };
        for &b in &set.boards {
            let (comp, own) = index.parts(&set.from, b);
            set.sum.add(comp, own);
            for &code in index.things_on(b) {
                set.with[usize::from(code)].add(comp, own);
            }
        }
        let n = set.len() as f64;
        match &set.atoms[..] {
            [] => {
                set.average = Some(set.from.average);
                return set;
            }
            [_] => set.alone = set.sum.own / (n + ALONE),
            atoms => {
                for (at, a) in atoms.iter().enumerate() {
                    set.alone += self.alone(levels, a);
                    for b in &atoms[..at] {
                        let pair = self.pair(levels, a, b);
                        if self.with_item(a, b) {
                            set.item_pairs += pair;
                        } else {
                            set.pairs += pair;
                        }
                    }
                }
            }
        }
        set.rest = Parts {
            terms: set.atoms.len(),
            alone: set.alone,
            pairs: set.pairs,
            item_pairs: set.item_pairs,
            champions: set.champions,
            has_item: set.has_item,
        }
        .estimate(set.sum);
        set.average = (n > 0.0).then_some(set.sum.comp / n + set.rest);
        set
    }

    /// The boards with all of `atoms` that ended there, lowest first.
    fn with_all(&self, levels: Levels, atoms: &[Atom]) -> Vec<BoardNo> {
        let there = |b: &BoardNo| levels.has(self.level(*b));
        match atoms {
            [] => self.all().filter(there).collect(),
            [atom] if levels == Levels::default() => {
                self.all().filter(|&b| self.has(b, atom)).collect()
            }
            [atom] => {
                let anywhere = self.set(Levels::default(), std::slice::from_ref(atom));
                anywhere.boards.iter().copied().filter(there).collect()
            }
            _ => {
                let mut sets: Vec<_> = atoms
                    .iter()
                    .map(|a| self.set(levels, std::slice::from_ref(a)))
                    .collect();
                sets.sort_by_key(|s| s.len());
                let mut on = sets[0].boards.clone();
                for set in &sets[1..] {
                    let mut others = set.boards.iter().peekable();
                    on.retain(|b| {
                        while others.next_if(|o| o.0 < b.0).is_some() {}
                        others.peek() == Some(&b)
                    });
                }
                on
            }
        }
    }

    fn has(&self, b: BoardNo, atom: &Atom) -> bool {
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
            Atom::Item(item, _) | Atom::Held(_, item, _) => self.kind(*item).completed,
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

    fn alone(&self, levels: Levels, atom: &Atom) -> f64 {
        match self.code_of(atom) {
            Some(code) => self.code_alone(levels, usize::from(code)),
            None => self.set(levels, std::slice::from_ref(atom)).alone,
        }
    }

    fn code_alone(&self, levels: Levels, code: usize) -> f64 {
        let on = self.every(levels).with[code];
        on.own / (f64::from(on.n) + ALONE)
    }

    fn pair(&self, levels: Levels, a: &Atom, b: &Atom) -> f64 {
        let one = |atom: &Atom| self.set(levels, std::slice::from_ref(atom));
        let both = match (self.code_of(a), self.code_of(b)) {
            (_, Some(code)) => one(a).with[usize::from(code)],
            (Some(code), None) => one(b).with[usize::from(code)],
            (None, None) => {
                let from = self.explorer.baseline(levels);
                let mut sum = Sum::default();
                for on in self.with_all(levels, &[a.clone(), b.clone()]) {
                    let (comp, own) = self.explorer.parts(&from, on);
                    sum.add(comp, own);
                }
                sum
            }
        };
        let alone = |atom| self.alone(levels, atom);
        together(both, alone(a), alone(b), self.with_item(a, b))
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
        let each = set
            .atoms
            .iter()
            .map(|atom| self.set(set.levels, std::slice::from_ref(atom)).with[code]);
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
        let average = self.with_more(set, &thing, on, every, each);
        (Some(average), on.n)
    }

    /// The average of the set's boards `on` which there is `more` too, from all the boards there
    /// that have it, `every`, and those of `each` of the set's terms.
    pub(super) fn with_more(
        &self,
        set: &Set,
        more: &Atom,
        on: Sum,
        every: Sum,
        each: impl Iterator<Item = Sum>,
    ) -> f64 {
        let item = self.is_item(more);
        let alone = every.own / (f64::from(every.n) + ALONE);
        let (mut pairs, mut item_pairs) = (set.pairs, set.item_pairs);
        for (atom, both) in set.atoms.iter().zip(each) {
            let with_item = self.with_item(atom, more);
            let pair = together(both, self.alone(set.levels, atom), alone, with_item);
            if with_item {
                item_pairs += pair;
            } else {
                pairs += pair;
            }
        }
        let parts = Parts {
            terms: set.atoms.len() + 1,
            alone: set.alone + alone,
            pairs,
            item_pairs,
            champions: set.champions + usize::from(!item),
            has_item: set.has_item || item,
        };
        on.comp / f64::from(on.n) + parts.estimate(on)
    }

    /// The average of some of a set's boards, measured against the whole set as it was counted, so
    /// that its parts add up to it.
    pub(super) fn some_of(&self, set: &Set, on: Sum) -> Option<f64> {
        let n = f64::from(on.n);
        (on.n > 0).then(|| {
            let against = on.own / n - set.sum.own / set.len() as f64;
            on.comp / n + set.rest + against * n / (n + PART)
        })
    }
}
