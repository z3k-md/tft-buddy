//! Set 19's Collab: a lobby trait each game gives to one of 40 fixed groups of five or six champions,
//! and always to Sona.

use std::collections::BTreeSet;

use serde::Deserialize;

use crate::catalog::Catalog;
use crate::names::name_key;

/// A set's Collab groups: one of `groups` gets the trait each game, `always` always has it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct CollabGroups {
    pub set: u32,
    /// The lobby trait's id (`DA_Collab19`).
    #[serde(rename = "trait")]
    pub trait_id: String,
    /// Units that have it every game (Sona), in no group.
    pub always: Vec<String>,
    /// Unit ids, each group distinct.
    pub groups: Vec<Vec<String>>,
}

impl CollabGroups {
    pub fn bundled() -> Self {
        serde_json::from_str(include_str!("../../../data/collab.json"))
            .expect("the bundled data/collab.json parses")
    }

    /// The bundled groups when they fit this catalog: its set, its trait, and every unit in
    /// it. `None` for any other catalog: Collab then stays lobby-dependent.
    pub fn for_catalog(catalog: &Catalog) -> Option<Self> {
        let g = Self::bundled();
        let fits = g.set == catalog.set
            && catalog.trait_(&g.trait_id).is_some()
            && g.everyone().iter().all(|id| catalog.unit(id).is_some());
        fits.then_some(g)
    }

    /// The groups a unit is in, by index.
    pub fn with(&self, unit_id: &str) -> impl Iterator<Item = usize> {
        let groups = self.groups.iter().enumerate();
        groups
            .filter(move |(_, group)| group.iter().any(|id| id == unit_id))
            .map(|(at, _)| at)
    }

    /// Whether seeing this unit with the trait, or without it, tells one game from another.
    pub fn in_any(&self, unit_id: &str) -> bool {
        self.with(unit_id).next().is_some()
    }

    /// Everyone who can have it, each once, by id.
    pub fn everyone(&self) -> BTreeSet<&str> {
        let ids = self.groups.iter().flatten().chain(&self.always);
        ids.map(String::as_str).collect()
    }

    /// The group these units are, in any order and with or without [`CollabGroups::always`].
    pub fn made_of(&self, unit_ids: &[String]) -> Option<usize> {
        let given = unit_ids.iter().filter(|id| !self.always.contains(id));
        let given: BTreeSet<&String> = given.collect();
        let is_it = |group: &Vec<String>| group.iter().collect::<BTreeSet<_>>() == given;
        self.groups.iter().position(is_it)
    }

    /// The group whose tooltip has these portraits: it and [`CollabGroups::always`], no more and
    /// no fewer. One may be unknown (`None`); no two groups are that alike.
    pub fn shown_by(&self, portraits: &[Option<String>]) -> Option<usize> {
        let known: BTreeSet<&String> = portraits.iter().flatten().collect();
        let shows = |group: &Vec<String>| {
            let has_it = |id: &&String| group.contains(id) || self.always.contains(id);
            portraits.len() == group.len() + self.always.len()
                && known.len() + 1 >= portraits.len()
                && known.iter().all(has_it)
        };
        self.groups.iter().position(shows)
    }

    /// Whether a champion has Collab this game, by the trait lines read off its shop card or its
    /// panel. It has when a line reads as Collab. It hasn't when each of its own traits was read and
    /// no line is left that could be a mangled Collab. Anything less says nothing.
    pub fn says(&self, catalog: &Catalog, unit_id: &str, lines: &[String]) -> Option<bool> {
        let unit = catalog.unit(unit_id)?;
        let collab = name_key(&catalog.trait_(&self.trait_id)?.name);
        // "Colla", "collag", "Q Collab": most of the name in one run.
        let most = collab.chars().count().saturating_sub(1).max(4);
        if lines
            .iter()
            .any(|l| common_run(&name_key(l), &collab) >= most)
        {
            return Some(true);
        }
        let mut left: Vec<&String> = lines.iter().collect();
        let own = unit.traits.iter().filter(|t| **t != self.trait_id);
        for own in own.filter_map(|t| catalog.trait_(t)) {
            let name = name_key(&own.name);
            left.remove(left.iter().position(|l| reads_as(l, &name))?);
        }
        left.iter().all(|l| is_noise(l)).then_some(false)
    }
}

/// A line reads as this trait's [`name_key`]: it shares a run of the name's first five letters or
/// more ("Bodyguar", "JUggernau"), or, for a short name, holds a word a letter off ("KIDA" for K/DA).
fn reads_as(line: &str, name: &str) -> bool {
    let letters = name.chars().count();
    if letters == 0 {
        return false;
    }
    common_run(&name_key(line), name) >= letters.min(5)
        || letters <= 5
            && line
                .split_whitespace()
                .map(name_key)
                .any(|word| word.chars().count() >= 3 && a_letter_off(&word, name))
}

/// A line too short to be a trait: an icon read as a letter or two.
fn is_noise(line: &str) -> bool {
    line.chars().filter(|c| c.is_alphabetic()).count() <= 2
}

/// The length of the longest run two strings share.
fn common_run(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut best = 0;
    let mut runs = vec![0; b.len() + 1];
    for x in a.chars() {
        // From the end, so each still sees the run before `x`.
        for (at, &y) in b.iter().enumerate().rev() {
            runs[at + 1] = if x == y { runs[at] + 1 } else { 0 };
            best = best.max(runs[at + 1]);
        }
    }
    best
}

/// Adding, dropping or changing at most one letter makes one word of the other.
fn a_letter_off(a: &str, b: &str) -> bool {
    fn shared(a: impl Iterator<Item = char>, b: impl Iterator<Item = char>) -> usize {
        a.zip(b).take_while(|(x, y)| x == y).count()
    }
    let (n, m) = (a.chars().count(), b.chars().count());
    let (start, end) = (
        shared(a.chars(), b.chars()),
        shared(a.chars().rev(), b.chars().rev()),
    );
    n.abs_diff(m) <= 1 && start + end + 1 >= n.max(m)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::set19;

    fn says(c: &Catalog, unit: &str, read: &str) -> Option<bool> {
        let lines: Vec<String> = read.split(" / ").map(str::to_owned).collect();
        CollabGroups::bundled().says(c, unit, &lines)
    }

    #[test]
    fn the_bundled_groups_fit_the_set19_catalog() {
        let c = set19();
        let g = CollabGroups::for_catalog(&c).expect("fits");
        assert_eq!(g.groups.len(), 40);
        assert!(g.groups.iter().all(|x| x.len() == 5 || x.len() == 6));
        assert_eq!(g.always, ["DA_Sona19"]);
        let mut distinct: Vec<Vec<String>> = g
            .groups
            .iter()
            .map(|x| {
                let mut x = x.clone();
                x.sort();
                x
            })
            .collect();
        distinct.sort();
        distinct.dedup();
        assert_eq!(distinct.len(), 40);
    }

    /// Reads of real Set 19 shop cards (the dataset), as the reader's OCR gave them.
    #[test]
    fn real_card_reads_say_collab_not_collab_or_nothing() {
        let c = set19();
        // Collab, however it reads.
        assert_eq!(
            says(&c, "DA_Nasus19", "Classical / Bodyguar* / Q Collab"),
            Some(true)
        );
        assert_eq!(
            says(&c, "DA_Nasus19", "Classical / Bodyguar , / Q collag"),
            Some(true)
        );
        assert_eq!(
            says(&c, "DA_Yuumi19", "Illbeats / Encore / Q Colla"),
            Some(true)
        );
        assert_eq!(
            says(&c, "DA_Shyvana19", "Ionic 'p rl<— / Frontman / Q Collab"),
            Some(true)
        );
        // Every own trait read, nothing else: not Collab.
        assert_eq!(
            says(&c, "DA_Karthus19", "Pentakill / Arcanist"),
            Some(false)
        );
        assert_eq!(says(&c, "DA_Kayn19", "Heartstee / Slayer,"), Some(false));
        assert_eq!(
            says(&c, "DA_Braum19", "e Illbeats / Juggernaut"),
            Some(false)
        );
        assert_eq!(says(&c, "DA_Lillia19", "KIDA / Bodyguar"), Some(false));
        assert_eq!(
            says(&c, "DA_Ahri19", "WDA / Choreograffer"),
            None,
            "not in the catalog"
        );
        assert_eq!(says(&c, "DA_19_Ahri", "WDA / Choreograffer"), Some(false));
        assert_eq!(says(&c, "DA_Amumu19", "Emo"), Some(false));
        assert_eq!(
            says(&c, "DA_Yunara19", "Ionic Spar / Swiftstrike / O"),
            Some(false)
        );
        assert_eq!(
            says(&c, "DA_Malzahar19", "Composer:: / Prodigy"),
            Some(false)
        );
        // A line missed or too garbled: nothing.
        assert_eq!(says(&c, "DA_Draven19", "Trickshot"), None);
        assert_eq!(says(&c, "DA_Ezreal19", "å*éel"), None);
        assert_eq!(says(&c, "DA_Qiyana19", "Tru&Däm gets / Renegad"), None);
        // An unplaced line that could be a mangled Collab: nothing.
        assert_eq!(
            says(&c, "DA_Karthus19", "Pentakill / Arcanist / Q Co"),
            None
        );
        assert_eq!(says(&c, "DA_Karthus19", ""), None);
    }

    #[test]
    fn no_other_set19_trait_reads_as_collab() {
        let c = set19();
        for t in c.traits.iter().filter(|t| !t.lobby_dependent) {
            let line = format!("Q {}", t.name);
            for u in c.units.iter().filter(|u| u.traits.contains(&t.id)) {
                assert_ne!(
                    says(&c, &u.id, &line),
                    Some(true),
                    "{} reads as Collab",
                    t.name
                );
            }
        }
    }

    fn portraits(ids: &[String]) -> Vec<Option<String>> {
        ids.iter().cloned().map(Some).collect()
    }

    #[test]
    fn a_tooltip_shows_a_group_only_with_exactly_its_portraits() {
        let g = CollabGroups::for_catalog(&set19()).unwrap();
        for (i, group) in g.groups.iter().enumerate() {
            let shown = portraits(&[group.as_slice(), &g.always].concat());
            assert_eq!(g.shown_by(&shown), Some(i));
            for hidden in 0..shown.len() {
                let mut shown = shown.clone();
                shown[hidden] = None;
                assert_eq!(g.shown_by(&shown), Some(i), "one unknown");
                shown[(hidden + 1) % group.len()] = None;
                assert_eq!(g.shown_by(&shown), None, "two unknown");
            }
            assert_eq!(g.shown_by(&shown[1..]), None);
            assert_eq!(g.shown_by(&portraits(group)), None, "without Sona");
            let stranger = [shown, portraits(&["DA_Jax19".into()])].concat();
            assert_eq!(g.shown_by(&stranger), None);
        }
        assert_eq!(g.shown_by(&[]), None);
    }
}
