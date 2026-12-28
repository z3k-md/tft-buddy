//! What loose components can be made into.

use std::collections::HashMap;

use super::super::Recipe;

/// One way to use the components: what they make, and which are left.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Craft {
    pub items: Vec<String>,
    pub left: Vec<String>,
}

/// What each two components make.
type Made<'a> = HashMap<[&'a str; 2], &'a str>;

/// Every way to make the most items of the components, each once.
pub(super) fn crafts(components: &[String], recipes: &[Recipe]) -> Vec<Craft> {
    let made: Made = recipes
        .iter()
        .map(|r| (pair(&r.components[0], &r.components[1]), r.item.as_str()))
        .collect();
    let components: Vec<&str> = components.iter().map(String::as_str).collect();
    let mut all = pairings(&components, &made);
    let most = all.iter().map(|c| c.items.len()).max().unwrap_or(0);
    all.retain(|c| c.items.len() == most);
    for craft in &mut all {
        craft.items.sort_unstable();
        craft.left.sort_unstable();
    }
    all.sort_unstable();
    all.dedup();
    all
}

/// Every way to pair the components up or leave them.
fn pairings(components: &[&str], made: &Made) -> Vec<Craft> {
    let Some((&first, rest)) = components.split_first() else {
        return vec![Craft::default()];
    };
    let mut all = pairings(rest, made);
    all.iter_mut().for_each(|c| c.left.push(first.to_owned()));
    for (at, &second) in rest.iter().enumerate() {
        if let Some(&item) = made.get(&pair(first, second)) {
            let mut with = pairings(&[&rest[..at], &rest[at + 1..]].concat(), made);
            with.iter_mut().for_each(|c| c.items.push(item.to_owned()));
            all.append(&mut with);
        }
    }
    all
}

fn pair<'a>(a: &'a str, b: &'a str) -> [&'a str; 2] {
    if a <= b { [a, b] } else { [b, a] }
}

#[cfg(test)]
mod tests {
    use super::super::super::testing::{rules, strings};
    use super::*;

    #[test]
    fn components_pair_up_every_way_that_makes_the_most_items() {
        let made = |ids: &[&str]| {
            crafts(&strings(ids), &rules().recipes)
                .into_iter()
                .map(|c| (c.items.join(" "), c.left.join(" ")))
                .collect::<Vec<_>>()
        };
        let pair = |a: &str, b: &str| (a.to_owned(), b.to_owned());
        assert_eq!(
            made(&["sword", "bow", "glove", "rod"]),
            [
                pair("blade edge", ""),
                pair("gauntlet slayer", ""),
                pair("gunblade whisper", ""),
            ]
        );
        assert_eq!(
            made(&["sword", "bow", "rod"]),
            [
                pair("blade", "sword"),
                pair("gunblade", "bow"),
                pair("slayer", "rod")
            ]
        );
        // Nothing here is made of two swords, or of a spatula and a bow.
        assert_eq!(made(&["sword", "sword"]), [pair("", "sword sword")]);
        assert_eq!(
            made(&["sword", "spatula", "bow"]),
            [pair("jazz", "bow"), pair("slayer", "spatula")]
        );
        assert_eq!(
            made(&["sword", "sword", "bow", "bow"]),
            [pair("slayer slayer", "")]
        );
        assert_eq!(made(&[]), [pair("", "")]);
    }
}
