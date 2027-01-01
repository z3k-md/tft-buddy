//! The terms of a search, as what they ask of a board.

use super::super::Boards;
use super::super::items::is_completed;
use super::super::numbers::{ItemNo, UnitNo};
use super::atom::{Atom, Starred};
use super::index::{Step, TraitNo};
use super::{MAX_TERMS, Term, TooMany};

/// The terms as sets of boards. Items named twice, and all the components, are one.
pub(super) struct Atoms {
    pub all: Vec<Atom>,
    /// By term, its place in `all`.
    pub of: Vec<usize>,
}

impl Atoms {
    pub fn without(&self, gone: &[usize]) -> Vec<Atom> {
        let all = self.all.iter().enumerate();
        let kept = all.filter(|(at, _)| !gone.contains(at));
        kept.map(|(_, atom)| atom.clone()).collect()
    }

    pub fn units(&self) -> Vec<Starred> {
        self.all.iter().filter_map(Atom::unit).collect()
    }

    pub fn items(&self) -> Vec<ItemNo> {
        self.all.iter().filter_map(Atom::item).collect()
    }

    /// Those but the ones asked of other champions.
    pub fn items_on(&self, unit: UnitNo) -> Vec<ItemNo> {
        let items = self.all.iter().filter_map(|a| a.item_on(unit));
        items.collect()
    }

    pub fn steps(&self) -> Vec<Step> {
        self.all.iter().filter_map(Atom::step).collect()
    }

    /// What the components make.
    pub fn made(&self) -> &[ItemNo] {
        self.all.iter().find_map(Atom::made).unwrap_or_default()
    }
}

impl Boards {
    pub(super) fn atoms(&self, terms: &[Term]) -> Result<Atoms, TooMany> {
        if terms.len() > MAX_TERMS {
            return Err(TooMany);
        }
        let components = terms.iter().filter_map(|term| match term {
            Term::Component { id } => Some(id.as_str()),
            _ => None,
        });
        let components: Vec<&str> = components.collect();
        let mut atoms = Atoms {
            all: Vec::new(),
            of: Vec::new(),
        };
        for term in terms {
            let same = terms.iter().filter(|t| *t == term).count() as u8;
            let atom = self.atom(term, same, &components);
            let at = atoms.all.iter().position(|a| *a == atom);
            atoms.of.push(at.unwrap_or(atoms.all.len()));
            if at.is_none() {
                atoms.all.push(atom);
            }
        }
        Ok(atoms)
    }

    /// `same`: how many of an item. `components`: every one typed, or none for this one alone.
    pub(super) fn atom(&self, term: &Term, same: u8, components: &[&str]) -> Atom {
        let known = || {
            Some(match term {
                Term::Unit { id, star, exact } => Atom::Unit(Starred {
                    unit: self.unit(id)?,
                    star: *star,
                    exact: *exact,
                }),
                Term::Item { id, on: Some(on) } => Atom::Held(self.unit(on)?, self.item(id)?, same),
                Term::Item { id, on: None } => Atom::Item(self.item(id)?, same),
                Term::Trait { id, count } => {
                    let step = Step {
                        of: TraitNo::of(&self.catalog, id)?,
                        count: u8::try_from(*count).ok()?,
                    };
                    let known = self.explorer.steps.contains(&step);
                    known.then_some(Atom::Step(step))?
                }
                Term::Component { id } if components.is_empty() => {
                    Atom::Made(self.makes(&[id.as_str()]))
                }
                Term::Component { .. } => Atom::Made(self.makes(components)),
            })
        };
        known().unwrap_or(Atom::Unknown)
    }

    /// What the components make: with one, everything it is part of.
    fn makes(&self, components: &[&str]) -> Vec<ItemNo> {
        let have = |id: &str| components.iter().filter(|c| **c == id).count();
        // A spatula makes emblems, which others only do with one.
        let finishes = |id: &str| {
            self.recipes()
                .any(|(item, parts)| is_completed(item) && parts.iter().any(|part| part == id))
        };
        let made = self.recipes().filter(|(item, [a, b])| match components {
            [only] => (a == only || b == only) && (is_completed(item) || !finishes(only)),
            _ if a == b => have(a) > 1,
            _ => have(a) > 0 && have(b) > 0,
        });
        made.filter_map(|(item, _)| self.item(&item.id)).collect()
    }
}
