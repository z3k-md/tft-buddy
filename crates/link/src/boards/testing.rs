//! Ranked boards made up for a test.

use super::file::{Columns, CompName, number};
use super::items::THIEFS_GLOVES;
use super::numbers::{CompNo, ItemNo, UnitNo};
use super::{Boards, ItemRules, Recipe};

/// Champions with their items.
pub type Fielded<'a> = &'a [(&'a str, &'a [&'a str])];

pub fn strings(ids: &[&str]) -> Vec<String> {
    ids.iter().map(|&id| id.to_owned()).collect()
}

/// What the items are. The emblem "rock" can't be made.
pub fn rules() -> ItemRules {
    let recipe = |item: &str, a: &str, b: &str| Recipe {
        item: item.into(),
        components: [a.into(), b.into()],
        completed: item != "jazz",
    };
    ItemRules {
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
        emblems: strings(&["jazz", "rock"]),
    }
}

#[derive(Default)]
pub struct Sample(Columns);

impl Sample {
    /// Adds `n` boards of a comp, placed `places` in turn.
    pub fn add(&mut self, n: usize, comp: &str, level: u8, places: &[u8], units: Fielded) {
        let all = &mut self.0;
        let at = all.comps.iter().position(|c| c.key == comp);
        let comp = at.unwrap_or_else(|| {
            let (key, name) = (comp.to_owned(), comp.to_owned());
            all.comps.push(CompName { key, name });
            all.comps.len() - 1
        });
        for &place in places.iter().cycle().take(n) {
            for &(unit, items) in units {
                let unit = number(&mut all.units, unit.to_owned()).unwrap();
                all.unit.push(UnitNo(unit));
                all.held.push(items.len() as u8);
                for &item in items {
                    let item = number(&mut all.items, item.to_owned()).unwrap();
                    all.item.push(ItemNo(item));
                }
            }
            all.unit_end.push(all.unit.len() as u32);
            all.item_end.push(all.item.len() as u32);
            all.comp.push(Some(CompNo(comp as u8)));
            all.level.push(level);
            all.place.push(place);
        }
    }

    pub fn boards(&self) -> Boards {
        Boards::new(self.0.clone(), rules())
    }
}
