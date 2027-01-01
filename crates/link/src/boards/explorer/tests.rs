use buddy_set::STAR_COUNTED;

use super::super::LevelCell;
use super::super::testing::{Fielded, MadeUp};
use super::*;
use crate::held_by::{HeldBy, Holders};

fn unit(id: &str, star: u8) -> Term {
    Term::Unit {
        id: id.into(),
        star,
        exact: false,
    }
}

/// At just that star.
fn exactly(id: &str, star: u8) -> Term {
    Term::Unit {
        id: id.into(),
        star,
        exact: true,
    }
}

fn item(id: &str) -> Term {
    Term::Item {
        id: id.into(),
        on: None,
    }
}

fn held(id: &str, on: &str) -> Term {
    Term::Item {
        id: id.into(),
        on: Some(on.into()),
    }
}

fn component(id: &str) -> Term {
    Term::Component { id: id.into() }
}

fn step(id: &str, count: u32) -> Term {
    Term::Trait {
        id: id.into(),
        count,
    }
}

const ALL: &[u8] = &[1, 2, 3, 4, 5, 6, 7, 8];
const TOP: &[u8] = &[1, 2, 3, 4];
const BOTTOM: &[u8] = &[5, 6, 7, 8];
const FULL: &[&str] = &["blade", "edge", "slayer"];
const OTHER: &[&str] = &["blade", "edge", "whisper"];

/// `n` boards of the comp "Rock carry" at level 8.
fn rock(boards: &mut MadeUp, n: usize, places: &[u8], units: Fielded) {
    boards.add(n, "Rock carry", 8, places, units);
}

/// Whatever level they ended at.
fn explore(boards: &Boards, terms: &[Term]) -> Explored {
    boards.explore(terms, Levels::default()).unwrap()
}

fn count(boards: &Boards, terms: &[Term]) -> u32 {
    explore(boards, terms).boards
}

#[test]
fn it_counts_the_boards_that_have_every_term() {
    let mut b = MadeUp::default();
    rock(&mut b, 10, ALL, &[("carry*1", &[]), ("tank", &["edge"])]);
    rock(&mut b, 20, ALL, &[("carry", &["edge", "edge"])]);
    rock(&mut b, 40, ALL, &[("carry*3", &["blade"]), ("drum", &[])]);
    let b = b.boards();
    assert_eq!(count(&b, &[]), 70);
    let stars = [1, 2, 3].map(|star| count(&b, &[unit("carry", star)]));
    assert_eq!(stars, [70, 60, 40]);
    assert_eq!(count(&b, &[item("edge")]), 30);
    assert_eq!(count(&b, &[item("edge"), item("edge")]), 20);
    assert_eq!(count(&b, &[unit("carry", 2), item("blade")]), 40);
    assert_eq!(count(&b, &[item("edge"), item("blade")]), 0);
    assert_eq!(count(&b, &[step("Rock", 2)]), 40);
    // Nothing the boards or the catalog have.
    for term in [unit("gone", 1), item("gone"), step("Rock", 9)] {
        assert_eq!(count(&b, &[term]), 0);
    }
    let many = |n| b.explore(&vec![unit("carry", 1); n], Levels::default());
    assert!(many(6).is_ok());
    assert_eq!(many(7), Err(TooMany));
}

#[test]
fn components_ask_for_what_they_make() {
    let mut b = MadeUp::default();
    rock(&mut b, 10, TOP, &[("carry", &["blade"])]);
    rock(&mut b, 20, BOTTOM, &[("carry", &["slayer"])]);
    rock(&mut b, 40, ALL, &[("tank", &["gauntlet"])]);
    rock(&mut b, 80, ALL, &[("tank", &["jazz"])]);
    let b = b.boards();
    // Alone, anything it's part of but an emblem; a spatula only makes those.
    let bow = explore(&b, &[component("bow")]);
    assert_eq!(bow.boards, 30);
    let made: Vec<_> = bow.slams.iter().map(|s| s.item_id.as_str()).collect();
    assert_eq!(made, ["blade", "slayer"]);
    assert_eq!(bow.slams[0].holder.as_deref(), Some("carry"));
    assert_eq!(count(&b, &[component("sword")]), 20);
    assert_eq!(count(&b, &[component("spatula")]), 80);
    // Together, what they make of each other.
    assert_eq!(count(&b, &[component("bow"), component("rod")]), 10);
    let three = [component("bow"), component("rod"), component("glove")];
    let three = explore(&b, &three);
    assert_eq!(three.boards, 50);
    // They go together, so there is no board without just one of them.
    assert_eq!(three.without, [explore(&b, &[]).average; 3]);
    assert_eq!(count(&b, &[component("bow"), component("bow")]), 0);
}

/// A champion that only comes at level 9 is no better for being on boards that lived that long.
#[test]
fn what_comes_late_gets_no_credit_for_it() {
    let mut b = MadeUp::default();
    b.add(400, "c", 8, BOTTOM, &[("carry", FULL)]);
    b.add(200, "c", 9, TOP, &[("carry", FULL), ("legend", &[])]);
    b.add(200, "c", 9, TOP, &[("carry", FULL)]);
    let legend = explore(&b.boards(), &[unit("legend", 1)]);
    assert_eq!(legend.average, Some(4.5));
}

#[test]
fn a_traits_breakpoints_stand_side_by_side() {
    let mut b = MadeUp::default();
    let four: Fielded = &[("carry", &[]), ("cheap", &[]), ("drum", &[]), ("bass", &[])];
    rock(&mut b, 200, BOTTOM, &four[..2]);
    rock(&mut b, 200, ALL, &four[..3]);
    rock(&mut b, 200, TOP, four);
    let emblem: Fielded = &[("carry", &["rock"]), ("cheap", &[])];
    rock(&mut b, 200, ALL, emblem);
    let b = b.boards();
    let depths = |terms: &[Term]| explore(&b, terms).depths;

    let [rock] = &depths(&[step("Rock", 3)])[..] else {
        panic!("one trait typed")
    };
    assert_eq!((rock.picked, rock.without), (Some(3), Some(4.5)));
    // The emblem counts as one more, and a board is only at the breakpoint it reached.
    let steps: Vec<_> = rock.steps.iter().map(|s| (s.count, s.boards)).collect();
    assert_eq!(steps, [(2, 200), (3, 400), (4, 200)]);
    let averages: Vec<_> = rock.steps.iter().map(|s| s.average.unwrap()).collect();
    assert!(averages.is_sorted_by(|a, b| a > b), "{averages:?}");
    // Flipping to a depth gives the average it was shown with.
    for at in &rock.steps {
        let flipped = explore(&b, &[step("Rock", at.count)]);
        assert_eq!(flipped.average, at.average);
    }
    // With a champion, its own traits, but never the one nobody shares.
    let shown = depths(&[unit("cheap", 2)]);
    let shown: Vec<_> = shown.iter().map(|d| (&d.trait_id[..], d.picked)).collect();
    assert_eq!(shown, [("Rock", None)]);
}

/// A finished build is up against the champion's other finished builds: its boards without one do
/// worse, and that says nothing about which to build.
#[test]
fn builds_compare_with_the_champions_other_builds() {
    let mut b = MadeUp::default();
    rock(&mut b, 2000, &[1, 2, 3], &[("carry", FULL)]);
    rock(&mut b, 2000, &[3, 4, 5], &[("carry", OTHER)]);
    b.add(4000, "poor", 6, BOTTOM, &[("carry", &["blade"])]);
    let b = b.boards();
    let explored = explore(&b, &[unit("carry", 2)]);
    let [builds] = &explored.builds[..] else {
        panic!("one champion typed")
    };
    let usual = builds.average.unwrap();
    let [best, worst] = &builds.builds[..] else {
        panic!("two builds: {builds:?}")
    };
    assert_eq!(best.item_ids, ["blade", "edge", "slayer"]);
    assert!(best.average < usual && usual < worst.average, "{builds:?}");
    assert_eq!((best.boards, worst.boards), (2000, 2000));
    // What both have has nothing to do with it.
    let items: Vec<_> = builds.items.iter().map(|i| i.item_id.as_str()).collect();
    assert_eq!(items.first(), Some(&"slayer"));
    assert_eq!(items.last(), Some(&"whisper"));
}

#[test]
fn an_item_on_one_champion_asks_nothing_of_anothers_builds() {
    let mut b = MadeUp::default();
    rock(&mut b, 200, TOP, &[("carry", FULL), ("tank", FULL)]);
    let bare = ["edge", "slayer", "whisper"];
    rock(&mut b, 200, ALL, &[("carry", FULL), ("tank", &bare)]);
    let b = b.boards();
    let of_tank = |blade: Term| {
        let terms = [unit("carry", 2), unit("tank", 2), blade];
        explore(&b, &terms).builds.remove(1)
    };
    let pinned = of_tank(held("blade", "carry"));
    let builds: Vec<_> = pinned.builds.iter().map(|b| &b.item_ids[..]).collect();
    assert_eq!(builds, [FULL, &bare]);
    assert!(pinned.items.iter().any(|i| i.item_id == "blade"));
    // On whoever holds it, it's asked of whoever usually does.
    let anyones = of_tank(item("blade"));
    let builds: Vec<_> = anyones.builds.iter().map(|b| &b.item_ids[..]).collect();
    assert_eq!(builds, [FULL]);
    assert!(anyones.items.iter().all(|i| i.item_id != "blade"));
}

#[test]
fn a_comp_is_pictured_with_an_item_on_the_champion_it_was_asked_on() {
    let mut b = MadeUp::default();
    let usual = ["edge", "slayer", "whisper"];
    rock(&mut b, 60, ALL, &[("carry", FULL), ("tank", &usual)]);
    // More blades than the carry has, all told, but hardly a build with one.
    rock(&mut b, 70, ALL, &[("carry", FULL), ("tank", &["blade"; 2])]);
    rock(&mut b, 5, ALL, &[("carry", FULL), ("tank", FULL)]);
    let terms = [unit("carry", 2), held("blade", "carry")];
    let row = &explore(&b.boards(), &terms).comps[0].rows[0];
    let on = |id: &str| {
        let on = row.carriers.iter().find(|c| c.unit_id == id).unwrap();
        on.item_ids.clone()
    };
    assert_eq!(on("carry"), FULL);
    assert_eq!(on("tank"), usual);
}

#[test]
fn artifacts_and_radiants_are_listed_apart_best_first() {
    let mut b = MadeUp::default();
    let with = |item: &'static str| ["blade", "edge", item];
    rock(&mut b, 1000, ALL, &[("carry", FULL)]);
    rock(&mut b, 400, TOP, &[("carry", &with("fishbones"))]);
    rock(&mut b, 400, BOTTOM, &[("carry", &with("hydra"))]);
    rock(
        &mut b,
        400,
        TOP,
        &[("carry", &["edge", "slayer", "blade radiant"])],
    );
    // Too few to say.
    rock(
        &mut b,
        40,
        TOP,
        &[("carry", &["blade", "slayer", "edge radiant"])],
    );
    let b = b.boards();
    let ids = |on: &[ItemOn]| -> Vec<String> { on.iter().map(|i| i.item_id.clone()).collect() };

    let explored = explore(&b, &[unit("carry", 2)]);
    let UnitSpecial {
        artifacts,
        radiants,
        ..
    } = explored.special.as_ref().unwrap();
    assert_eq!(ids(&artifacts.items), ["fishbones", "hydra"]);
    assert_eq!(artifacts.items[0].boards, 400);
    let usual = artifacts.average.unwrap();
    assert!(artifacts.items[0].average < usual && usual < artifacts.items[1].average);
    assert_eq!(ids(&radiants.items), ["blade radiant"]);
    assert_eq!(radiants.average, artifacts.average);
    let crafted = ids(&explored.builds[0].items);
    assert!(
        crafted
            .iter()
            .all(|i| ["blade", "edge", "slayer"].contains(&&i[..]))
    );

    // No board has the item and what it was made into: the radiants are of them all.
    let held = &explore(&b, &[unit("carry", 2), item("blade")])
        .special
        .unwrap();
    assert_eq!(held.radiants, *radiants);
    assert_eq!(ids(&held.artifacts.items), ["fishbones", "hydra"]);
    // Nor what its components were.
    let made = [unit("carry", 2), component("bow"), component("rod")];
    let made = explore(&b, &made).special.unwrap();
    assert_eq!(made.radiants, *radiants);
}

/// Boards where "carry" does well whatever it holds, and "tank" badly but with "fishbones".
fn fishbones(n: usize) -> MadeUp {
    let with = ["blade", "edge", "fishbones"];
    let mut b = MadeUp::default();
    rock(&mut b, 10 * n, TOP, &[("carry", FULL)]);
    rock(&mut b, 2 * n, TOP, &[("carry", &with)]);
    rock(&mut b, 10 * n, BOTTOM, &[("tank", FULL)]);
    rock(&mut b, n, TOP, &[("tank", &with)]);
    b
}

#[test]
fn an_artifact_is_best_on_who_it_does_most_for() {
    let explored = explore(&fishbones(100).boards(), &[item("fishbones")]);
    let [held] = &explored.held[..] else {
        panic!("{:?}", explored.held)
    };
    let of = |h: &ItemHolder| (h.unit_id.clone(), h.boards);
    let holders: Vec<_> = held.holders.iter().map(of).collect();
    assert_eq!(holders, [("tank".into(), 100), ("carry".into(), 200)]);
    assert_eq!(held.boards, 300);
    let [tank, carry] = &held.holders[..] else {
        unreachable!()
    };
    // The champion that places best with it is the other one.
    assert!(carry.average < tank.average && tank.average < tank.usual);
    assert_eq!(tank.item_ids[0], "fishbones");
    // The same number as in the champion's own list.
    let its = &explore(&fishbones(100).boards(), &[unit("tank", 2)])
        .special
        .unwrap()
        .artifacts;
    assert_eq!(Some(its.items[0].average), tank.average);
    assert_eq!(its.average, tank.usual);
}

#[test]
fn a_tooltip_has_an_artifacts_best_as_a_search_for_it_does() {
    let boards = || fishbones(100).boards();
    let found = &explore(&boards(), &[item("fishbones")]).held[0].holders;
    let of = |h: &ItemHolder| HeldBy {
        unit_id: h.unit_id.clone(),
        count: h.boards,
        delta: h.average.unwrap() - h.usual.unwrap(),
    };
    let best = Holders::from([("fishbones".to_owned(), found.iter().map(of).collect())]);
    assert_eq!(boards().special_holders(), best);
    // Of every rank's, as there.
    let some = fishbones(4).boards().among(boards());
    assert_eq!(some.special_holders(), best);
}

#[test]
fn artifacts_are_asked_of_every_rank() {
    let few = || fishbones(4).boards();
    let terms = [unit("tank", 2)];
    assert!(
        explore(&few(), &terms)
            .special
            .unwrap()
            .artifacts
            .items
            .is_empty()
    );
    // Too few there for a best: who holds it most.
    let held = &explore(&few(), &[item("fishbones")]).held[0];
    assert_eq!(held.holders[0].unit_id, "carry");
    assert_eq!(held.holders[0].usual, None);

    let some = few().among(fishbones(100).boards());
    let explored = explore(&some, &terms);
    assert_eq!(explored.boards, 44);
    assert_eq!(explored.special.unwrap().artifacts.items[0].boards, 100);
    let held = &explore(&some, &[item("fishbones")]).held;
    assert_eq!((held.len(), held[0].boards), (1, 300));
    assert_eq!(held[0].holders[0].unit_id, "tank");

    // Too few for a best at any rank: still who holds it at them all.
    let some = fishbones(1).boards().among(fishbones(20).boards());
    let held = &explore(&some, &[item("fishbones")]).held;
    assert_eq!((held.len(), held[0].boards), (1, 60));
    let holders: Vec<_> = held[0].holders.iter().map(|h| h.boards).collect();
    assert_eq!(holders, [40, 20]);
    assert!(held[0].average.is_some() && held[0].holders[0].usual.is_none());
}

#[test]
fn an_artifact_goes_with_a_trait_and_final_levels() {
    let mut b = fishbones(100);
    let with = ["blade", "edge", "fishbones"];
    b.add(100, "Rock carry", 9, TOP, &[("tank", &with)]);
    let b = b.boards();
    let at = |level| {
        let levels = Levels {
            from: level,
            to: level,
        };
        b.explore(&[item("fishbones")], levels).unwrap()
    };
    let of = |explored: Explored| -> Vec<_> {
        let holders = explored.held.into_iter().flat_map(|h| h.holders);
        holders.map(|h| (h.unit_id, h.boards)).collect()
    };
    assert_eq!(of(at(8)), [("tank".into(), 100), ("carry".into(), 200)]);
    assert_eq!(of(at(9)), [("tank".into(), 100)]);
}

#[test]
fn radiant_gloves_are_a_radiant() {
    let mut b = MadeUp::default();
    rock(&mut b, 400, ALL, &[("carry", FULL)]);
    rock(&mut b, 100, ALL, &[("carry", &["DA_ThiefsGloves"])]);
    rock(&mut b, 100, TOP, &[("carry", &["DA_ThiefsGlovesRadiant"])]);
    let b = b.boards();
    let explored = explore(&b, &[unit("carry", 2)]);
    let gloves = explored.builds[0].builds.iter();
    let gloves: Vec<_> = gloves.filter(|b| b.item_ids.len() == 1).collect();
    assert_eq!((gloves.len(), gloves[0].boards), (1, 100));
    assert_eq!(gloves[0].item_ids, ["DA_ThiefsGloves"]);
    let special = explored.special.unwrap();
    let [radiant] = &special.radiants.items[..] else {
        panic!("{special:?}")
    };
    assert_eq!(
        (radiant.boards, &radiant.item_id[..]),
        (100, "DA_ThiefsGlovesRadiant")
    );
    assert!(Some(radiant.average) < special.radiants.average);
    let held = &explore(&b, &[item("DA_ThiefsGlovesRadiant")]).held[0];
    assert_eq!(held.holders[0].average, Some(radiant.average));
    assert_eq!(held.holders[0].usual, special.radiants.average);
}

#[test]
fn who_holds_an_item_and_who_carries_a_trait() {
    let mut b = MadeUp::default();
    let rockers = [("cheap", &["blade"][..]), ("drum", &[])];
    rock(
        &mut b,
        90,
        ALL,
        &[("carry", FULL), rockers[1], ("bass", &[])],
    );
    rock(&mut b, 30, ALL, &[("tank", FULL), rockers[0], rockers[1]]);
    let b = b.boards();
    let holders = |of: &[ItemHolder]| -> Vec<(String, u32)> {
        let each = of.iter().map(|h| (h.unit_id.clone(), h.boards));
        each.collect()
    };
    let slayer = explore(&b, &[item("slayer")]);
    assert_eq!(
        holders(&slayer.held[0].holders),
        [("carry".into(), 90), ("tank".into(), 30)]
    );
    // What was typed comes first.
    let build = &slayer.held[0].holders[0].item_ids;
    assert_eq!(build, &["slayer", "blade", "edge"]);
    let carries = explore(&b, &[step("Rock", 3)]).carries;
    assert_eq!(holders(&carries), [("carry".into(), 90)]);
}

#[test]
fn comps_come_best_first_at_the_depth_they_are_played_to() {
    let mut b = MadeUp::default();
    let three: Fielded = &[("carry", FULL), ("cheap", &[]), ("drum", &[])];
    rock(&mut b, 300, TOP, three);
    rock(&mut b, 100, ALL, &three[..2]);
    b.add(
        400,
        "Jazz tank",
        8,
        BOTTOM,
        &[("carry", &[]), ("tank", FULL)],
    );
    let b = b.boards();
    let explored = explore(&b, &[unit("carry", 2)]);
    let [all] = &explored.comps[..] else {
        panic!("one group: {:?}", explored.comps)
    };
    assert!(all.without.is_empty());
    let first = &all.rows[0];
    assert_eq!((&first.name[..], first.boards), ("Rock carry", 300));
    let depth = first.depth.as_ref().map(|d| (&d.trait_id[..], d.count));
    assert_eq!(depth, Some(("Rock", 3)));
    assert_eq!(first.carriers[0].unit_id, "carry");
    assert_eq!(first.carriers[0].item_ids, FULL);
    assert_eq!(first.unit_ids, ["cheap", "drum"]);
    assert_eq!(first.level, 8);
    let averages: Vec<_> = all.rows.iter().map(|r| r.average).collect();
    assert!(averages.is_sorted(), "{averages:?}");
}

/// The board played most reaches the trait with an emblem, which the player may not have.
#[test]
fn a_comp_is_pictured_reaching_a_trait_without_an_emblem() {
    let mut b = MadeUp::default();
    rock(&mut b, 60, ALL, &[("carry", &["rock"]), ("cheap", &[])]);
    let bare: Fielded = &[("carry", FULL), ("cheap", &[]), ("drum", &[])];
    rock(&mut b, 30, ALL, bare);
    let row = &explore(&b.boards(), &[step("Rock", 3)]).comps[0].rows[0];
    assert_eq!((row.boards, &row.carriers[0].unit_id[..]), (90, "carry"));
    assert_eq!(row.unit_ids, ["cheap", "drum"]);
}

/// Too few boards for a comp: the comps with a term less, and which one that is.
#[test]
fn a_rare_mix_shows_the_comps_without_a_term() {
    let mut b = MadeUp::default();
    rock(&mut b, 300, TOP, &[("carry", FULL), ("cheap", &[])]);
    rock(&mut b, 5, ALL, &[("carry", FULL), ("tank", &["jazz"])]);
    b.add(200, "Jazz tank", 8, ALL, &[("tank", &["jazz"])]);
    let terms = [unit("carry", 2), item("jazz")];
    let explored = explore(&b.boards(), &terms);
    assert_eq!((explored.boards, explored.average), (5, None));
    let groups = explored.comps.iter();
    let groups: Vec<_> = groups
        .map(|g| (&g.without[..], &g.rows[0].name[..]))
        .collect();
    assert_eq!(groups, [(&[1][..], "Rock carry"), (&[0], "Jazz tank")]);
}

/// Components are left out together, so every one of them is named.
#[test]
fn comps_without_the_components_name_each_of_them() {
    let mut b = MadeUp::default();
    rock(&mut b, 300, TOP, &[("carry", FULL), ("cheap", &[])]);
    rock(&mut b, 5, ALL, &[("carry", FULL), ("tank", &["jazz"])]);
    b.add(200, "Jazz tank", 8, ALL, &[("tank", &["jazz"])]);
    let terms = [component("spatula"), unit("carry", 2), component("sword")];
    let groups = explore(&b.boards(), &terms).comps;
    let without: Vec<_> = groups.iter().map(|g| &g.without[..]).collect();
    assert_eq!(without, [&[0, 2][..], &[1]]);
}

#[test]
fn the_average_without_a_term_is_none_on_too_few_boards() {
    let mut b = MadeUp::default();
    rock(&mut b, 5, ALL, &[("carry", &["edge"])]);
    rock(&mut b, 20, ALL, &[("tank", &["edge"])]);
    let without = explore(&b.boards(), &[unit("carry", 2), item("edge")]).without;
    assert!(without[0].is_some() && without[1].is_none(), "{without:?}");
}

/// With a term left out too: the champion who wears it is pictured with it.
#[test]
fn components_that_only_make_one_item_are_that_item() {
    let mut b = MadeUp::default();
    let worn: Fielded = &[
        ("carry", &["edge", "slayer", "whisper"]),
        ("drum", &["blade"]),
    ];
    rock(&mut b, 100, ALL, worn);
    rock(&mut b, 5, ALL, &[("legend", &["blade"])]);
    let b = b.boards();
    let comps = |made: &[Term]| explore(&b, &[made, &[unit("legend", 1)]].concat()).comps;
    let of_components = comps(&[component("bow"), component("rod")]);
    assert_eq!(of_components[0].without, [2]);
    let carriers = of_components[0].rows[0].carriers.iter();
    let blade: Vec<_> = carriers.filter(|c| c.item_ids == ["blade"]).collect();
    assert_eq!(blade[0].unit_id, "drum");
    assert_eq!(of_components[0].rows, comps(&[item("blade")])[0].rows);
}

#[test]
fn what_goes_with_the_terms_is_no_term_and_no_seven_cost() {
    let mut b = MadeUp::default();
    let all: Fielded = &[("carry", FULL), ("cheap", &[]), ("baron*1", &[])];
    rock(&mut b, 100, TOP, all);
    rock(&mut b, 100, ALL, &[("carry", OTHER), ("tank", &[])]);
    let with = explore(&b.boards(), &[unit("carry", 2)]);
    let units: Vec<_> = with.units.iter().map(|u| u.unit_id.as_str()).collect();
    assert_eq!(units, ["cheap", "tank"]);
    // On every board already, or only on those of the other comp.
    let items: Vec<_> = with.items.iter().map(|i| i.item_id.as_str()).collect();
    assert_eq!(items, ["slayer", "whisper"]);
}

const LATE: Fielded = &[("carry*3", FULL)];
const SOON: Fielded = &[("carry", FULL)];

/// One comp that rerolls and one that levels, as good as each other over all.
fn two_comps() -> Boards {
    let mut b = MadeUp::default();
    b.add(400, "reroll", 8, &[3], LATE);
    b.add(200, "reroll", 7, &[6], SOON);
    b.add(200, "levels", 8, &[7], &[("tank", FULL)]);
    b.add(400, "levels", 9, &[2, 3], &[("tank", FULL)]);
    b.boards()
}

/// Only some levels: a comp is its boards there, so one that needs a level more drops behind.
#[test]
fn a_comp_averages_what_its_boards_at_the_levels_asked_for_do() {
    let b = two_comps();
    let comps = |from, to| -> Vec<(String, f64, u32)> {
        let explored = b.explore(&[], Levels { from, to }).unwrap();
        let rows = explored.comps.into_iter().flat_map(|g| g.rows);
        rows.map(|r| (r.name, r.average, r.boards)).collect()
    };
    let reroll = |average, boards| ("reroll".to_owned(), average, boards);
    let levels = |average, boards| ("levels".to_owned(), average, boards);
    assert_eq!(comps(0, 255), [reroll(4.0, 600), levels(4.0, 600)]);
    assert_eq!(comps(0, 8), [reroll(4.0, 600), levels(7.0, 200)]);
    assert_eq!(comps(8, 8), [reroll(3.0, 400), levels(7.0, 200)]);
    assert_eq!(comps(9, 9), [levels(2.5, 400)]);
    assert!(comps(10, 255).is_empty());
}

/// Whatever the grid shows is what asking for that level and star answers.
#[test]
fn every_cell_of_the_grid_is_an_answer_of_its_own() {
    let mut b = MadeUp::default();
    for (level, places) in [(7, BOTTOM), (8, ALL), (9, TOP)] {
        b.add(300, "c", level, places, &[("carry*3", FULL), ("tank", &[])]);
        b.add(200, "c", level, BOTTOM, &[("carry", FULL)]);
        b.add(100, "d", level, ALL, &[("carry", OTHER), ("tank", &[])]);
    }
    // Two stars beside one: its best is what counts.
    b.add(50, "c", 8, ALL, &[("carry*1", &[]), ("carry", FULL)]);
    let b = b.boards();
    for others in [vec![], vec![unit("tank", 2)], vec![held("slayer", "carry")]] {
        let mut terms = others.clone();
        terms.push(unit("carry", 2));
        let grid = explore(&b, &terms).levels;
        assert_eq!(grid.unit_id.as_deref(), Some("carry"));
        let stars: Vec<_> = grid.stars.iter().map(|r| r.star).collect();
        assert_eq!(stars, [3, 2]);
        let mut rows = vec![(unit("carry", 2), &grid.all)];
        rows.extend(
            grid.stars
                .iter()
                .map(|r| (exactly("carry", r.star), &r.cells)),
        );
        for (term, cells) in rows {
            let mut terms = others.clone();
            terms.push(term);
            for (levels, cell) in Levels::EACH.iter().zip(cells) {
                let asked = b.explore(&terms, *levels).unwrap();
                assert_eq!((asked.average, asked.boards), (cell.average, cell.boards));
                // The grid stays as it is, whichever of its levels are picked.
                assert_eq!(asked.levels.all.len(), 4);
            }
        }
        let boards = |cells: &[LevelCell]| cells.iter().map(|c| c.boards).sum::<u32>();
        let by_star: u32 = grid.stars.iter().map(|r| boards(&r.cells)).sum();
        assert_eq!(by_star, boards(&grid.all));
    }
    // No champion, no stars.
    let all = explore(&b, &[]).levels;
    assert_eq!((all.unit_id, all.stars.len()), (None, 0));
    assert_eq!(all.all[3], LevelCell::default());
}

#[test]
fn a_champion_can_be_asked_for_at_one_star_and_with_what_it_holds() {
    let mut b = MadeUp::default();
    rock(&mut b, 40, ALL, &[("carry*1", &[]), ("tank", &["edge"])]);
    rock(
        &mut b,
        20,
        ALL,
        &[("carry", &["edge", "edge"]), ("tank", &[])],
    );
    rock(&mut b, 10, ALL, &[("carry*3", &["edge"])]);
    rock(&mut b, 5, ALL, &[("carry*4", &[])]);
    let b = b.boards();
    let stars = [1, 2, 3].map(|star| count(&b, &[exactly("carry", star)]));
    assert_eq!(stars, [40, 20, 15]);
    assert_eq!(count(&b, &[item("edge")]), 70);
    assert_eq!(count(&b, &[held("edge", "carry")]), 30);
    assert_eq!(
        count(&b, &[held("edge", "carry"), held("edge", "carry")]),
        20
    );
    assert_eq!(count(&b, &[unit("carry", 3), held("edge", "carry")]), 10);
    assert_eq!(count(&b, &[held("edge", "tank")]), 40);
    assert_eq!(count(&b, &[held("edge", "gone")]), 0);
}

/// Terms saved or sent before stars could be exact and items could have a holder.
#[test]
fn a_term_says_only_what_it_needs_to() {
    let terms = r#"[{"kind":"unit","id":"carry","star":2},{"kind":"item","id":"edge"}]"#;
    let terms: Vec<Term> = serde_json::from_str(terms).unwrap();
    assert_eq!(terms, [unit("carry", 2), item("edge")]);
}

fn only(any: &[Term]) -> Filter {
    Filter {
        any: any.iter().cloned().map(with).collect(),
    }
}

fn with(term: Term) -> Choice {
    all(vec![(term, false)])
}

fn not(term: Term) -> Choice {
    all(vec![(term, true)])
}

/// All of these, each a term and whether it's left out.
fn all(parts: Vec<(Term, bool)>) -> Choice {
    let part = |(term, without)| Part { term, without };
    Choice {
        all: parts.into_iter().map(part).collect(),
    }
}

fn without(term: Term) -> Filter {
    let any = vec![not(term)];
    Filter { any }
}

fn table(boards: &Boards, filters: &[Filter]) -> Table {
    boards.table(filters, Levels::default()).unwrap()
}

fn find<'a>(rows: &'a [TableRow], id: &str, at: Option<u8>) -> Option<&'a TableRow> {
    rows.iter().find(|r| r.id == id && r.at == at)
}

#[test]
fn filters_go_together_and_each_takes_any_of_its_choices() {
    let mut b = MadeUp::default();
    rock(&mut b, 10, ALL, &[("carry", &["edge"]), ("tank", &[])]);
    rock(&mut b, 20, ALL, &[("carry", &["blade"]), ("bass", &[])]);
    rock(&mut b, 40, ALL, &[("carry*1", &[]), ("legend*1", &[])]);
    rock(&mut b, 80, ALL, &[("tank", &["edge", "edge"])]);
    let b = b.boards();
    let count = |filters: &[Filter]| table(&b, filters).total.boards;
    let carry = only(&[unit("carry", 1)]);
    assert_eq!(count(&[]), 150);
    assert_eq!(count(std::slice::from_ref(&carry)), 70);
    let either = only(&[unit("bass", 1), unit("legend", 1)]);
    assert_eq!(count(std::slice::from_ref(&either)), 60);
    assert_eq!(count(&[either, without(unit("legend", 1))]), 20);
    let neither = [without(unit("tank", 1)), without(item("blade"))];
    assert_eq!(count(&[&[carry.clone()][..], &neither].concat()), 40);
    assert_eq!(count(&[carry, without(held("edge", "carry"))]), 60);
    // One can be with something or without something else, and without either isn't without both.
    let of = |any: Vec<Choice>| count(&[Filter { any }]);
    let [carry, tank] = [unit("carry", 1), unit("tank", 1)];
    assert_eq!(of(vec![with(item("blade")), not(carry.clone())]), 100);
    assert_eq!(of(vec![not(carry.clone()), not(tank)]), 140);
    assert_eq!(of(vec![with(carry.clone()), not(carry.clone())]), 150);
    // A choice can be a champion with one item and not another.
    let [edge, blade] = ["edge", "blade"].map(|id| held(id, "carry"));
    let bare = || all(vec![(carry.clone(), false), (blade.clone(), true)]);
    assert_eq!(of(vec![bare()]), 50);
    assert_eq!(of(vec![bare(), with(unit("bass", 1))]), 70);
    let edged = all(vec![
        (carry.clone(), false),
        (edge, false),
        (blade.clone(), true),
    ]);
    assert_eq!(of(vec![edged.clone(), with(unit("legend", 1))]), 50);
    // It is within the same without the item, so that's all of the two.
    assert_eq!(of(vec![edged, bare()]), 50);
    let twice = || (held("edge", "tank"), false);
    assert_eq!(
        of(vec![all(vec![twice(), twice()]), not(unit("tank", 1))]),
        140
    );
    // Twice is two of it, and what no board has leaves none, or all of them.
    assert_eq!(count(&[only(&[item("edge")]), only(&[item("edge")])]), 80);
    // But not of what is left out, or of one that takes something else too.
    let no_edge = without(item("edge"));
    assert_eq!(count(&[no_edge.clone(), no_edge]), 60);
    let either = [item("edge"), item("blade")];
    let other_way = [item("blade"), item("edge")];
    assert_eq!(count(&[only(&either), only(&either)]), 110);
    assert_eq!(count(&[only(&either), only(&other_way)]), 110);
    assert_eq!(count(&[only(&[unit("gone", 1)])]), 0);
    assert_eq!(count(&[without(unit("gone", 1))]), 150);
    // One with nothing in it asks nothing.
    assert_eq!(count(&[only(&[])]), 150);
    let many = vec![only(&[item("edge")]); 17];
    assert_eq!(b.table(&many, Levels::default()), Err(TooManyFilters));
}

#[test]
fn the_same_boards_are_the_same_answer_however_they_are_asked_for() {
    let mut b = MadeUp::default();
    rock(&mut b, 40, &[1], &[("carry*3", FULL), ("tank", &["edge"])]);
    rock(
        &mut b,
        80,
        BOTTOM,
        &[("carry", OTHER), ("bass*3", &["edge"])],
    );
    rock(&mut b, 90, BOTTOM, &[("carry*1", OTHER), ("drum", &[])]);
    rock(&mut b, 50, BOTTOM, &[("tank", FULL), ("drum", &["blade"])]);
    let b = b.boards();
    let out = [unit("bass", 1), unit("drum", 1), item("whisper")];
    let [bass, drum, whisper] = out.map(without);
    let carry = only(&[unit("carry", 1)]);
    let together = [&carry, &bass, &drum, &whisper].map(Clone::clone);
    let expected = table(&b, &together);
    assert_eq!(expected.total.boards, 40);
    // Added up from many parts it could be better than first.
    assert!(expected.total.adjusted >= Some(1.0));
    let more = without(unit("bass", 2));
    for filters in [
        vec![
            whisper.clone(),
            more,
            bass.clone(),
            carry.clone(),
            drum.clone(),
        ],
        vec![drum.clone(), drum, bass, whisper, carry],
    ] {
        assert_eq!(table(&b, &filters), expected);
    }
    // A term that another in the same filter takes in changes nothing.
    let either = table(&b, &[only(&[unit("carry", 1), unit("carry", 2)])]);
    assert_eq!(either, table(&b, &[only(&[unit("carry", 1)])]));
}

#[test]
fn an_item_is_on_who_holds_it_on_the_most_boards() {
    let mut b = MadeUp::default();
    // Too many boards to guess from a few of them, and held twice is still one board.
    for _ in 0..700 {
        rock(&mut b, 10, ALL, &[("tank", &["edge"]), ("carry", &[])]);
        rock(&mut b, 1, ALL, &[("tank", &[]), ("carry", &["edge"])]);
    }
    rock(
        &mut b,
        6400,
        ALL,
        &[("tank", &[]), ("carry", &["edge", "edge"])],
    );
    let all = table(&b.boards(), &[]);
    let edge = find(&all.items, "edge", None).unwrap();
    assert_eq!(edge.holder.as_deref(), Some("carry"));
}

#[test]
fn an_items_holders_are_told_by_what_it_adds_not_how_they_place() {
    let b = fishbones(100).boards();
    let bones = only(&[item("fishbones")]);
    let gain = |h: &HolderRow| h.with - h.without;
    let holders = |filters: &[Filter]| {
        let mut rows = table(&b, filters).holders;
        rows.sort_by(|x, y| gain(x).total_cmp(&gain(y)));
        rows
    };
    let both = holders(std::slice::from_ref(&bones));
    let [tank, carry] = &both[..] else {
        panic!("{both:?}")
    };
    assert_eq!([&tank.unit_id[..], &carry.unit_id], ["tank", "carry"]);
    assert_eq!((tank.boards, carry.boards), (100, 200));
    assert!((tank.share - 1.0 / 11.0).abs() < 1e-9);
    // The carry still places best with it.
    assert!(gain(tank) < -0.1 && gain(carry).abs() < 0.05 && carry.with < tank.with);

    // Beside a filter, only those games; with two items, whoever holds them both.
    let one = holders(&[bones.clone(), only(&[unit("tank", 2)])]);
    assert_eq!((one.len(), &one[0].unit_id[..]), (1, "tank"));
    // What's asked of the champion itself is weighed as any other filter: one more that every game
    // passes adds nothing to what the item does.
    let star = Term::Unit {
        id: "tank".into(),
        star: 2,
        exact: true,
    };
    let (star, passed) = (only(&[star]), without(unit("nobody", 1)));
    let starred = holders(&[bones.clone(), star.clone()]);
    let more = holders(&[bones.clone(), star, passed]);
    assert!(
        (gain(&starred[0]) - gain(&more[0])).abs() < 0.02,
        "{starred:?} {more:?}"
    );
    let two = holders(&[bones.clone(), only(&[item("blade")])]);
    assert_eq!(two, both);
    assert_eq!(holders(&[bones.clone(), bones.clone()]), []);
    // Held by someone, left out or one of two, it says nothing of who should.
    for filter in [
        only(&[held("fishbones", "tank")]),
        without(item("fishbones")),
        only(&[item("fishbones"), item("edge")]),
        only(&[unit("tank", 2)]),
    ] {
        assert_eq!(holders(&[filter]), []);
    }
}

#[test]
fn an_emblem_and_thiefs_gloves_have_holders_too() {
    let mut b = MadeUp::default();
    // As many items on every board, so they compare.
    rock(&mut b, 200, BOTTOM, &[("tank", FULL)]);
    rock(&mut b, 100, TOP, &[("tank", &["blade", "edge", "jazz"])]);
    rock(&mut b, 200, BOTTOM, &[("carry", FULL)]);
    let gloved: Fielded = &[("carry", &["DA_ThiefsGloves"]), ("bass", &["edge", "edge"])];
    rock(&mut b, 100, TOP, gloved);
    let b = b.boards();
    for (id, holder) in [("jazz", "tank"), ("DA_ThiefsGloves", "carry")] {
        let [row] = &table(&b, &[only(&[item(id)])]).holders[..] else {
            panic!("{id}")
        };
        assert_eq!((&row.unit_id[..], row.boards), (holder, 100));
        assert!(row.with < row.without);
    }
}

#[test]
fn a_table_says_how_everything_really_placed() {
    let mut b = MadeUp::default();
    rock(
        &mut b,
        20,
        &[1, 3],
        &[("carry*3", &["blade"]), ("tank", &[])],
    );
    rock(
        &mut b,
        20,
        &[4, 8],
        &[("carry*1", &["edge"]), ("tank", &[])],
    );
    // A 7-cost is listed as any other is.
    b.add(
        20,
        "late",
        9,
        &[1],
        &[("carry", &[]), ("baron*1", &["edge"])],
    );
    b.add(4, "late", 9, &[1], &[("carry", &[]), ("bass", &[])]);
    let b = b.boards();
    let all = table(&b, &[only(&[unit("carry", 1)])]);
    assert_eq!(all.total.boards, 64);
    let tank = find(&all.stars, "tank", Some(2)).unwrap().finishes;
    assert_eq!((tank.boards, tank.average), (40, Some(4.0)));
    assert_eq!((tank.top4, tank.win), (0.75, 0.25));
    let baron = find(&all.stars, "baron", Some(1)).unwrap().finishes;
    assert_eq!((baron.boards, baron.average), (20, Some(1.0)));
    assert_eq!(find(&all.stars, "bass", Some(2)), None);
    let stars = [1, 2, 3].map(|s| find(&all.stars, "carry", Some(s)).unwrap().finishes.average);
    assert_eq!(stars, [Some(6.0), Some(1.0), Some(2.0)]);
    let edge = find(&all.items, "edge", None).unwrap();
    assert_eq!(
        (edge.finishes.boards, edge.finishes.average),
        (40, Some(3.5))
    );
    assert!(edge.holder.is_some());
    // On the champion asked for alone.
    let [on] = &all.held[..] else {
        panic!("{:?}", all.held)
    };
    assert_eq!(on.unit_id, "carry");
    assert_eq!(find(&on.rows, "edge", None).unwrap().finishes.boards, 20);
    let comps: Vec<_> = all.comps.iter().map(|c| c.finishes.boards).collect();
    assert_eq!(comps, [40, 24]);
    let levels: Vec<_> = all.levels.iter().map(|l| l.boards).collect();
    assert_eq!(levels, [0, 40, 24, 0]);
    // The levels stay whole when one is picked.
    let late = b.table(&[], Levels { from: 9, to: 9 }).unwrap();
    assert_eq!(late.total.boards, 24);
    assert_eq!(late.levels, all.levels);
}

#[test]
fn boards_of_no_comp_are_counted_together() {
    let mut b = MadeUp::default();
    rock(&mut b, 30, TOP, &[("carry", FULL)]);
    b.add(20, "", 8, BOTTOM, &[("tank", &[])]);
    let shown = table(&b.boards(), &[]);
    let boards = |key| find(&shown.comps, key, None).unwrap().finishes.boards;
    assert_eq!((boards("Rock carry"), boards("")), (30, 20));
    let each: u32 = shown.comps.iter().map(|c| c.finishes.boards).sum();
    assert_eq!(each, shown.total.boards);
}

/// The same boards are the same estimate whichever way they're asked for.
#[test]
fn a_table_and_a_search_agree() {
    let mut b = MadeUp::default();
    rock(&mut b, 60, TOP, &[("carry", FULL), ("tank", &["edge"])]);
    rock(&mut b, 80, ALL, &[("carry", OTHER), ("bass", &["edge"])]);
    rock(&mut b, 90, BOTTOM, &[("tank", OTHER), ("bass", &[])]);
    b.add(70, "late", 9, TOP, &[("carry", FULL), ("legend*1", &[])]);
    let b = b.boards();
    let asked = [unit("carry", 1)];
    let all = table(&b, &[only(&asked)]);
    assert_eq!(all.total.adjusted, explore(&b, &asked).average);
    let also = |more: Term| explore(&b, &[asked[0].clone(), more]).average;
    let adjusted = |rows: &[TableRow], id: &str, at| find(rows, id, at).unwrap().finishes.adjusted;
    assert_eq!(
        adjusted(&all.stars, "bass", Some(2)),
        also(exactly("bass", 2))
    );
    assert_eq!(
        adjusted(&all.stars, "legend", Some(1)),
        also(exactly("legend", 1))
    );
    assert_eq!(adjusted(&all.items, "slayer", None), also(item("slayer")));
    let on = &all.held[0].rows;
    assert_eq!(adjusted(on, "slayer", None), also(held("slayer", "carry")));
    assert_eq!(
        adjusted(&all.traits, "Rock", Some(2)),
        also(step("Rock", 2))
    );
}

/// What a row says is what its **With** answers: planner/explorer/cards.ts `withTerm`.
#[test]
fn a_row_says_what_a_filter_for_it_would() {
    let mut b = MadeUp::default();
    rock(&mut b, 60, TOP, &[("carry*3", FULL), ("tank", &["edge"])]);
    rock(&mut b, 80, ALL, &[("carry", OTHER), ("bass*3", &["edge"])]);
    rock(&mut b, 90, BOTTOM, &[("carry*1", OTHER), ("bass", &[])]);
    rock(&mut b, 50, BOTTOM, &[("tank", FULL), ("drum", &["blade"])]);
    let late: Fielded = &[("carry", FULL), ("legend*1", &["edge"]), ("tank*3", &[])];
    b.add(70, "late", 9, TOP, late);
    let b = b.boards();
    let any = |id| only(&[unit(id, 1)]);
    let asked = [
        vec![],
        vec![any("carry")],
        vec![any("carry"), any("tank")],
        vec![only(&[unit("carry", 2)]), only(&[held("edge", "carry")])],
        vec![only(&[unit("carry", 1), unit("tank", 1)])],
        vec![any("carry"), only(&[item("edge")])],
        vec![any("carry"), only(&[item("edge"), item("blade")])],
        vec![any("carry"), without(unit("bass", 1))],
        vec![Filter {
            any: vec![with(unit("carry", 2)), not(item("edge"))],
        }],
        vec![Filter {
            any: vec![
                all(vec![
                    (unit("carry", 2), false),
                    (held("edge", "carry"), true),
                ]),
                with(unit("tank", 3)),
            ],
        }],
    ];
    let mut rows = 0;
    for filters in asked {
        let shown = table(&b, &filters);
        let mut check = |row: &TableRow, term: Term| {
            let mut with = filters.clone();
            let same = |f: &Filter| match (&f.any[..], &term) {
                ([one], Term::Unit { id: other, .. }) => {
                    let is = |p: &Part| matches!(&p.term, Term::Unit { id, .. } if id == other);
                    one.all.iter().any(|p| !p.without && is(p))
                }
                _ => false,
            };
            match with.iter().position(same) {
                Some(at) => with[at] = only(&[term]),
                None => with.push(only(&[term])),
            }
            let after = table(&b, &with).total;
            assert_eq!(
                row.finishes, after,
                "{} {:?} of {filters:?}",
                row.id, row.at
            );
            rows += 1;
        };
        for row in &shown.stars {
            check(row, exactly(&row.id, row.at.unwrap()));
        }
        // The same item again is two of it, so one asked for isn't listed.
        let is_asked = |on: Option<&str>, id: &str| {
            let term = on.map_or_else(|| item(id), |on| held(id, on));
            filters.contains(&only(&[term]))
        };
        for row in shown.items.iter().filter(|r| !is_asked(None, &r.id)) {
            check(row, item(&row.id));
        }
        for HeldRows { unit_id, rows } in &shown.held {
            for row in rows.iter().filter(|r| !is_asked(Some(unit_id), &r.id)) {
                check(row, held(&row.id, unit_id));
            }
        }
        for row in &shown.traits {
            check(row, step(&row.id, row.at.unwrap().into()));
        }
    }
    assert!(rows > 80, "{rows}");
}

#[test]
fn a_trait_can_count_its_champions_stars() {
    let mut b = MadeUp::default();
    rock(&mut b, 10, ALL, &[("star*2", &[]), ("idol*1", &[])]);
    rock(&mut b, 20, ALL, &[("star*3", &["stars"]), ("idol*1", &[])]);
    // Of two copies, the best.
    rock(&mut b, 40, ALL, &[("star*1", &[]), ("star*3", &[])]);
    rock(&mut b, 80, ALL, &[("star*1", &[]), ("idol*1", &[])]);
    let b = b.boards();
    let counts = [3, 5].map(|n| count(&b, &[step(STAR_COUNTED, n)]));
    assert_eq!(counts, [50, 20]);
}
