//! What the catalog knows of who has which trait.

use std::collections::BTreeMap;
use std::sync::LazyLock;

use buddy_set::{Catalog, CollabGroups, STAR_COUNTED};

use crate::set;

/// A trait's place in [`Facts::traits`], and a champion's in [`Facts::champions`].
pub type Trait = usize;
pub type Champion = usize;

pub struct TraitFact {
    pub name: String,
    /// Its first tier.
    pub first: u8,
    /// An emblem gives it.
    pub emblem: bool,
    pub champions: Vec<Champion>,
}

pub struct ChampionFact {
    pub id: String,
    pub traits: Vec<Trait>,
}

pub struct Facts {
    pub traits: Vec<TraitFact>,
    pub champions: Vec<ChampionFact>,
    pub by_id: BTreeMap<String, Champion>,
    /// The one that counts stars, and the one that belongs to a group.
    pub stars: Option<Trait>,
    pub collab: Option<Trait>,
    /// Collab's groups, each with whoever always has it.
    pub groups: Vec<Vec<Champion>>,
}

pub static FACTS: LazyLock<Facts> = LazyLock::new(|| Facts::of(set::catalog(), set::collab()));

/// How a trait stands in the list.
#[derive(Clone, Copy)]
pub struct Row {
    pub of: Trait,
    pub count: u8,
    pub active: bool,
}

impl Facts {
    fn of(catalog: &Catalog, collab: Option<&CollabGroups>) -> Self {
        let trait_at = |id: &str| catalog.traits.iter().position(|t| t.id == id);
        let champions: Vec<ChampionFact> = catalog
            .units
            .iter()
            .map(|u| ChampionFact {
                id: u.id.clone(),
                traits: u.traits.iter().filter_map(|t| trait_at(t)).collect(),
            })
            .collect();
        let traits = catalog.traits.iter().enumerate().map(|(i, t)| TraitFact {
            name: t.name.clone(),
            first: set::first_tier(t),
            emblem: catalog.has_emblem(&t.id),
            champions: (0..champions.len())
                .filter(|&c| champions[c].traits.contains(&i))
                .collect(),
        });
        let by_id: BTreeMap<String, Champion> =
            champions.iter().map(|c| c.id.clone()).zip(0..).collect();
        let groups = |c: &CollabGroups| {
            let with_always = |group: &Vec<String>| {
                let ids = group.iter().chain(&c.always);
                ids.filter_map(|id| by_id.get(id).copied()).collect()
            };
            c.groups.iter().map(with_always).collect()
        };
        Facts {
            stars: trait_at(STAR_COUNTED),
            collab: collab.and_then(|c| trait_at(&c.trait_id)),
            groups: collab.map(groups).unwrap_or_default(),
            traits: traits.collect(),
            by_id,
            champions,
        }
    }

    /// Whether the champion has the trait that counts stars.
    pub fn counts_stars(&self, champion: Champion) -> bool {
        self.stars
            .is_some_and(|k| self.champions[champion].traits.contains(&k))
    }

    /// Whether a trait the list leaves out may be one with `count` champions, by the last row it
    /// shows: started ones stand nearest their first tier first, and then by name.
    pub fn after(&self, last: Row, of: Trait, count: u8) -> bool {
        let (shown, out) = (&self.traits[last.of], &self.traits[of]);
        let nearer = |count: u8, than: &TraitFact| u32::from(count) * u32::from(than.first);
        last.active
            || count < out.first
                && nearer(count, shown)
                    .cmp(&nearer(last.count, out))
                    .then_with(|| shown.name.cmp(&out.name))
                    .is_lt()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn traits_left_out_come_after_the_last_row() {
        let at = |name: &str| FACTS.traits.iter().position(|t| t.name == name).unwrap();
        let last = Row {
            of: at("Encore"),
            count: 1,
            active: false,
        };
        let after = |name, count| FACTS.after(last, at(name), count);
        assert!(after("Hitmaker", 1), "1 of 2 too, and later by name");
        assert!(!after("Arcanist", 1));
        assert!(after("Beach Pop", 1), "1 of 3");
        assert!(!after("Beach Pop", 2));
        assert!(!after("Hitmaker", 2), "it's active, and those come first");
    }
}
