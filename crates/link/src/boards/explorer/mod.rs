//! Explorer: what the ranked boards with everything the player searched for have in common.
//!
//! The player stacks terms: champions at a star, items, components, a trait at one of its
//! breakpoints, and may ask about some final levels only ([`levels`]). Every number is about the
//! boards that have all of them ([`sets`]), and a delta is always one of these averages less
//! another, both as they are shown.

mod builds;
mod comps;
mod holders;
mod index;
mod levels;
mod sets;
mod special;
mod table;
#[cfg(test)]
mod tests;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use super::Boards;
use super::numbers::ItemNo;
use comps::Asked;
pub(super) use index::Index;
use index::{Step, Thing, TraitNo};
pub use levels::{LevelCell, LevelGrid, Levels, StarRow};
use sets::{Atom, Set, Starred};
pub use table::{Filter, Finishes, HeldRows, Table, TableRow, TooManyFilters};

/// The most terms at once.
const MAX_TERMS: usize = 6;
/// Fewest boards for an average to say anything, and for what goes with the terms.
const MIN_BOARDS: u32 = 8;
const MIN_WITH: usize = 30;
/// Fewer boards than this with everything, and hardly a comp among them, also show what the comps
/// are with a term less.
const FEW_BOARDS: usize = 300;
const COMPS: usize = 12;
/// With nothing typed, every comp that is on enough of them.
const ALL_COMPS: usize = 60;
const COMPS_WITHOUT: usize = 2;
/// Champions and traits that go with the terms. Every item that does is listed.
const WITH: usize = 16;
/// Builds of each champion typed.
const BUILDS: usize = 5;

/// One thing the player typed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Term {
    /// At this star or better, or at just this one.
    Unit {
        id: String,
        star: u8,
        #[serde(default)]
        exact: bool,
    },
    /// A finished item or an emblem, on this champion or whoever holds it. Twice for two of it.
    Item {
        id: String,
        #[serde(default)]
        on: Option<String>,
    },
    /// At this breakpoint, and no further.
    Trait { id: String, count: u32 },
    /// All of these together: boards with something they make.
    Component { id: String },
}

/// Averages are placements, so lower is better. Lists are best first unless they say otherwise.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Explored {
    /// The ranked boards with every term.
    pub boards: u32,
    /// `None` on too few boards, here and below.
    pub average: Option<f64>,
    /// The same terms at each final level, whichever were asked about, and at each star of the last
    /// champion typed.
    pub levels: LevelGrid,
    /// By term, the average without it. Components go together.
    pub without: Vec<Option<f64>>,
    pub depths: Vec<Depths>,
    /// What the components make.
    pub slams: Vec<Slam>,
    /// Who holds the items typed, when no champion was. Artifacts and radiants first.
    pub held: Vec<HeldItem>,
    /// Who carries with the traits typed, most often first.
    pub carries: Vec<Holder>,
    /// By champion typed.
    pub builds: Vec<UnitBuilds>,
    pub special: Vec<UnitSpecial>,
    pub comps: Vec<CompGroup>,
    pub units: Vec<WithUnit>,
    pub items: Vec<Slam>,
    pub traits: Vec<WithTrait>,
}

/// A trait's breakpoints side by side.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Depths {
    pub trait_id: String,
    /// The one typed.
    pub picked: Option<u32>,
    /// The average without the trait among the terms.
    pub without: Option<f64>,
    pub steps: Vec<Depth>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Depth {
    pub count: u32,
    pub average: Option<f64>,
    pub boards: u32,
}

/// An item, and who holds it most.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Slam {
    pub item_id: String,
    pub average: Option<f64>,
    pub boards: u32,
    pub holder: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct HeldItem {
    pub item_id: String,
    /// The boards these are of.
    pub boards: u32,
    /// Most often first. For an artifact or a radiant, those it does most for, on boards of every
    /// rank.
    pub holders: Vec<Holder>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Holder {
    pub unit_id: String,
    pub average: Option<f64>,
    /// What all its finished builds average, when that is what to compare with.
    pub usual: Option<f64>,
    pub boards: u32,
    /// Its usual build.
    pub item_ids: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct UnitBuilds {
    pub unit_id: String,
    /// All its finished builds here: what the ones below compare with.
    pub average: Option<f64>,
    pub builds: Vec<Build>,
    /// What its builds with each item average.
    pub items: Vec<ItemOn>,
}

/// The artifacts and radiants on a champion typed, on boards of every rank.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct UnitSpecial {
    pub unit_id: String,
    pub artifacts: ItemsOn,
    /// Whatever items are typed: one is made of an item it holds, so boards that still have the
    /// plain one say nothing of it.
    pub radiants: ItemsOn,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct ItemsOn {
    /// All its finished builds there: what these compare with.
    pub average: Option<f64>,
    pub items: Vec<ItemOn>,
}

/// Thief's Gloves are alone in one.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Build {
    pub item_ids: Vec<String>,
    pub average: f64,
    pub boards: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ItemOn {
    pub item_id: String,
    pub average: f64,
    pub boards: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CompGroup {
    /// The terms left out, by their place.
    pub without: Vec<usize>,
    pub average: Option<f64>,
    pub rows: Vec<CompRow>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CompRow {
    pub key: String,
    pub name: String,
    pub average: f64,
    pub boards: u32,
    /// Where the trait it's named after stands on these boards.
    pub depth: Option<TraitStep>,
    /// Who holds items on its usual board, then who else is on it.
    pub carriers: Vec<CompCarrier>,
    pub unit_ids: Vec<String>,
    /// The level it's played for, and the champion it rerolls.
    pub level: u8,
    pub reroll: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TraitStep {
    pub trait_id: String,
    pub count: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CompCarrier {
    pub unit_id: String,
    pub item_ids: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct WithUnit {
    pub unit_id: String,
    pub average: Option<f64>,
    pub boards: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct WithTrait {
    pub trait_id: String,
    pub count: u32,
    pub average: Option<f64>,
    pub boards: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
#[error("A search takes at most {MAX_TERMS} terms.")]
pub struct TooMany;

/// As shown: a delta is the difference of two of these.
fn rounded(average: Option<f64>) -> Option<f64> {
    average.map(|x| (x * 100.0).round() / 100.0)
}

/// The terms as sets of boards. Items named twice, and all the components, are one.
struct Atoms {
    all: Vec<Atom>,
    /// By term, its place in `all`.
    of: Vec<usize>,
}

impl Atoms {
    fn without(&self, gone: &[usize]) -> Vec<Atom> {
        let kept = self
            .all
            .iter()
            .enumerate()
            .filter(|(at, _)| !gone.contains(at));
        kept.map(|(_, atom)| atom.clone()).collect()
    }
}

impl Boards {
    /// Everything about the boards with all of `terms` that ended at `levels`; with no terms, about
    /// every board there.
    pub fn explore(&self, terms: &[Term], levels: Levels) -> Result<Explored, TooMany> {
        let atoms = self.atoms(terms)?;
        let set = self.set(levels, &atoms.all);
        let units: Vec<Starred> = atoms.all.iter().filter_map(as_unit).collect();
        let items: Vec<ItemNo> = atoms.all.iter().filter_map(as_item).collect();
        let made: &[ItemNo] = atoms.all.iter().find_map(as_made).unwrap_or_default();
        let steps: Vec<Step> = atoms.all.iter().filter_map(as_step).collect();
        let asked = Asked {
            // Components that can only make one item are as good as that item.
            items: match made {
                [only] if items.is_empty() => vec![*only],
                _ => items.clone(),
            },
            units: units.iter().map(|u| u.unit).collect(),
            steps: steps.clone(),
        };

        let without = |at: usize| rounded(self.set(levels, &atoms.without(&[at])).average);
        let mut explored = Explored {
            boards: set.len() as u32,
            average: self.average(&set),
            levels: self.level_grid(&atoms.all, units.last().map(|u| u.unit)),
            without: atoms.of.iter().map(|&at| without(at)).collect(),
            depths: self.depths(&atoms.all, &set, &units),
            comps: self.comp_groups(&atoms, &set, &asked),
            ..Explored::default()
        };
        let everyone = self.everyone();
        let special = everyone.atoms(terms)?.all;
        let top = if items.len() == 1 { 10 } else { 4 };
        if units.is_empty() {
            explored.held = everyone.best_on(levels, &special, top);
        } else {
            explored.special = everyone.special_on(levels, &special);
        }
        if set.len() < MIN_BOARDS as usize {
            return Ok(explored);
        }
        let builds = units.iter();
        let builds = builds.filter_map(|&asked| self.builds_of(&set, asked, &items, BUILDS));
        explored.builds = builds.collect();
        if !units.is_empty() {
            // Their builds say who holds what.
        } else if !items.is_empty() {
            let ranked = |item: &ItemNo| {
                explored
                    .held
                    .iter()
                    .any(|h| h.item_id == self.item_id(*item))
            };
            let others: Vec<ItemNo> = items.iter().copied().filter(|i| !ranked(i)).collect();
            explored.held.extend(self.held_by(&set, &others, top));
        } else if !steps.is_empty() {
            explored.carries = self.carriers(&set, 6);
        }
        if !made.is_empty() {
            let with = |&item: &ItemNo| (item, self.added(&set, Thing::Item(item)));
            let slams = made.iter().map(with).filter(|(_, (_, n))| *n >= MIN_BOARDS);
            explored.slams = self.slams(&set, slams.collect());
        }
        if set.len() >= MIN_WITH {
            self.goes_with(&atoms.all, &set, &mut explored);
        }
        Ok(explored)
    }

    fn average(&self, set: &Set) -> Option<f64> {
        rounded(set.average).filter(|_| set.len() >= MIN_BOARDS as usize)
    }

    fn atoms(&self, terms: &[Term]) -> Result<Atoms, TooMany> {
        if terms.len() > MAX_TERMS {
            return Err(TooMany);
        }
        let components: Vec<&str> = terms
            .iter()
            .filter_map(|t| match t {
                Term::Component { id } => Some(id.as_str()),
                _ => None,
            })
            .collect();
        let atom = |term: &Term| {
            let same = terms.iter().filter(|t| *t == term).count() as u8;
            self.atom(term, same, &components)
        };
        let mut atoms = Atoms {
            all: Vec::new(),
            of: Vec::new(),
        };
        for term in terms {
            let atom = atom(term);
            let at = atoms.all.iter().position(|a| *a == atom);
            atoms.of.push(at.unwrap_or_else(|| {
                atoms.all.push(atom);
                atoms.all.len() - 1
            }));
        }
        Ok(atoms)
    }

    /// `same`: how many of an item. `components`: every one typed, or none for this one alone.
    fn atom(&self, term: &Term, same: u8, components: &[&str]) -> Atom {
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
                    let at = self.rules.traits.iter().position(|t| t.id == *id)?;
                    let of = TraitNo(at as u8);
                    let count = u8::try_from(*count).ok()?;
                    let step = Step { of, count };
                    self.explorer
                        .steps
                        .contains(&step)
                        .then_some(Atom::Step(step))?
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
        let recipes = &self.rules.recipes;
        // A spatula makes emblems, which others only do with one.
        let finishes = |id: &str| {
            let mut with = recipes
                .iter()
                .filter(|r| r.components.iter().any(|c| c == id));
            with.any(|r| r.completed)
        };
        let made = recipes.iter().filter(|r| {
            let [a, b] = &r.components;
            match components {
                [only] => (a == only || b == only) && (r.completed || !finishes(only)),
                _ if a == b => have(a) > 1,
                _ => have(a) > 0 && have(b) > 0,
            }
        });
        made.filter_map(|r| self.item(&r.item)).collect()
    }

    /// The depths of every trait typed, or else of the two these champions go furthest in.
    fn depths(&self, atoms: &[Atom], set: &Set, units: &[Starred]) -> Vec<Depths> {
        let typed: Vec<Step> = atoms.iter().filter_map(as_step).collect();
        let index = &self.explorer;
        let each: Vec<Depths> = if typed.is_empty() {
            let mut far: Vec<(TraitNo, f64)> = Vec::new();
            for &Starred { unit, .. } in units {
                for &t in &index.unit_info(unit).traits {
                    let info = index.trait_info(t);
                    if info.unique || far.iter().any(|f| f.0 == t) {
                        continue;
                    }
                    let steps = (1u32..).zip(&info.breakpoints).map(|(nth, &count)| {
                        let on = index.code(Thing::Step(Step { of: t, count }));
                        let n = on.map_or(0, |code| set.with[usize::from(code)].n);
                        f64::from(n) * f64::from(nth) / info.breakpoints.len() as f64
                    });
                    let shared = units.iter().filter(|u| info.members.has(u.unit)).count() > 1;
                    far.push((t, steps.sum::<f64>() * if shared { 2.0 } else { 1.0 }));
                }
            }
            far.sort_by(|a, b| b.1.total_cmp(&a.1));
            let far = far.iter().take(2);
            far.map(|&(t, _)| self.depths_of(set.levels, atoms, t, None))
                .collect()
        } else {
            let each = typed.iter().map(|step| {
                let others: Vec<Atom> = atoms
                    .iter()
                    .filter(|a| as_step(a) != Some(*step))
                    .cloned()
                    .collect();
                self.depths_of(set.levels, &others, step.of, Some(step.count))
            });
            each.collect()
        };
        let known = |d: &Depths| d.steps.iter().any(|s| s.average.is_some());
        each.into_iter().filter(known).collect()
    }

    fn depths_of(
        &self,
        levels: Levels,
        others: &[Atom],
        of: TraitNo,
        picked: Option<u8>,
    ) -> Depths {
        /// Boards a step has overall to be listed with next to none here.
        const PLAYED: u32 = 200;
        let set = self.set(levels, others);
        let every = self.every(levels);
        let steps = self
            .explorer
            .trait_info(of)
            .breakpoints
            .iter()
            .filter_map(|&count| {
                let thing = Thing::Step(Step { of, count });
                let (average, boards) = self.added(&set, thing);
                let overall = every.with[usize::from(self.explorer.code(thing)?)].n;
                let enough = boards >= MIN_BOARDS;
                let listed = enough || picked == Some(count) || (boards > 0 && overall >= PLAYED);
                listed.then(|| Depth {
                    count: count.into(),
                    average: rounded(average).filter(|_| enough),
                    boards,
                })
            });
        Depths {
            trait_id: self.trait_id(of).to_owned(),
            picked: picked.map(u32::from),
            without: rounded(set.average),
            steps: steps.collect(),
        }
    }

    fn comp_groups(&self, atoms: &Atoms, set: &Set, asked: &Asked) -> Vec<CompGroup> {
        let top = if atoms.all.is_empty() {
            ALL_COMPS
        } else {
            COMPS
        };
        let rows = self.comp_rows(set, asked, top);
        let hardly_any = rows.len() < 2 && set.len() < FEW_BOARDS && atoms.all.len() > 1;
        let mut groups = Vec::new();
        if !rows.is_empty() {
            groups.push(CompGroup {
                without: vec![],
                average: rounded(set.average),
                rows,
            });
        }
        if hardly_any {
            let most = if groups.is_empty() {
                atoms.all.len() - 1
            } else {
                1
            };
            let less = (1..=most).map(|n| self.groups_without(set.levels, atoms, n, asked));
            groups.extend(less.into_iter().find(|g| !g.is_empty()).unwrap_or_default());
        }
        groups
    }

    /// The comps with `n` terms left out: the two ways to that keep the most boards.
    fn groups_without(
        &self,
        levels: Levels,
        atoms: &Atoms,
        n: usize,
        asked: &Asked,
    ) -> Vec<CompGroup> {
        let all = atoms.all.len();
        let mut ways: Vec<(Vec<usize>, std::sync::Arc<Set>)> = (1u32..1 << all)
            .filter(|bits| bits.count_ones() as usize == n)
            .map(|bits| {
                let gone: Vec<usize> = (0..all).filter(|at| bits >> at & 1 == 1).collect();
                let set = self.set(levels, &atoms.without(&gone));
                (gone, set)
            })
            .filter(|(_, set)| set.len() >= MIN_WITH)
            .collect();
        ways.sort_by_key(|(_, set)| std::cmp::Reverse(set.len()));
        ways.truncate(2);
        let groups = ways.iter().map(|(gone, set)| {
            let asked = Asked {
                steps: set.atoms.iter().filter_map(as_step).collect(),
                items: set.atoms.iter().filter_map(as_item).collect(),
                units: asked.units.clone(),
            };
            let of = |at: &usize| atoms.of.iter().position(|a| a == at);
            CompGroup {
                without: gone.iter().filter_map(of).collect(),
                average: rounded(set.average),
                rows: self.rows(set, &asked, COMPS_WITHOUT, false),
            }
        });
        groups.filter(|g| !g.rows.is_empty()).collect()
    }

    fn slams(&self, set: &Set, mut with: Vec<(ItemNo, (Option<f64>, u32))>) -> Vec<Slam> {
        with.sort_by(|(_, (a, _)), (_, (b, _))| best_first(*a, *b));
        let items: Vec<ItemNo> = with.iter().map(|w| w.0).collect();
        let holders = self.usual_holders(set, &items);
        let each = with
            .iter()
            .zip(holders)
            .map(|(&(item, (average, boards)), holder)| Slam {
                item_id: self.item_id(item).to_owned(),
                average: rounded(average),
                boards,
                holder: holder.map(|u| self.unit_id(u).to_owned()),
            });
        each.collect()
    }

    /// The champions, items and traits that place best with the terms, among those on a twentieth
    /// of the boards, or with few boards a seventh.
    fn goes_with(&self, atoms: &[Atom], set: &Set, explored: &mut Explored) {
        let n = set.len() as f64;
        let floor = (0.05 * n).max((0.15 * n).min(40.0)).max(5.0);
        let (mut units, mut items, mut steps) = (Vec::new(), Vec::new(), Vec::new());
        for (code, on) in set.with.iter().enumerate() {
            let on = f64::from(on.n);
            // Nearly every board has it already.
            if on < floor || on > 0.985 * n {
                continue;
            }
            let thing = self.explorer.thing(code);
            let typed = atoms.iter().any(|a| match (a, thing) {
                (Atom::Unit(a), Thing::Unit(b)) => a.unit == b,
                (Atom::Item(a, _) | Atom::Held(_, a, _), Thing::Item(b)) => *a == b,
                (Atom::Step(a), Thing::Step(b)) => a.of == b.of,
                _ => false,
            });
            if typed {
                continue;
            }
            let added = || self.added(set, thing);
            match thing {
                // A 7-cost is no plan: it comes to who is winning anyway.
                Thing::Unit(u) if (1..=5).contains(&self.explorer.unit_info(u).cost) => {
                    units.push((u, added()));
                }
                Thing::Item(i) if self.kind(i).completed || self.kind(i).emblem => {
                    items.push((i, added()));
                }
                Thing::Step(step) => steps.push((step, added())),
                _ => {}
            }
        }
        units.sort_by(|(_, (a, _)), (_, (b, _))| best_first(*a, *b));
        let each = units
            .iter()
            .take(WITH)
            .map(|&(u, (average, boards))| WithUnit {
                unit_id: self.unit_id(u).to_owned(),
                average: rounded(average),
                boards,
            });
        explored.units = each.collect();
        explored.items = self.slams(set, items);
        // A trait once, at its best depth, unless all its depths are shown.
        steps.sort_by(|(_, (a, _)), (_, (b, _))| best_first(*a, *b));
        for (step, (average, boards)) in steps {
            let id = self.trait_id(step.of);
            let shown = explored.depths.iter().any(|d| d.trait_id == id);
            if explored.traits.len() < WITH
                && !shown
                && explored.traits.iter().all(|t| t.trait_id != id)
            {
                explored.traits.push(WithTrait {
                    trait_id: id.to_owned(),
                    count: step.count.into(),
                    average: rounded(average),
                    boards,
                });
            }
        }
    }
}

fn best_first(a: Option<f64>, b: Option<f64>) -> std::cmp::Ordering {
    let or_last = |x: Option<f64>| x.unwrap_or(f64::MAX);
    or_last(a).total_cmp(&or_last(b))
}

fn as_unit(atom: &Atom) -> Option<Starred> {
    match atom {
        Atom::Unit(unit) => Some(*unit),
        _ => None,
    }
}

fn as_item(atom: &Atom) -> Option<ItemNo> {
    match atom {
        Atom::Item(item, _) | Atom::Held(_, item, _) => Some(*item),
        _ => None,
    }
}

fn as_step(atom: &Atom) -> Option<Step> {
    match atom {
        Atom::Step(step) => Some(*step),
        _ => None,
    }
}

fn as_made(atom: &Atom) -> Option<&[ItemNo]> {
    match atom {
        Atom::Made(items) => Some(items),
        _ => None,
    }
}
