//! Ranked boards made up for a test.

use std::sync::Arc;

use buddy_set::{Catalog, STAR_COUNTED};
use serde_json::json;

use super::Boards;
use super::file::{Columns, CompName, number};
use super::items::THIEFS_GLOVES;
use super::numbers::{CompNo, ItemNo, UnitNo};

/// Champions with their items, at two stars unless the name ends in "*" and a star.
pub type Fielded<'a> = &'a [(&'a str, &'a [&'a str])];

pub fn strings(ids: &[&str]) -> Vec<String> {
    ids.iter().map(|&id| id.to_owned()).collect()
}

/// The emblem "rock" can't be made.
pub fn catalog() -> Catalog {
    let unit = |id: &str, cost: u8, traits: &[&str]| {
        let role = if id == "tank" { "MagicTank" } else { "" };
        json!({ "id": id, "name": id, "base_name": id, "cost": cost, "traits": traits, "role": role })
    };
    let trait_ = |id: &str, name: &str, breakpoints: &[u32]| json!({ "id": id, "name": name, "breakpoints": breakpoints });
    let item = |id: &str, category: &str, parts: Option<[&str; 2]>, gives: Option<&str>| {
        let mut item = json!({ "id": id, "name": id, "category": category });
        item["components"] = json!(parts);
        item["trait"] = json!(gives);
        item
    };
    let made = |id, a, b| item(id, "Completed", Some([a, b]), None);
    let given = |id, category| item(id, category, None, None);
    let emblem = |id, gives, parts| item(id, "Emblem", parts, Some(gives));
    let pack = json!({
        "set": 19,
        "version": "",
        "generated_ms": 0,
        "units": [
            unit("carry", 4, &["Rock"]),
            unit("tank", 4, &["Jazz"]),
            unit("cheap", 2, &["Rock", "Solo"]),
            unit("drum", 1, &["Rock"]),
            unit("bass", 3, &["Rock"]),
            unit("legend", 5, &["Jazz"]),
            unit("baron", 7, &[]),
            unit("star", 3, &[STAR_COUNTED]),
            unit("idol", 4, &[STAR_COUNTED]),
        ],
        "traits": [
            trait_("Rock", "Rock", &[2, 3, 4]),
            trait_("Jazz", "Jazz", &[2]),
            trait_("Solo", "Solo", &[1]),
            trait_(STAR_COUNTED, "Stars", &[3, 5]),
        ],
        "items": [
            made("blade", "bow", "rod"),
            made("edge", "glove", "sword"),
            made("slayer", "bow", "sword"),
            made("gauntlet", "glove", "rod"),
            made("gunblade", "rod", "sword"),
            made("whisper", "bow", "glove"),
            made(THIEFS_GLOVES[0], "glove", "glove"),
            emblem("jazz", "Jazz", Some(["spatula", "sword"])),
            emblem("rock", "Rock", None),
            emblem("stars", STAR_COUNTED, None),
            given("fishbones", "Artifact"),
            given("hydra", "Artifact"),
            given("blade radiant", "Radiant"),
            given("edge radiant", "Radiant"),
            given(THIEFS_GLOVES[1], "Radiant"),
        ],
    });
    Catalog::from_setpack(&serde_json::from_value(pack).unwrap())
}

#[derive(Default)]
pub struct MadeUp(Columns);

impl MadeUp {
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
        Boards::new(self.0.clone(), Arc::new(catalog()))
    }
}
