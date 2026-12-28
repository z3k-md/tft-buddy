//! Explorer: what the ranked boards with everything the player typed have in common.
//!
//! The player stacks terms: champions at a star, items, components, a trait at one of its
//! breakpoints. Every number is about the boards that have all of them ([`sets`]), and a delta is
//! always one of these averages less another, both as they are shown.

mod builds;
mod comps;
mod holders;
mod index;
mod sets;
#[cfg(test)]
mod tests;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use super::Boards;
use super::numbers::{ItemNo, UnitNo};
use comps::Asked;
pub(super) use index::Index;
use index::{Step, Thing, TraitNo};
use sets::{Atom, Set};

/// The most terms at once.
const MAX_TERMS: usize = 6;
/// Fewest boards for an average to say anything, and for what goes with the terms.
const MIN_BOARDS: u32 = 8;
const MIN_WITH: usize = 30;
/// Fewer boards than this with everything, and hardly a comp among them, also show what the comps
/// are with a term less.
const FEW_BOARDS: usize = 300;
const COMPS: usize = 5;
const COMPS_WITHOUT: usize = 2;
/// Things that go with the terms, of each kind.
const WITH: usize = 5;

/// One thing the player typed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Term {
    /// At this star or better.
    Unit { id: String, star: u8 },
    /// A finished item or an emblem, whoever holds it. Twice for two of it.
    Item { id: String },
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
    /// By term, the average without it. Components go together.
    pub without: Vec<Option<f64>>,
    pub depths: Vec<Depths>,
    /// What the components make.
    pub slams: Vec<Slam>,
    /// Who holds the items typed.
    pub held: Vec<HeldItem>,
    /// Who carries with the traits typed, most often first.
    pub carries: Vec<Holder>,
    /// By champion typed.
    pub builds: Vec<UnitBuilds>,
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
    /// Most often first.
    pub holders: Vec<Holder>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Holder {
    pub unit_id: String,
    pub average: Option<f64>,
    pub boards: u32,
    /// Its usual build; empty when a champion was typed too.
    pub item_ids: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct UnitBuilds {
    pub unit_id: String,
    /// All its finished builds here: what the ones below compare with.
    pub average: Option<f64>,
    pub builds: Vec<Build>,
    /// The items whose builds beat it.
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

/// What a term would do to the others.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Gain {
    /// With it.
    pub average: Option<f64>,
    pub boards: u32,
    /// Without it, nor another breakpoint of its trait.
    pub without: Option<f64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
#[error("Explorer takes at most {MAX_TERMS} terms.")]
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
    /// Everything about the boards with all of `terms`; with none, about every board.
    pub fn explore(&self, terms: &[Term]) -> Result<Explored, TooMany> {
        let atoms = self.atoms(terms)?;
        let set = self.set(&atoms.all);
        let units: Vec<(UnitNo, u8)> = atoms.all.iter().filter_map(as_unit).collect();
        let items: Vec<ItemNo> = atoms.all.iter().filter_map(as_item).collect();
        let made: &[ItemNo] = atoms.all.iter().find_map(as_made).unwrap_or_default();
        let steps: Vec<Step> = atoms.all.iter().filter_map(as_step).collect();
        let asked = Asked {
            // Components that can only make one item are as good as that item.
            items: match made {
                [only] if items.is_empty() => vec![*only],
                _ => items.clone(),
            },
            units: units.iter().map(|u| u.0).collect(),
            steps: steps.clone(),
        };

        let without = |at: usize| rounded(self.set(&atoms.without(&[at])).average);
        let mut explored = Explored {
            boards: set.len() as u32,
            average: self.average(&set),
            without: atoms.of.iter().map(|&at| without(at)).collect(),
            depths: self.depths(&atoms.all, &set, &units),
            comps: self.comp_groups(&atoms, &set, &asked),
            ..Explored::default()
        };
        if set.len() < MIN_BOARDS as usize {
            return Ok(explored);
        }
        let top = if units.len() > 1 { 2 } else { 3 };
        let builds = units
            .iter()
            .filter_map(|&(u, star)| self.builds_of(&set, u, star, &items, top));
        explored.builds = builds.collect();
        if !items.is_empty() {
            let top = if units.is_empty() && items.len() == 1 {
                6
            } else {
                3
            };
            explored.held = self.held_by(&set, &items, top, units.is_empty());
        } else if !steps.is_empty() && units.is_empty() {
            explored.carries = self.carriers(&set, 4);
        }
        if !made.is_empty() {
            let with = |&item: &ItemNo| (item, self.added(&set, Thing::Item(item)));
            let slams = made.iter().map(with).filter(|(_, (_, n))| *n >= MIN_BOARDS);
            explored.slams = self.slams(&set, slams.collect(), 8);
        }
        if set.len() >= MIN_WITH {
            self.goes_with(&atoms.all, &set, &mut explored);
        }
        Ok(explored)
    }

    /// What each of `candidates` would do to `terms`; `None` for one the boards don't have.
    pub fn gains(&self, terms: &[Term], candidates: &[Term]) -> Result<Vec<Option<Gain>>, TooMany> {
        let atoms = self.atoms(terms)?;
        let gain = |term: &Term| {
            let [atom] = &self.atoms(std::slice::from_ref(term)).ok()?.all[..] else {
                return None;
            };
            let thing = match *atom {
                Atom::Unit(unit, star) => {
                    let usual = self.explorer.unit_info(unit).usual_star();
                    (star == usual).then_some(Thing::Unit(unit))?
                }
                Atom::Item(item, _) => Thing::Item(item),
                Atom::Step(step) => Thing::Step(step),
                _ => return None,
            };
            let others = atoms
                .all
                .iter()
                .filter(|a| match (as_step(a), as_step(atom)) {
                    (Some(a), Some(b)) => a.of != b.of,
                    _ => *a != atom,
                });
            let set = self.set(&others.cloned().collect::<Vec<_>>());
            let (average, boards) = self.added(&set, thing);
            Some(Gain {
                average: rounded(average).filter(|_| boards >= MIN_BOARDS),
                boards,
                without: self.average(&set),
            })
        };
        Ok(candidates.iter().map(gain).collect())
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
            Some(match term {
                Term::Unit { id, star } => Atom::Unit(self.unit(id)?, *star),
                Term::Item { id } => {
                    let same = terms.iter().filter(|t| *t == term).count();
                    Atom::Item(self.item(id)?, same as u8)
                }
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
                Term::Component { .. } => Atom::Made(self.makes(&components)),
            })
        };
        let mut atoms = Atoms {
            all: Vec::new(),
            of: Vec::new(),
        };
        for term in terms {
            let atom = atom(term).unwrap_or(Atom::Unknown);
            let at = atoms.all.iter().position(|a| *a == atom);
            atoms.of.push(at.unwrap_or_else(|| {
                atoms.all.push(atom);
                atoms.all.len() - 1
            }));
        }
        Ok(atoms)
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
    fn depths(&self, atoms: &[Atom], set: &Set, units: &[(UnitNo, u8)]) -> Vec<Depths> {
        let typed: Vec<Step> = atoms.iter().filter_map(as_step).collect();
        let index = &self.explorer;
        let each: Vec<Depths> = if typed.is_empty() {
            let mut far: Vec<(TraitNo, f64)> = Vec::new();
            for &(unit, _) in units {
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
                    let shared = units.iter().filter(|u| info.members.has(u.0)).count() > 1;
                    far.push((t, steps.sum::<f64>() * if shared { 2.0 } else { 1.0 }));
                }
            }
            far.sort_by(|a, b| b.1.total_cmp(&a.1));
            let far = far.iter().take(2);
            far.map(|&(t, _)| self.depths_of(atoms, t, None)).collect()
        } else {
            let each = typed.iter().map(|step| {
                let others: Vec<Atom> = atoms
                    .iter()
                    .filter(|a| as_step(a) != Some(*step))
                    .cloned()
                    .collect();
                self.depths_of(&others, step.of, Some(step.count))
            });
            each.collect()
        };
        let known = |d: &Depths| d.steps.iter().any(|s| s.average.is_some());
        each.into_iter().filter(known).collect()
    }

    fn depths_of(&self, others: &[Atom], of: TraitNo, picked: Option<u8>) -> Depths {
        /// Boards a step has overall to be listed with next to none here.
        const PLAYED: u32 = 200;
        let set = self.set(others);
        let every = self.every();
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
        let rows = self.comp_rows(set, asked, COMPS);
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
            let less = (1..=most).map(|n| self.groups_without(atoms, n, asked));
            groups.extend(less.into_iter().find(|g| !g.is_empty()).unwrap_or_default());
        }
        groups
    }

    /// The comps with `n` terms left out: the two ways to that keep the most boards.
    fn groups_without(&self, atoms: &Atoms, n: usize, asked: &Asked) -> Vec<CompGroup> {
        let all = atoms.all.len();
        let mut ways: Vec<(Vec<usize>, std::sync::Arc<Set>)> = (1u32..1 << all)
            .filter(|bits| bits.count_ones() as usize == n)
            .map(|bits| {
                let gone: Vec<usize> = (0..all).filter(|at| bits >> at & 1 == 1).collect();
                let set = self.set(&atoms.without(&gone));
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

    fn slams(
        &self,
        set: &Set,
        mut with: Vec<(ItemNo, (Option<f64>, u32))>,
        top: usize,
    ) -> Vec<Slam> {
        with.sort_by(|(_, (a, _)), (_, (b, _))| best_first(*a, *b));
        with.truncate(top);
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
                (Atom::Unit(a, _), Thing::Unit(b)) => *a == b,
                (Atom::Item(a, _), Thing::Item(b)) => *a == b,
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
        explored.items = self.slams(set, items, WITH);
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

fn as_unit(atom: &Atom) -> Option<(UnitNo, u8)> {
    match atom {
        Atom::Unit(unit, star) => Some((*unit, *star)),
        _ => None,
    }
}

fn as_item(atom: &Atom) -> Option<ItemNo> {
    match atom {
        Atom::Item(item, _) => Some(*item),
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
