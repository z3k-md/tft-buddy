//! What goes with the terms: the champions, items and traits that place best on the same boards.

use super::super::Boards;
use super::super::numbers::ItemNo;
use super::atom::Atom;
use super::index::Thing;
use super::sets::{Added, Set};
use super::{Depths, MIN_BOARDS, Slam, WithTrait, WithUnit, rounded};

/// Champions and traits listed. Every item that goes with the terms is.
const LISTED: usize = 16;
/// The most of the boards something is on to be listed: past this nearly all have it already.
const MAX_SHARE: f64 = 0.985;

/// Fewest of `n` boards for something to be listed: a twentieth, or of few boards about a seventh,
/// where 40 are enough.
fn fewest_of(n: f64) -> f64 {
    (0.05 * n).max((0.15 * n).min(40.0)).max(5.0)
}

/// Best first, those of each kind.
pub(super) struct GoesWith {
    pub units: Vec<WithUnit>,
    pub items: Vec<Slam>,
    pub traits: Vec<WithTrait>,
}

fn best_first<T>(rows: &mut [(T, Added)]) {
    rows.sort_by(|(_, a), (_, b)| a.average.total_cmp(&b.average));
}

impl Boards {
    /// What is on enough of the set's boards, and not on nearly all. A trait is listed once, at its
    /// best depth, unless all its depths are `shown`.
    pub(super) fn goes_with(&self, set: &Set, shown: &[Depths]) -> GoesWith {
        let n = set.len() as f64;
        let (mut units, mut items, mut steps) = (Vec::new(), Vec::new(), Vec::new());
        for (code, on) in set.with.iter().enumerate() {
            let thing = self.explorer.thing(code);
            if !(fewest_of(n)..=MAX_SHARE * n).contains(&f64::from(on.n))
                || is_typed(&set.atoms, thing)
            {
                continue;
            }
            let Some(added) = self.added(set, thing) else {
                continue;
            };
            match thing {
                // A 7-cost is no plan: it comes to who is winning anyway.
                Thing::Unit(u) if (1..=5).contains(&self.explorer.unit_info(u).cost) => {
                    units.push((u, added));
                }
                Thing::Item(i) if self.about(i).completed || self.about(i).emblem => {
                    items.push((i, added));
                }
                Thing::Step(step) => steps.push((step, added)),
                _ => {}
            }
        }

        best_first(&mut units);
        let units = units.iter().take(LISTED).map(|&(u, with)| WithUnit {
            unit_id: self.unit_id(u).to_owned(),
            average: Some(rounded(with.average)),
            boards: with.boards,
        });
        best_first(&mut steps);
        let mut traits: Vec<WithTrait> = Vec::new();
        for (step, with) in steps {
            let id = self.trait_id(step.of);
            let listed = traits.iter().any(|t| t.trait_id == id);
            if !listed && shown.iter().all(|d| d.trait_id != id) {
                traits.push(WithTrait {
                    trait_id: id.to_owned(),
                    count: step.count.into(),
                    average: Some(rounded(with.average)),
                    boards: with.boards,
                });
            }
        }
        traits.truncate(LISTED);
        GoesWith {
            units: units.collect(),
            items: self.slams(set, items),
            traits,
        }
    }

    pub(super) fn made_there(&self, set: &Set, made: &[ItemNo]) -> Vec<Slam> {
        let with = made.iter().filter_map(|&item| {
            let added = self.added(set, Thing::Item(item))?;
            (added.boards >= MIN_BOARDS).then_some((item, added))
        });
        self.slams(set, with.collect())
    }

    fn slams(&self, set: &Set, mut items: Vec<(ItemNo, Added)>) -> Vec<Slam> {
        best_first(&mut items);
        let slam = |(item, with): (ItemNo, Added)| Slam {
            item_id: self.item_id(item).to_owned(),
            average: Some(rounded(with.average)),
            boards: with.boards,
            holder: self.usual_holder(set, item),
        };
        items.into_iter().map(slam).collect()
    }
}

/// Whether a term asks for it, at whatever star, number or depth.
fn is_typed(atoms: &[Atom], thing: Thing) -> bool {
    atoms.iter().any(|atom| match thing {
        Thing::Unit(unit) => atom.unit().is_some_and(|u| u.unit == unit),
        Thing::Item(item) => atom.item() == Some(item),
        Thing::Step(step) => atom.step().is_some_and(|s| s.of == step.of),
    })
}
