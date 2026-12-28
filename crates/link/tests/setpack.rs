//! The set pack's types against the server's JSON.

mod common;

use buddy_link::*;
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

#[test]
fn name_keys_ignore_case_spaces_and_punctuation() {
    assert_eq!(name_key("Kai'Sa"), name_key("kaisa"));
    assert_eq!(name_key("K/DA Akali"), name_key("kda akali"));
    assert_eq!(
        name_key("Tear Of The Goddess"),
        name_key("Tear-of-the-Goddess")
    );
    assert_eq!(name_key(" - "), "");
}
