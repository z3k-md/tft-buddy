//! What a question asks of a board, in the boards' own numbers, and which boards have it.

use super::super::Boards;
use super::super::numbers::{BoardNo, ItemNo, UnitNo};
use super::index::{STARS, Step, Thing};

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
    /// Every one of these, as a choice among others.
    All(Vec<Self>),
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
    pub fn or_better(unit: UnitNo, star: u8) -> Self {
        let exact = false;
        Self { unit, star, exact }
    }

    pub fn exactly(unit: UnitNo, star: u8) -> Self {
        let exact = true;
        Self { unit, star, exact }
    }

    /// At any star.
    pub fn is_any(self) -> bool {
        self.star <= 1 && !self.exact
    }

    pub fn fits(self, star: u8) -> bool {
        if self.exact {
            star.min(STARS) == self.star
        } else {
            star >= self.star
        }
    }
}

impl Atom {
    /// Whether every board with this has `other`, so that asking for that too says nothing more. A
    /// champion and what it holds count apart, as in a search.
    pub fn implies(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Any(any), _) => any.iter().all(|a| a.implies(other)),
            (_, Self::All(all)) => all.iter().all(|b| self.implies(b)),
            (Self::All(all), Self::Any(any)) => {
                all.iter().any(|a| a.implies(other)) || any.iter().any(|b| self.implies(b))
            }
            (Self::All(all), _) => all.iter().any(|a| a.implies(other)),
            (_, Self::Any(any)) => any.iter().any(|b| self.implies(b)),
            (Self::Not(a), Self::Not(b)) => b.implies(a),
            (Self::Unit(a), Self::Unit(b)) => {
                a.unit == b.unit && (1..=STARS).all(|star| !a.fits(star) || b.fits(star))
            }
            (Self::Item(a, n) | Self::Held(_, a, n), Self::Item(b, m)) => a == b && n >= m,
            (Self::Held(u, a, n), Self::Held(v, b, m)) => u == v && a == b && n >= m,
            _ => self == other,
        }
    }

    pub fn unit(&self) -> Option<Starred> {
        match self {
            Self::Unit(unit) => Some(*unit),
            _ => None,
        }
    }

    /// Whoever it is on.
    pub fn item(&self) -> Option<ItemNo> {
        match self {
            Self::Item(item, _) | Self::Held(_, item, _) => Some(*item),
            _ => None,
        }
    }

    /// The item, unless it's asked of another champion.
    pub fn item_on(&self, unit: UnitNo) -> Option<ItemNo> {
        self.item()
            .filter(|_| self.holder().is_none_or(|by| by == unit))
    }

    /// The champion an item is asked of.
    pub fn holder(&self) -> Option<UnitNo> {
        match self {
            Self::Held(by, ..) => Some(*by),
            _ => None,
        }
    }

    pub fn step(&self) -> Option<Step> {
        match self {
            Self::Step(step) => Some(*step),
            _ => None,
        }
    }

    /// What components make.
    pub fn made(&self) -> Option<&[ItemNo]> {
        match self {
            Self::Made(items) => Some(items),
            _ => None,
        }
    }

    /// Whether this is what a champion holds, and `other` the champion.
    fn is_held_by(&self, other: &Self) -> bool {
        matches!((self, other), (Self::Held(by, ..), Self::Unit(u)) if *by == u.unit)
    }
}

impl Boards {
    /// The champion as it's mostly played.
    pub(super) fn usual(&self, unit: UnitNo) -> Starred {
        Starred::or_better(unit, self.explorer.unit_info(unit).usual_star())
    }

    /// What asks for just the boards counted as having `thing`.
    pub(super) fn atom_of(&self, thing: Thing) -> Atom {
        match thing {
            Thing::Unit(unit) => Atom::Unit(self.usual(unit)),
            Thing::Item(item) => Atom::Item(item, 1),
            Thing::Step(step) => Atom::Step(step),
        }
    }

    /// The code of what every set counts anyway.
    pub(super) fn code_of(&self, atom: &Atom) -> Option<u16> {
        self.explorer.code(match *atom {
            Atom::Unit(asked) if asked == self.usual(asked.unit) => Thing::Unit(asked.unit),
            Atom::Item(item, 1) => Thing::Item(item),
            Atom::Step(step) => Thing::Step(step),
            _ => return None,
        })
    }

    pub(super) fn has(&self, b: BoardNo, atom: &Atom) -> bool {
        if let Atom::Unit(asked) = atom {
            let there = self.explorer.on.with[usize::from(asked.unit.0)].has(b);
            if !there || asked.is_any() {
                return there;
            }
        }
        if let Some(code) = self.code_of(atom) {
            return self.explorer.on.of(b).contains(&code);
        }
        let times = |items: &[ItemNo], item: ItemNo| items.iter().filter(|i| **i == item).count();
        match *atom {
            Atom::Unit(asked) => {
                let copies = self.copies_of(b).filter(|c| c.unit == asked.unit);
                let best = copies.map(|c| c.star).max();
                best.is_some_and(|star| asked.fits(star))
            }
            Atom::Item(item, n) => times(self.items_of(b), item) >= usize::from(n),
            Atom::Held(unit, item, n) => {
                let mut copies = self.copies_of(b).filter(|c| c.unit == unit);
                copies.any(|c| times(c.items, item) >= usize::from(n))
            }
            Atom::Made(ref items) => self.items_of(b).iter().any(|i| items.contains(i)),
            Atom::Any(ref any) => any.iter().any(|atom| self.has(b, atom)),
            Atom::All(ref all) => all.iter().all(|atom| self.has(b, atom)),
            Atom::Not(ref atom) => !self.has(b, atom),
            Atom::Step(_) | Atom::Unknown => false,
        }
    }

    /// Whether it weighs as an item. An emblem counts with the traits: it moves placement as they do.
    /// So do artifacts and radiants.
    pub(super) fn is_item(&self, atom: &Atom) -> bool {
        match atom {
            Atom::Item(item, _) | Atom::Held(_, item, _) => self.about(*item).completed,
            Atom::Made(_) => true,
            Atom::Any(some) | Atom::All(some) => some.iter().all(|a| self.is_item(a)),
            Atom::Not(atom) => self.is_item(atom),
            _ => false,
        }
    }

    /// Whether two terms change each other as little as an item changes a board. A champion and what
    /// it holds go together as two champions do.
    pub(super) fn with_item(&self, a: &Atom, b: &Atom) -> bool {
        (self.is_item(a) || self.is_item(b)) && !a.is_held_by(b) && !b.is_held_by(a)
    }
}
