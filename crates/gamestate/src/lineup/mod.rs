//! Who the units on the board are, worked out from the trait list.
//!
//! The list says how many different champions of each trait are on the board, so few sets of
//! champions fit it, and fewer still have the champions already named among them. [`solve`] goes
//! through every set that fits ([`search`]), weighs each by how its champions look like the units
//! with no name yet ([`weigh`]), and says for each of those units who it is in most of the weight.
//!
//! What a set may explain otherwise, at a price each:
//! - **an emblem** gives its trait to a unit without it, so a count can be one more than the
//!   champions';
//! - **a second copy** of a champion counts for nothing, and neither does a unit that's no champion.
//!
//! Two traits don't count champions with it. K/DA counts the stars of each one's best copy. Collab
//! belongs to one of a few fixed groups of champions, another each match, so its count must fit one
//! of the groups.
//!
//! The list shows nine rows, and says how many traits there are besides. Which they are is unknown,
//! but not all: started traits are in order, the nearest its first tier first and then by name, so
//! those left out come after the last one shown.

mod facts;
mod search;
mod weigh;

use std::collections::BTreeMap;

use crate::state::TraitsRead;
use facts::{Champion, FACTS};
use search::Search;
use weigh::Tally;

/// The most emblems a set may take, and how many more than the fewest that fit: sets with more yet
/// weigh next to nothing.
const MOST_EMBLEMS: u8 = 5;
const SPARE_EMBLEMS: u8 = 1;
/// The most units without a name: a board with more says too little to name anyone.
const MOST_UNKNOWN: usize = 9;

/// A unit on the board, as far as it's known.
#[derive(Debug, Clone, Default)]
pub struct Member<'a> {
    pub star: Option<u8>,
    /// Its champion's unit id, once it has a name.
    pub name: Option<&'a str>,
    /// How near its looks are to each champion sight knows, by unit id, as a cosine. A champion
    /// that isn't there is one its looks say nothing about.
    pub near: &'a [(&'a str, f32)],
    /// Who earlier lists say it could be ([`Answer::candidates`]), if any did.
    pub candidates: Option<&'a [&'static str]>,
}

/// Who a unit most likely is.
#[derive(Debug, Clone, PartialEq)]
pub struct Guess {
    pub unit_id: &'static str,
    /// How much of the weight says so, 0 to 1.
    pub sure: f64,
}

/// What a trait list says of a unit: nothing of one that had a name.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Answer {
    /// `None` when nobody fits.
    pub guess: Option<Guess>,
    /// The champions the list doesn't rule out, whatever they look like.
    pub candidates: Vec<&'static str>,
}

/// What a trait list and the units under it come to.
#[derive(Debug, Clone, PartialEq)]
pub struct Lineup {
    /// One for each unit.
    pub answers: Vec<Answer>,
    /// The fewest emblems the list can be explained with. With a few, there are more ways to be
    /// wrong.
    pub emblems: u8,
}

/// Names the units on the board that have no name yet, by the trait list. `None` when the list isn't
/// whole, no set of champions fits it with the names there are, or too many would.
pub fn solve(list: &TraitsRead, units: &[Member]) -> Option<Lineup> {
    let unknown: Vec<&Member> = units.iter().filter(|u| u.name.is_none()).collect();
    if !list.whole() || unknown.len() > MOST_UNKNOWN {
        return None;
    }
    let facts = &*FACTS;
    // Each with its best copy's stars, known only once every copy's are.
    let mut named: BTreeMap<Champion, Option<u8>> = BTreeMap::new();
    for unit in units {
        // A summon has a name too, and brings no trait.
        if let Some(&champion) = unit.name.and_then(|name| facts.by_id.get(name)) {
            let best = named.entry(champion).or_insert(unit.star);
            *best = best.zip(unit.star).map(|(best, star)| best.max(star));
        }
    }
    let counted = named.iter().filter(|(c, _)| facts.counts_stars(**c));
    let named_stars = counted.map(|(_, star)| *star).sum::<Option<u8>>();
    let named: Vec<Champion> = named.into_keys().collect();

    let mut search = Search::new(facts, list, &named, unknown.len())?;
    let stars = search.stars_shown.zip(named_stars);
    let stars_left = stars.map(|(shown, named)| i16::from(shown) - i16::from(named));
    let mut tally = Tally::new(facts, &unknown, named, stars_left);
    let emblems = weigh_all(&mut search, &mut tally)?;
    let mut answers = tally.answers();
    let answers = units.iter().map(|unit| match unit.name {
        Some(_) => Answer::default(),
        None => answers.next().expect("one for each without a name"),
    });
    Some(Lineup {
        answers: answers.collect(),
        emblems,
    })
}

/// Weighs the sets that fit with the fewest emblems, and with a few more. Says how few those are;
/// `None` when nothing fits, or too much does.
fn weigh_all(search: &mut Search, tally: &mut Tally) -> Option<u8> {
    // By the search, which leaves K/DA's out of its count.
    let mut first = None;
    for emblems in 0..=MOST_EMBLEMS {
        if !search.sets(emblems, &mut |set| tally.add(set, emblems)) {
            return None;
        }
        if tally.emblems.is_none() {
            continue;
        }
        if emblems == *first.get_or_insert(emblems) + SPARE_EMBLEMS {
            break;
        }
    }
    tally.emblems
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::TraitRow;

    fn list(rows: &[(&str, u8, bool)], more: u8) -> TraitsRead {
        let row = |&(name, count, active): &(&str, u8, bool)| TraitRow {
            name: Some(name.into()),
            count,
            active,
        };
        TraitsRead {
            rows: rows.iter().map(row).collect(),
            more: Some(more),
        }
    }

    fn named(id: &str) -> Member<'_> {
        Member {
            star: Some(1),
            name: Some(id),
            near: &[],
            candidates: None,
        }
    }

    fn stranger<'a>(near: &'a [(&'a str, f32)]) -> Member<'a> {
        Member {
            star: Some(1),
            name: None,
            near,
            candidates: None,
        }
    }

    fn guess(line: &Lineup, unit: usize) -> (&str, bool) {
        let guess = line.answers[unit].guess.as_ref().expect("someone fits");
        (guess.unit_id, guess.sure > 0.95)
    }

    /// Amumu's one trait, which no one else has.
    fn amumus() -> String {
        let amumu = &FACTS.champions[FACTS.by_id["DA_Amumu19"]];
        FACTS.traits[amumu.traits[0]].name.clone()
    }

    #[test]
    fn a_trait_only_one_champion_has_names_it_without_a_picture() {
        // Braum has Illbeats and Juggernaut.
        let own = amumus();
        let rows = [
            (own.as_str(), 1, true),
            ("Illbeats", 1, false),
            ("Juggernaut", 1, false),
        ];
        let line = solve(&list(&rows, 0), &[named("DA_Braum19"), stranger(&[])]).unwrap();
        assert_eq!(guess(&line, 1), ("DA_Amumu19", true));
        assert_eq!(line.answers[0], Answer::default(), "it has a name");
    }

    #[test]
    fn twins_need_a_picture() {
        // Taric and Zac have the same two traits.
        let rows = [("Beach Pop", 1, false), ("Juggernaut", 1, false)];
        let traits = |id: &str| {
            let c = &FACTS.champions[FACTS.by_id[id]];
            c.traits
                .iter()
                .map(|&t| FACTS.traits[t].name.as_str())
                .collect::<Vec<_>>()
        };
        assert_eq!(traits("DA_Taric19"), traits("DA_Zac19"));
        let line = solve(&list(&rows, 0), &[stranger(&[])]).unwrap();
        assert!(!guess(&line, 0).1, "{line:?}");
        let near = [("DA_Taric19", 0.1), ("DA_Zac19", 0.7), ("DA_Jinx19", 0.8)];
        let line = solve(&list(&rows, 0), &[stranger(&near)]).unwrap();
        assert_eq!(
            guess(&line, 0),
            ("DA_Zac19", true),
            "whatever else it looks like"
        );
    }

    #[test]
    fn kda_counts_stars() {
        // Lillia has Bodyguard and K/DA, and two stars of it are only the second unit's.
        let own = amumus();
        let rows = [
            (own.as_str(), 1, true),
            ("K/DA", 2, false),
            ("Bodyguard", 1, false),
        ];
        let (one, mut two) = (stranger(&[]), stranger(&[]));
        two.star = Some(2);
        let line = solve(&list(&rows, 0), &[one, two]).unwrap();
        assert_eq!(guess(&line, 0), ("DA_Amumu19", true));
        assert_eq!(guess(&line, 1), ("DA_Lillia19", true));
    }

    #[test]
    fn kda_counts_the_best_star_of_each_champion() {
        let own = amumus();
        let rows = [
            (own.as_str(), 1, true),
            ("K/DA", 2, false),
            ("Bodyguard", 1, false),
        ];
        let lillia = |star| Member {
            star: Some(star),
            ..named("DA_Lillia19")
        };
        for copies in [[1, 2], [2, 1]] {
            let units = [lillia(copies[0]), lillia(copies[1]), stranger(&[])];
            let line = solve(&list(&rows, 0), &units).unwrap();
            assert_eq!(line.emblems, 0, "{copies:?}");
        }
    }

    #[test]
    fn a_count_past_the_champions_is_an_emblem() {
        let own = amumus();
        let emblems = |more: &[(&str, u8, bool)]| {
            let rows = [&[(own.as_str(), 1, true)], more].concat();
            let line = solve(&list(&rows, 0), &[stranger(&[])]).unwrap();
            assert_eq!(guess(&line, 0), ("DA_Amumu19", true));
            line.emblems
        };
        let (illbeats, kda) = (("Illbeats", 1, false), ("K/DA", 1, false));
        assert_eq!(emblems(&[illbeats]), 1);
        assert_eq!(emblems(&[kda]), 1, "a star too many");
        assert_eq!(emblems(&[illbeats, kda]), 2);
    }

    #[test]
    fn a_second_copy_counts_for_nothing_and_gets_no_name() {
        let own = amumus();
        let units = [named("DA_Amumu19"), stranger(&[("DA_Amumu19", 0.9)])];
        let line = solve(&list(&[(own.as_str(), 1, true)], 0), &units).unwrap();
        assert_eq!(line.answers[1], Answer::default());
        assert_eq!(line.emblems, 0);
    }

    #[test]
    fn collab_counts_the_champions_of_one_group() {
        // Taric is in some groups and his twin Zac in none.
        let rows = [
            ("Beach Pop", 1, false),
            ("Collab", 1, false),
            ("Juggernaut", 1, false),
        ];
        let line = solve(&list(&rows, 0), &[stranger(&[])]).unwrap();
        assert_eq!(guess(&line, 0), ("DA_Taric19", true));

        // Camille is in one of Taric's, and Kennen only in others.
        let emblems = |other: &str, theirs: [&str; 2]| {
            let [a, b] = theirs.map(|name| (name, 1, false));
            let rows = [rows[0], ("Collab", 2, false), rows[2], a, b];
            let units = [named("DA_Taric19"), named(other)];
            solve(&list(&rows, 0), &units).unwrap().emblems
        };
        assert_eq!(emblems("DA_Camille19", ["Rock", "Slayer"]), 0);
        assert_eq!(emblems("DA_Kennen19", ["Bodyguard", "True Damage"]), 1);
    }

    #[test]
    fn a_trait_left_out_comes_after_the_last_row() {
        // Both have Juggernaut, 1 of 2. Braum's Illbeats would stand before it and Taric's Beach
        // Pop, 1 of 3, after.
        let near = [("DA_Braum19", 0.8), ("DA_Taric19", 0.8)];
        let who = |shown: &str| {
            let line = solve(&list(&[(shown, 1, false)], 1), &[stranger(&near)]).unwrap();
            let (id, sure) = guess(&line, 0);
            (id.to_string(), sure)
        };
        assert_eq!(who("Juggernaut"), ("DA_Taric19".into(), true));
        assert_eq!(who("Illbeats"), ("DA_Braum19".into(), true));
    }

    #[test]
    fn a_list_the_names_dont_fit_says_nothing() {
        let rows = [("Beach Pop", 1, false), ("Juggernaut", 1, false)];
        assert_eq!(
            solve(&list(&rows, 0), &[named("DA_Braum19"), stranger(&[])]),
            None
        );
        let mut covered = list(&rows, 0);
        covered.rows.push(TraitRow::hidden());
        assert_eq!(solve(&covered, &[stranger(&[])]), None);
    }
}
