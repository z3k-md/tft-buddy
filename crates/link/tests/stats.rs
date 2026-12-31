//! The stats pack: a real one, trimmed to two units' builds, reads and ranks as it did.

mod common;

use buddy_link::*;
use common::*;

#[test]
fn a_real_pack_loses_nothing() {
    assert_eq!(
        lost_in::<StatsPack>(&fixture("stats.json")),
        Vec::<String>::new()
    );
}

/// What `builds` answers for a few holdings, kept in `stats_builds.json` so the browser mock
/// (src/planner/mock/mock.ts) shows Rust's own rows and types.check.ts holds the UI to their shape.
/// `BLESS=1 cargo test -p buddy-link --test stats` rewrites it after a deliberate change.
#[test]
fn the_builds_fixture_is_what_builds_answers() {
    let p: StatsPack = serde_json::from_str(&fixture("stats.json")).unwrap();
    let cases: [(&str, &[&str]); 8] = [
        ("DA_Kayle19", &[]),
        ("DA_Kayle19", &["DA_GuinsoosRageblade"]),
        (
            "DA_Kayle19",
            &["DA_GuinsoosRageblade", "DA_JeweledGauntlet"],
        ),
        (
            "DA_Kayle19",
            &["DA_GuinsoosRageblade", "DA_GuinsoosRageblade"],
        ),
        (
            "DA_Kayle19",
            &[
                "DA_GuinsoosRageblade",
                "DA_GuinsoosRageblade",
                "DA_JeweledGauntlet",
            ],
        ),
        ("DA_Kayle19", &["DA_ThiefsGloves"]),
        ("DA_Jhin19", &[]),
        ("DA_Jhin19", &["DA_InfinityEdge"]),
    ];
    let now: Vec<serde_json::Value> = cases
        .iter()
        .map(|(unit, held)| {
            let held: Vec<String> = held.iter().map(|s| s.to_string()).collect();
            serde_json::to_value(Builds::of(&p, unit, &held)).unwrap()
        })
        .collect();
    kept("stats_builds.json", &now);
}

/// What the planner is told to end on, kept in `stats_finishes.json` as the builds are: with no group
/// known, then for each group in the pack.
#[test]
fn the_finishes_fixture_is_what_a_group_is_told() {
    let p: StatsPack = serde_json::from_str(&fixture("stats.json")).unwrap();
    let groups = p.collab.iter().flatten().map(|c| c.unit_ids.clone());
    let now: Vec<serde_json::Value> = std::iter::once(vec![])
        .chain(groups)
        .map(|group| {
            let finishes = p.finishes_for(&group);
            serde_json::json!({ "unit_ids": group, "finishes": finishes })
        })
        .collect();
    kept("stats_finishes.json", &now);
}

#[test]
fn a_board_with_two_of_the_groups_champions_comes_before_a_better_one_without() {
    let p: StatsPack = serde_json::from_str(&fixture("stats.json")).unwrap();
    let group = &p.collab.as_ref().unwrap()[0].unit_ids;
    let finishes = p.finishes_for(group);
    assert!(finishes.is_sorted_by_key(|f| std::cmp::Reverse(f.kept.min(2))));
    assert!(finishes[0].kept >= 2 && finishes.iter().any(|f| f.top2 > finishes[0].top2));
    for same in finishes.chunk_by(|a, b| a.kept.min(2) == b.kept.min(2)) {
        assert!(same.is_sorted_by(|a, b| a.top2 >= b.top2));
    }
}
