//! Every shared fixture parses into the contract's types and writes back to the same JSON.
//! The TS side parses the same files
//! (src/planner/contract/types.test.ts).

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::fs;
use std::path::PathBuf;

use buddy_planner::*;
use buddy_set::Catalog;
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

mod common;
use common::{Case, ShopScenario};

fn dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

fn raw(file: &str) -> Value {
    let text = fs::read_to_string(dir().join(file)).unwrap_or_else(|e| panic!("{file}: {e}"));
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("{file}: {e}"))
}

/// Parses `file` as `T` and checks that writing it back gives the same JSON: no field is
/// dropped, renamed or defaulted on the way.
fn load<T: DeserializeOwned + serde::Serialize>(file: &str) -> T {
    let json = raw(file);
    let typed: T = serde_json::from_value(json.clone()).unwrap_or_else(|e| panic!("{file}: {e}"));
    // Through text, as the app sends it: `to_value` widens f32s (0.97 becomes 0.9700000286…).
    let back: Value = serde_json::from_str(&serde_json::to_string(&typed).unwrap()).unwrap();
    assert_eq!(back, json, "{file} doesn't round-trip");
    typed
}

#[derive(Deserialize)]
struct Manifest {
    files: BTreeMap<String, String>,
    others: BTreeMap<String, String>,
}

#[test]
fn manifest_lists_every_fixture() {
    let manifest: Manifest = serde_json::from_value(raw("manifest.json")).unwrap();
    let on_disk: BTreeSet<String> = fs::read_dir(dir())
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .filter(|n| n.ends_with(".json") && n != "manifest.json")
        .collect();
    for name in &on_disk {
        assert!(
            manifest.files.contains_key(name) || manifest.others.contains_key(name),
            "{name} isn't in manifest.json"
        );
    }
    for name in manifest.files.keys() {
        assert!(
            on_disk.contains(name),
            "manifest.json lists {name}, which is missing"
        );
    }
}

/// Each file's shape is the one `manifest.json` names, as the TS side reads it.
#[test]
fn every_fixture_round_trips() {
    let manifest: Manifest = serde_json::from_value(raw("manifest.json")).unwrap();
    for (file, shape) in &manifest.files {
        match shape.as_str() {
            "Catalog" => drop(load::<Catalog>(file)),
            "Case<Plan>[]" => drop(load::<Vec<Case<Plan>>>(file)),
            "Case<PlanState>[]" => drop(load::<Vec<Case<PlanState>>>(file)),
            "Case<PlannerEditArgs>[]" => drop(load::<Vec<Case<PlannerEditArgs>>>(file)),
            "Case<EditOutcome>[]" => drop(load::<Vec<Case<EditOutcome>>>(file)),
            "Case<EditError>[]" => drop(load::<Vec<Case<EditError>>>(file)),
            "Case<TeamCodeExport>[]" => drop(load::<Vec<Case<TeamCodeExport>>>(file)),
            "Case<ShopScenario>[]" => drop(load::<Vec<Case<ShopScenario>>>(file)),
            "Case<CollabStatus>[]" => drop(load::<Vec<Case<CollabStatus>>>(file)),
            "Case<CollabPickArgs>[]" => drop(load::<Vec<Case<CollabPickArgs>>>(file)),
            "Case<DoneArgs>[]" => drop(load::<Vec<Case<DoneArgs>>>(file)),
            "Case<PlanStrip>[]" => drop(load::<Vec<Case<PlanStrip>>>(file)),
            "Case<BoardSeen>[]" => drop(load::<Vec<Case<BoardSeen>>>(file)),
            "Case<SnapshotOutcome>[]" => drop(load::<Vec<Case<SnapshotOutcome>>>(file)),
            other => panic!("{file}: no Rust type for shape {other}"),
        }
    }
}

#[test]
fn every_edit_appears() {
    let edits: Vec<Case<PlannerEditArgs>> = load("plan_edits.json");
    let kinds: HashSet<&str> = edits
        .iter()
        .map(|c| match &c.value.edit {
            PlanEdit::Add { .. } => "add",
            PlanEdit::Remove { .. } => "remove",
            PlanEdit::Replace { .. } => "replace",
            PlanEdit::Place { .. } => "place",
            PlanEdit::Swap { .. } => "swap",
            PlanEdit::PlaceSummon { .. } => "place_summon",
            PlanEdit::AdjustBonus { .. } => "adjust_bonus",
            PlanEdit::Clear => "clear",
            PlanEdit::Undo => "undo",
            PlanEdit::New { .. } => "new",
            PlanEdit::SaveAs { .. } => "save_as",
            PlanEdit::Load { .. } => "load",
            PlanEdit::Rename { .. } => "rename",
            PlanEdit::Delete { .. } => "delete",
            PlanEdit::Import { .. } => "import",
            PlanEdit::AddComp { .. } => "add_comp",
            PlanEdit::Fill { .. } => "fill",
            PlanEdit::Duplicate { .. } => "duplicate",
            PlanEdit::Close { .. } => "close",
            PlanEdit::Light { .. } => "light",
            PlanEdit::LightOnly { .. } => "light_only",
        })
        .collect();
    assert_eq!(kinds.len(), 21);
}

#[test]
fn every_error_code_appears() {
    let errors: Vec<Case<EditError>> = load("edit_errors.json");
    let codes: HashSet<EditErrorCode> = errors.iter().map(|e| e.value.code).collect();
    let all = [
        EditErrorCode::StaleRevision,
        EditErrorCode::UnknownUnit,
        EditErrorCode::UnknownTrait,
        EditErrorCode::UnknownPlan,
        EditErrorCode::BadIndex,
        EditErrorCode::BadHex,
        EditErrorCode::Occupied,
        EditErrorCode::TooManyCopies,
        EditErrorCode::TooManyTabs,
        EditErrorCode::NothingToUndo,
        EditErrorCode::BadName,
        EditErrorCode::NotACode,
        EditErrorCode::OtherSet,
        EditErrorCode::NoKnownUnits,
    ];
    for code in all {
        // Exhaustive, so a new code can't be left out of `all`.
        match code {
            EditErrorCode::StaleRevision
            | EditErrorCode::UnknownUnit
            | EditErrorCode::UnknownTrait
            | EditErrorCode::UnknownPlan
            | EditErrorCode::BadIndex
            | EditErrorCode::BadHex
            | EditErrorCode::Occupied
            | EditErrorCode::TooManyCopies
            | EditErrorCode::TooManyTabs
            | EditErrorCode::NothingToUndo
            | EditErrorCode::BadName
            | EditErrorCode::NotACode
            | EditErrorCode::OtherSet
            | EditErrorCode::NoKnownUnits => assert!(codes.contains(&code), "{code:?}"),
        }
    }
}

#[test]
fn every_refusal_appears() {
    let exports: Vec<Case<TeamCodeExport>> = load("team_code_exports.json");
    let reasons: HashSet<ExportRefusal> = exports
        .iter()
        .filter_map(|e| match &e.value {
            TeamCodeExport::Ok { .. } => None,
            TeamCodeExport::Refused { reason, .. } => Some(*reason),
        })
        .collect();
    assert_eq!(reasons.len(), 3);
}

/// The UI listens on its own copy of the events' names: one renamed on one side only would leave
/// it deaf, with no error.
#[test]
fn the_ui_listens_on_the_events_rust_sends() {
    use buddy_planner::api::events;
    let types = include_str!("../../../src/planner/contract/types.ts");
    for (key, event) in [
        ("state", events::STATE),
        ("marks", events::MARKS),
        ("collab", events::COLLAB),
        ("done", events::DONE),
        ("board", events::BOARD),
        ("strip", events::STRIP),
        ("opened", events::OPENED),
        ("closed", events::CLOSED),
        ("snapshot", events::SNAPSHOT),
    ] {
        let line = format!("{key}: '{event}'");
        assert!(types.contains(&line), "types.ts has no {line}");
    }
}
