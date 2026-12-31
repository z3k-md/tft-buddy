//! Names as the game writes them, matched to the catalog's.

use std::collections::{BTreeSet, HashMap};

use crate::catalog::Catalog;

/// A name folded for matching: lowercase letters and digits only, so "Kai'Sa" and "Kaisa" agree, as
/// do "K/DA Akali" and "KDA Akali". Two names that fold the same are the same name.
pub fn name_key(name: &str) -> String {
    name.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

/// A shorter first word ("Dr", "Lee") says too little to go by.
const MIN_FIRST_WORD: usize = 4;

/// The champions the names on shop cards stand for. A wrong champion is worse than none, so a name
/// a letter off ("Yi" for "Vi") stands for no one.
#[derive(Debug)]
pub struct ShopNames {
    /// By [`name_key`].
    unit_ids: HashMap<String, Vec<String>>,
}

impl ShopNames {
    pub fn new(catalog: &Catalog) -> Self {
        let mut unit_ids: HashMap<String, Vec<String>> = HashMap::new();
        let mut first_words: HashMap<String, BTreeSet<&str>> = HashMap::new();
        for unit in &catalog.units {
            let name = unit.base_name.as_str();
            let ids = unit_ids.entry(name_key(name)).or_default();
            ids.push(unit.id.clone());
            if let Some((first, _)) = name.split_once(' ') {
                first_words.entry(name_key(first)).or_default().insert(name);
            }
        }
        // The rest of "Nunu & Willump" goes unread at times. "Nunu" is still him, unless another
        // champion's name starts with it.
        for (first, names) in first_words {
            if let [name] = Vec::from_iter(names)[..]
                && first.chars().count() >= MIN_FIRST_WORD
                && !unit_ids.contains_key(&first)
            {
                unit_ids.insert(first, unit_ids[&name_key(name)].clone());
            }
        }
        Self { unit_ids }
    }

    /// The ids of the units a card with this name could be, in catalog order: one, every unit that
    /// goes by it (both Akalis), or none when it's no champion's.
    pub fn units(&self, name: &str) -> &[String] {
        self.unit_ids
            .get(&name_key(name))
            .map_or(&[], Vec::as_slice)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::set19;

    #[test]
    fn names_agree_whatever_their_case_spaces_and_punctuation() {
        assert_eq!(name_key("Kai'Sa"), name_key("kaisa"));
        assert_eq!(name_key("K/DA Akali"), name_key("kda akali"));
        assert_eq!(
            name_key("Tear Of The Goddess"),
            name_key("Tear-of-the-Goddess")
        );
        assert_eq!(name_key(" - "), "");
    }

    #[test]
    fn a_card_is_the_units_its_exact_name_stands_for() {
        let names = ShopNames::new(&set19());
        for (name, ids) in [
            ("JINX", &["DA_Jinx19"][..]),
            ("K 'Sante", &["DA_KSante19"]),
            ("Nunu & Willump", &["DA_Nunu19"]),
            ("Nunu", &["DA_Nunu19"]),
            ("Akali", &["DA_AkaliKDA19", "DA_Akali_TrueDamage19"]),
            ("Yi", &[]),
            ("Jirx", &[]),
            ("", &[]),
            ("-", &[]),
        ] {
            assert_eq!(names.units(name), ids, "{name:?}");
        }
    }
}
