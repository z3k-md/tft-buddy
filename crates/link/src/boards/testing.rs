//! Ranked boards made up for a test.

use super::file::{Columns, CompName, number};
use super::items::THIEFS_GLOVES;
use super::numbers::{CompNo, ItemNo, UnitNo};
use super::{Boards, CatalogRules, Champion, Emblem, Recipe, Trait};

/// Champions with their items, at two stars unless the name ends in "*" and a star.
pub type Fielded<'a> = &'a [(&'a str, &'a [&'a str])];

pub fn strings(ids: &[&str]) -> Vec<String> {
    ids.iter().map(|&id| id.to_owned()).collect()
}

/// What the items, champions and traits are. The emblem "rock" can't be made.
pub fn rules() -> CatalogRules {
    let recipe = |item: &str, a: &str, b: &str| Recipe {
        item: item.into(),
        components: [a.into(), b.into()],
        completed: item != "jazz",
    };
    let emblem = |item: &str, trait_id: &str| Emblem {
        item: item.into(),
        trait_id: trait_id.into(),
    };
    let champion = |id: &str, cost, traits: &[&str]| Champion {
        id: id.into(),
        cost,
        tank: id == "tank",
        trait_ids: strings(traits),
    };
    let trait_ = |id: &str, name: &str, breakpoints: &[u32]| Trait {
        id: id.into(),
        name: name.into(),
        breakpoints: breakpoints.to_vec(),
        unique: breakpoints == [1],
        counts_stars: id == "Stars",
    };
    CatalogRules {
        recipes: vec![
            recipe("blade", "bow", "rod"),
            recipe("edge", "glove", "sword"),
            recipe("slayer", "bow", "sword"),
            recipe("gauntlet", "glove", "rod"),
            recipe("gunblade", "rod", "sword"),
            recipe("whisper", "bow", "glove"),
            recipe(THIEFS_GLOVES[0], "glove", "glove"),
            recipe("jazz", "spatula", "sword"),
        ],
        emblems: vec![
            emblem("jazz", "Jazz"),
            emblem("rock", "Rock"),
            emblem("stars", "Stars"),
        ],
        artifacts: strings(&["fishbones", "hydra"]),
        radiants: strings(&["blade radiant", "edge radiant", THIEFS_GLOVES[1]]),
        champions: vec![
            champion("carry", 4, &["Rock"]),
            champion("tank", 4, &["Jazz"]),
            champion("cheap", 2, &["Rock", "Solo"]),
            champion("drum", 1, &["Rock"]),
            champion("bass", 3, &["Rock"]),
            champion("legend", 5, &["Jazz"]),
            champion("baron", 7, &[]),
            champion("star", 3, &["Stars"]),
            champion("idol", 4, &["Stars"]),
        ],
        traits: vec![
            trait_("Rock", "Rock", &[2, 3, 4]),
            trait_("Jazz", "Jazz", &[2]),
            trait_("Solo", "Solo", &[1]),
            trait_("Stars", "Stars", &[3, 5]),
        ],
    }
}

#[derive(Default)]
pub struct Sample(Columns);

impl Sample {
    /// Adds `n` boards of a comp, placed `places` in turn. An empty one is no comp.
    pub fn add(&mut self, n: usize, comp: &str, level: u8, places: &[u8], units: Fielded) {
        let all = &mut self.0;
        let at = all.comps.iter().position(|c| c.key == comp);
        let comp = (!comp.is_empty()).then(|| {
            at.unwrap_or_else(|| {
                let (key, name) = (comp.to_owned(), comp.to_owned());
                all.comps.push(CompName { key, name });
                all.comps.len() - 1
            })
        });
        for &place in places.iter().cycle().take(n) {
            for &(unit, items) in units {
                let (unit, star) = unit.split_once('*').unwrap_or((unit, "2"));
                let unit = number(&mut all.units, unit.to_owned()).unwrap();
                all.unit.push(UnitNo(unit));
                all.star.push(star.parse().unwrap());
                all.held.push(items.len() as u8);
                for &item in items {
                    let item = number(&mut all.items, item.to_owned()).unwrap();
                    all.item.push(ItemNo(item));
                }
            }
            all.unit_end.push(all.unit.len() as u32);
            all.item_end.push(all.item.len() as u32);
            all.comp.push(comp.map(|c| CompNo(c as u8)));
            all.level.push(level);
            all.place.push(place);
        }
    }

    pub fn boards(&self) -> Boards {
        Boards::new(self.0.clone(), rules())
    }
}
