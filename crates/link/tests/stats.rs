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
/// (src/planner/mock.ts) shows Rust's own rows and types.check.ts holds the UI to their shape.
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
