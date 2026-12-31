//! A trait's breakpoints side by side.

use super::super::Boards;
use super::atom::{Atom, Starred};
use super::index::{Step, Thing, TraitNo};
use super::levels::Levels;
use super::sets::Set;
use super::{Depth, Depths, MIN_BOARDS, rounded};

/// With no trait typed, how many of the champions' are shown.
const SHOWN: usize = 2;
/// Boards a step has overall to be listed with next to none here.
const PLAYED: u32 = 200;

impl Boards {
    /// The depths of every trait typed, or else of those these champions go furthest in.
    pub(super) fn depths(&self, set: &Set, atoms: &[Atom], units: &[Starred]) -> Vec<Depths> {
        let typed = atoms.iter().filter_map(Atom::step);
        let mut traits: Vec<_> = typed.map(|s| (s.of, Some(s.count))).collect();
        if traits.is_empty() {
            let furthest = self.furthest(set, units).into_iter();
            traits = furthest.map(|of| (of, None)).collect();
        }
        let depths = traits.into_iter();
        let depths = depths.map(|(of, picked)| self.depths_of(set.levels, atoms, of, picked));
        let known = |d: &Depths| d.steps.iter().any(|s| s.average.is_some());
        depths.filter(known).collect()
    }

    /// The champions' traits that the set's boards take furthest, one that several share twice as
    /// far.
    fn furthest(&self, set: &Set, units: &[Starred]) -> Vec<TraitNo> {
        let index = &self.explorer;
        let mut traits: Vec<TraitNo> = Vec::new();
        for &of in units.iter().flat_map(|u| &index.unit_info(u.unit).traits) {
            if !index.trait_info(of).unique && !traits.contains(&of) {
                traits.push(of);
            }
        }
        let far = |of: TraitNo| -> f64 {
            let info = index.trait_info(of);
            let steps = (1u32..).zip(&info.breakpoints).map(|(nth, &count)| {
                let code = index.code(Thing::Step(Step { of, count }));
                let n = code.map_or(0, |code| set.with[usize::from(code)].n);
                f64::from(n) * f64::from(nth) / info.breakpoints.len() as f64
            });
            let shared = units.iter().filter(|u| info.members.has(u.unit)).count() > 1;
            steps.sum::<f64>() * if shared { 2.0 } else { 1.0 }
        };
        traits.sort_by(|a, b| far(*b).total_cmp(&far(*a)));
        traits.truncate(SHOWN);
        traits
    }

    fn depths_of(&self, levels: Levels, atoms: &[Atom], of: TraitNo, picked: Option<u8>) -> Depths {
        let is_picked = |a: &&Atom| {
            a.step()
                .is_some_and(|s| s.of == of && Some(s.count) == picked)
        };
        let others: Vec<Atom> = atoms.iter().filter(|a| !is_picked(a)).cloned().collect();
        let set = self.set(levels, &others);
        let every = self.every(levels);
        let breakpoints = &self.explorer.trait_info(of).breakpoints;
        let steps = breakpoints.iter().filter_map(|&count| {
            let thing = Thing::Step(Step { of, count });
            let played = every.with[usize::from(self.explorer.code(thing)?)].n >= PLAYED;
            let added = self.added(&set, thing);
            let boards = added.map_or(0, |a| a.boards);
            let enough = added.filter(|a| a.boards >= MIN_BOARDS);
            let listed = enough.is_some() || picked == Some(count) || (boards > 0 && played);
            listed.then(|| Depth {
                count: count.into(),
                average: enough.map(|a| rounded(a.average)),
                boards,
            })
        });
        Depths {
            trait_id: self.trait_id(of).to_owned(),
            picked: picked.map(u32::from),
            without: set.average().map(rounded),
            steps: steps.collect(),
        }
    }
}
