//! The set pack types against real server JSON and the server's
//! example payloads (a copy in `tests/fixtures/contract/`).

mod common;

use std::path::{Path, PathBuf};

use buddy_link::*;
use common::{fixture, missing_in, setpack, through};
use serde_json::Value;

#[test]
fn reads_a_set_pack_from_before_the_planner_fields() {
    // tests/fixtures/setpack.json predates range, footprint, role and planner_id.
    let raw: Value = serde_json::from_str(&fixture("setpack.json")).unwrap();
    assert!(raw["units"][0].get("range").is_none());
    let pack = setpack();
    for unit in &pack.units {
        assert_eq!(
            (
                unit.range,
                unit.footprint,
                unit.role.as_deref(),
                unit.planner_id
            ),
            (None, 1, None, None),
            "{}",
            unit.id
        );
    }
}

#[test]
fn reads_a_set19_export() {
    // A frozen copy of data/setpack.json, written by the server's scripts/export-setpack.ts; the
    // planner's tests/fixtures.rs checks the bundled file itself.
    let path =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../planner/tests/fixtures/setpack.set19.json");
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let lost = missing_in(
        &serde_json::from_str(&text).unwrap(),
        &through::<SetPack>(&text).unwrap(),
    );
    assert!(lost.is_empty(), "the Rust types drop {lost:?}");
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

/// The server's example payloads: `$CONTRACT_FIXTURES` (a server checkout's `contract/fixtures/`),
/// else the copy in `tests/fixtures/contract/`. Refresh the copy when the server's change.
fn contract_fixtures() -> PathBuf {
    std::env::var_os("CONTRACT_FIXTURES")
        .map(PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/contract"))
}

/// The server's set pack examples read into [`SetPack`], and writing one back loses nothing: a
/// field renamed on one side and not the other fails here. The server's other payloads (advice,
/// sessions, live) are its own; the app reads only the set pack.
#[test]
fn reads_the_shared_set_pack_fixtures() {
    let dir = contract_fixtures();
    let mut files: Vec<PathBuf> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| {
            p.file_name()
                .is_some_and(|n| n.to_string_lossy().starts_with("setpack"))
        })
        .collect();
    files.sort();
    assert!(!files.is_empty(), "{} has no set pack", dir.display());
    for path in files {
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        let text = std::fs::read_to_string(&path).unwrap();
        let ours = through::<SetPack>(&text).unwrap_or_else(|e| panic!("{name}: {e}"));
        let original: Value = serde_json::from_str(&text).unwrap();
        let lost = missing_in(&original, &ours);
        assert!(lost.is_empty(), "{name}: the Rust types drop {lost:?}");
    }
}
