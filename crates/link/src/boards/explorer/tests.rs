use super::super::testing::{Fielded, Sample};
use super::*;

fn unit(id: &str, star: u8) -> Term {
    Term::Unit {
        id: id.into(),
        star,
    }
}

fn item(id: &str) -> Term {
    Term::Item { id: id.into() }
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
fn rock(boards: &mut Sample, n: usize, places: &[u8], units: Fielded) {
    boards.add(n, "Rock carry", 8, places, units);
}

fn count(boards: &Boards, terms: &[Term]) -> u32 {
    boards.explore(terms).unwrap().boards
}

#[test]
fn it_counts_the_boards_that_have_every_term() {
    let mut b = Sample::default();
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
    assert!(b.explore(&vec![unit("carry", 1); 6]).is_ok());
    assert_eq!(b.explore(&vec![unit("carry", 1); 7]), Err(TooMany));
}

#[test]
fn components_ask_for_what_they_make() {
    let mut b = Sample::default();
    rock(&mut b, 10, TOP, &[("carry", &["blade"])]);
    rock(&mut b, 20, BOTTOM, &[("carry", &["slayer"])]);
    rock(&mut b, 40, ALL, &[("tank", &["gauntlet"])]);
    rock(&mut b, 80, ALL, &[("tank", &["jazz"])]);
    let b = b.boards();
    // Alone, anything it's part of but an emblem; a spatula only makes those.
    let bow = b.explore(&[component("bow")]).unwrap();
    assert_eq!(bow.boards, 30);
    let made: Vec<_> = bow.slams.iter().map(|s| s.item_id.as_str()).collect();
    assert_eq!(made, ["blade", "slayer"]);
    assert_eq!(bow.slams[0].holder.as_deref(), Some("carry"));
    assert_eq!(count(&b, &[component("sword")]), 20);
    assert_eq!(count(&b, &[component("spatula")]), 80);
    // Together, what they make of each other.
    assert_eq!(count(&b, &[component("bow"), component("rod")]), 10);
    let three = [component("bow"), component("rod"), component("glove")];
    let three = b.explore(&three).unwrap();
    assert_eq!(three.boards, 50);
    // They go together, so there is no board without just one of them.
    assert_eq!(three.without, [Some(4.5); 3]);
    assert_eq!(count(&b, &[component("bow"), component("bow")]), 0);
}

/// A champion that only comes at level 9 is no better for being on boards that lived that long.
#[test]
fn what_comes_late_gets_no_credit_for_it() {
    let mut b = Sample::default();
    b.add(400, "c", 8, BOTTOM, &[("carry", FULL)]);
    b.add(200, "c", 9, TOP, &[("carry", FULL), ("legend", &[])]);
    b.add(200, "c", 9, TOP, &[("carry", FULL)]);
    let legend = b.boards().explore(&[unit("legend", 1)]).unwrap();
    assert_eq!(legend.average, Some(4.5));
}

#[test]
fn a_traits_breakpoints_stand_side_by_side() {
    let mut b = Sample::default();
    let four: Fielded = &[("carry", &[]), ("cheap", &[]), ("drum", &[]), ("bass", &[])];
    rock(&mut b, 200, BOTTOM, &four[..2]);
    rock(&mut b, 200, ALL, &four[..3]);
    rock(&mut b, 200, TOP, four);
    let emblem: Fielded = &[("carry", &["rock"]), ("cheap", &[])];
    rock(&mut b, 200, ALL, emblem);
    let b = b.boards();
    let depths = |terms: &[Term]| b.explore(terms).unwrap().depths;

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
        let flipped = b.explore(&[step("Rock", at.count)]).unwrap();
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
    let mut b = Sample::default();
    rock(&mut b, 2000, &[1, 2, 3], &[("carry", FULL)]);
    rock(&mut b, 2000, &[3, 4, 5], &[("carry", OTHER)]);
    b.add(4000, "poor", 6, BOTTOM, &[("carry", &["blade"])]);
    let b = b.boards();
    let explored = b.explore(&[unit("carry", 2)]).unwrap();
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
    assert_eq!(items, ["slayer"]);
}

#[test]
fn thiefs_gloves_are_a_build_of_their_own() {
    let mut b = Sample::default();
    rock(&mut b, 200, ALL, &[("carry", FULL)]);
    rock(&mut b, 100, TOP, &[("carry", &["DA_ThiefsGloves"])]);
    let explored = b.boards().explore(&[unit("carry", 2)]).unwrap();
    let builds = &explored.builds[0].builds;
    let gloves = builds.iter().find(|b| b.item_ids == ["DA_ThiefsGloves"]);
    assert_eq!(gloves.unwrap().boards, 100);
}

#[test]
fn who_holds_an_item_and_who_carries_a_trait() {
    let mut b = Sample::default();
    let rockers = [("cheap", &["blade"][..]), ("drum", &[])];
    rock(
        &mut b,
        90,
        ALL,
        &[("carry", FULL), rockers[1], ("bass", &[])],
    );
    rock(&mut b, 30, ALL, &[("tank", FULL), rockers[0], rockers[1]]);
    let b = b.boards();
    let holders = |of: &[Holder]| -> Vec<(String, u32)> {
        let each = of.iter().map(|h| (h.unit_id.clone(), h.boards));
        each.collect()
    };
    let slayer = b.explore(&[item("slayer")]).unwrap();
    assert_eq!(
        holders(&slayer.held[0].holders),
        [("carry".into(), 90), ("tank".into(), 30)]
    );
    // What was typed comes first.
    let build = &slayer.held[0].holders[0].item_ids;
    assert_eq!(build, &["slayer", "blade", "edge"]);
    let carries = b.explore(&[step("Rock", 3)]).unwrap().carries;
    assert_eq!(holders(&carries), [("carry".into(), 90)]);
}

#[test]
fn comps_come_best_first_at_the_depth_they_are_played_to() {
    let mut b = Sample::default();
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
    let explored = b.explore(&[unit("carry", 2)]).unwrap();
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

/// Too few boards for a comp: the comps with a term less, and which one that is.
#[test]
fn a_rare_mix_shows_the_comps_without_a_term() {
    let mut b = Sample::default();
    rock(&mut b, 300, TOP, &[("carry", FULL), ("cheap", &[])]);
    rock(&mut b, 5, ALL, &[("carry", FULL), ("tank", &["jazz"])]);
    b.add(200, "Jazz tank", 8, ALL, &[("tank", &["jazz"])]);
    let terms = [unit("carry", 2), item("jazz")];
    let explored = b.boards().explore(&terms).unwrap();
    assert_eq!((explored.boards, explored.average), (5, None));
    let groups = explored.comps.iter();
    let groups: Vec<_> = groups
        .map(|g| (&g.without[..], &g.rows[0].name[..]))
        .collect();
    assert_eq!(groups, [(&[1][..], "Rock carry"), (&[0], "Jazz tank")]);
}

#[test]
fn a_suggestions_number_is_the_one_it_leads_to() {
    let mut b = Sample::default();
    rock(&mut b, 200, TOP, &[("carry", FULL), ("cheap", &[])]);
    rock(
        &mut b,
        300,
        ALL,
        &[("carry", OTHER), ("cheap", &[]), ("bass", &[])],
    );
    rock(&mut b, 100, BOTTOM, &[("carry", &[]), ("baron", &[])]);
    let b = b.boards();
    let on = [unit("carry", 2)];
    let could = [item("slayer"), step("Rock", 3), unit("cheap", 2)];
    let gains = b.gains(&on, &could).unwrap();
    for (term, gain) in could.iter().zip(gains) {
        let gain = gain.unwrap();
        let with = b.explore(&[on[0].clone(), term.clone()]).unwrap();
        assert_eq!((gain.average, gain.boards), (with.average, with.boards));
        assert_eq!(gain.without, b.explore(&on).unwrap().average);
    }
    // A breakpoint takes the place of its trait's other one.
    let swap = b.gains(&[on[0].clone(), step("Rock", 2)], &could[1..2]);
    assert_eq!(swap.unwrap()[0].as_ref().unwrap().boards, 300);
    assert_eq!(b.gains(&on, &[unit("gone", 2)]), Ok(vec![None]));
}

#[test]
fn what_goes_with_the_terms_is_no_term_and_no_seven_cost() {
    let mut b = Sample::default();
    let all: Fielded = &[("carry", FULL), ("cheap", &[]), ("baron*1", &[])];
    rock(&mut b, 100, TOP, all);
    rock(&mut b, 100, ALL, &[("carry", OTHER), ("tank", &[])]);
    let with = b.boards().explore(&[unit("carry", 2)]).unwrap();
    let units: Vec<_> = with.units.iter().map(|u| u.unit_id.as_str()).collect();
    assert_eq!(units, ["cheap", "tank"]);
    // On every board already, or only on those of the other comp.
    let items: Vec<_> = with.items.iter().map(|i| i.item_id.as_str()).collect();
    assert_eq!(items, ["slayer", "whisper"]);
}
