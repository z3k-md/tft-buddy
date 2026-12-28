//! What a shop card's name stands for, strictly. A wrong name is worse than a missing one, so only
//! an exact name (ignoring case, spaces and punctuation) resolves; fuzzy near-misses ("Yi" for
//! "Vi") name nothing, and the card is `unknown`, never marked.

use std::collections::{HashMap, HashSet};

use crate::names::name_key;

use crate::catalog::Catalog;
use crate::shop::SlotKind;

/// Confidence that a slot with no card in it is empty.
const EMPTY: f32 = 1.0;
/// Confidence of an exact name.
const EXACT: f32 = 1.0;
/// Confidence of a multi-word name read as its first word only ("Nunu" for "Nunu & Willump"),
/// when no other unit starts with that word.
const FIRST_WORD: f32 = 0.9;

/// Names on shop cards, folded, to the units that carry them.
#[derive(Debug)]
pub struct ShopNames {
    exact: HashMap<String, Vec<String>>,
    first_word: HashMap<String, Vec<String>>,
}

impl ShopNames {
    pub fn new(catalog: &Catalog) -> Self {
        let mut exact: HashMap<String, Vec<String>> = HashMap::new();
        let mut first_word: HashMap<String, Vec<String>> = HashMap::new();
        for unit in &catalog.units {
            exact
                .entry(name_key(&unit.base_name))
                .or_default()
                .push(unit.id.clone());
            let mut words = unit.base_name.split_whitespace();
            if let (Some(first), Some(_)) = (words.next(), words.next()) {
                let key = name_key(first);
                if key.chars().count() >= 4 {
                    first_word.entry(key).or_default().push(unit.id.clone());
                }
            }
        }
        // A first word two different names share names neither.
        first_word.retain(|key, ids| {
            let names: HashSet<&str> = ids
                .iter()
                .filter_map(|id| catalog.unit(id))
                .map(|u| u.base_name.as_str())
                .collect();
            names.len() == 1 && !exact.contains_key(key)
        });
        Self { exact, first_word }
    }

    /// What a slot shows, the unit ids its card could be and how sure that is, from the card's name
    /// as read. Only a slot with no name and no card in it (`card_there`) is `Empty`: a card that
    /// couldn't be read is `Unknown`, so it contradicts no mark.
    pub fn classify(&self, name: &str, card_there: bool) -> (SlotKind, Vec<String>, f32) {
        if name_key(name).is_empty() && !card_there {
            return (SlotKind::Empty, Vec::new(), EMPTY);
        }
        match self.resolve(name) {
            Some((ids, sure)) if ids.len() == 1 => (SlotKind::Resolved, ids.to_vec(), sure),
            Some((ids, sure)) => (SlotKind::Ambiguous, ids.to_vec(), sure),
            None => (SlotKind::Unknown, Vec::new(), 0.0),
        }
    }

    /// The unit ids a card with this name could be, and how sure that is: one id, or every unit
    /// that goes by the name (both Akalis). `None` when it's no champion's name.
    fn resolve(&self, name: &str) -> Option<(&[String], f32)> {
        let key = name_key(name);
        let exact = self.exact.get(&key).map(|ids| (ids.as_slice(), EXACT));
        exact.or_else(|| {
            let ids = self.first_word.get(&key)?;
            Some((ids.as_slice(), FIRST_WORD))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_card_is_the_units_its_exact_name_stands_for() {
        let pack = include_str!("../tests/fixtures/setpack.set19.json");
        let catalog = Catalog::from_setpack(&serde_json::from_str(pack).unwrap());
        let names = ShopNames::new(&catalog);
        let akalis = ["DA_AkaliKDA19", "DA_Akali_TrueDamage19"];
        for (name, card_there, kind, ids, sure) in [
            ("JINX", true, SlotKind::Resolved, &["DA_Jinx19"][..], 1.0),
            ("K 'Sante", true, SlotKind::Resolved, &["DA_KSante19"], 1.0),
            // A name read counts even where no card was seen.
            ("Jinx", false, SlotKind::Resolved, &["DA_Jinx19"], 1.0),
            // The first word of "Nunu & Willump".
            ("Nunu", true, SlotKind::Resolved, &["DA_Nunu19"], 0.9),
            ("Akali", true, SlotKind::Ambiguous, &akalis, 1.0),
            // Near misses, and a card whose name didn't read.
            ("Yi", true, SlotKind::Unknown, &[], 0.0),
            ("Jirx", true, SlotKind::Unknown, &[], 0.0),
            ("", true, SlotKind::Unknown, &[], 0.0),
            ("", false, SlotKind::Empty, &[], 1.0),
            ("-", false, SlotKind::Empty, &[], 1.0),
        ] {
            let ids = ids.iter().map(|id| id.to_string()).collect();
            let got = names.classify(name, card_there);
            assert_eq!(got, (kind, ids, sure), "{name:?}, {card_there}");
        }
    }
}
