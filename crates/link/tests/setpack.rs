//! The set pack's types against the server's JSON, and the bundled game text against the pack.

mod common;

use buddy_link::gamedata::GameData;
use buddy_set::{Catalog, SetPack};
use common::*;

#[test]
fn reads_a_set_pack_from_before_the_planner_fields() {
    // tests/fixtures/setpack.json predates range, footprint, role and planner_id.
    let text = fixture("setpack.json");
    assert!(!text.contains("\"range\""));
    for unit in setpack().units {
        assert_eq!(
            (unit.range, unit.footprint, unit.role, unit.planner_id),
            (None, 1, None, None),
            "{}",
            unit.id
        );
    }
}

/// A field renamed on one side and not the other fails here. The sample is the server's own.
#[test]
fn the_servers_sample_loses_nothing() {
    let text = fixture("contract/setpack.sample.json");
    assert_eq!(lost_in::<SetPack>(&text), Vec::<String>::new());
}

/// `data/gamedata.json` is refreshed from the live patch, so this has no counts or names. It is the
/// bundled catalog's set, has text for each of its units and traits, and locks only units of it, each
/// with a condition to show.
#[test]
fn the_bundled_game_text_covers_the_bundled_catalog() {
    let text = include_str!("../../../data/gamedata.json");
    let text: GameData = serde_json::from_str(text).unwrap();
    let c = Catalog::bundled();
    assert_eq!(text.set, c.set);
    for u in &c.units {
        assert!(text.unit(&u.id).is_some(), "{} has no text", u.id);
    }
    for t in &c.traits {
        assert!(text.trait_(&t.id).is_some(), "{} has no text", t.id);
    }
    for u in &text.units {
        if let Some(unlock) = &u.unlock {
            assert!(c.unit(&u.id).is_some(), "{} isn't in the catalog", u.id);
            assert!(!unlock.text.trim().is_empty(), "{}", u.id);
        }
    }
}
