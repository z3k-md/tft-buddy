//! Every shared fixture parses into the contract's types and writes back to the same JSON, and
//! the bundled data keeps the invariants the types document. The TS side parses the same files
//! (src/planner/contract/types.test.ts).

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::fs;
use std::path::PathBuf;

use buddy_planner::*;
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

/// The invariants the catalog types document: unique ids and names, references that resolve,
/// the documented orders, and the derived flags.
fn check_catalog(c: &Catalog) {
    let unit_ids: HashSet<&str> = c.units.iter().map(|u| u.id.as_str()).collect();
    let trait_ids: HashSet<&str> = c.traits.iter().map(|t| t.id.as_str()).collect();
    let item_ids: HashSet<&str> = c.items.iter().map(|i| i.id.as_str()).collect();
    assert_eq!(unit_ids.len(), c.units.len());
    assert_eq!(trait_ids.len(), c.traits.len());
    assert_eq!(item_ids.len(), c.items.len());

    let names: HashSet<&str> = c.units.iter().map(|u| u.name.as_str()).collect();
    assert_eq!(names.len(), c.units.len(), "unit names are unique");
    let mut planner_ids = HashSet::new();
    for u in &c.units {
        assert!((1..=7).contains(&u.cost), "{}", u.id);
        assert!(u.slots >= 1, "{}", u.id);
        assert!(
            u.traits.iter().all(|t| trait_ids.contains(t.as_str())),
            "{}",
            u.id
        );
        if let Some(id) = u.planner_id {
            assert!(
                (1..=0xfff).contains(&id) && planner_ids.insert(id),
                "{}",
                u.id
            );
        }
    }
    assert!(
        c.units
            .windows(2)
            .all(|w| (w[0].cost, &w[0].name) <= (w[1].cost, &w[1].name))
    );
    assert!(c.traits.windows(2).all(|w| w[0].name <= w[1].name));
    for t in &c.traits {
        assert!(!t.breakpoints.is_empty() && t.breakpoints.windows(2).all(|w| w[0] < w[1]));
        assert!(t.breakpoints[0] > 0);
        let carriers = c.units.iter().filter(|u| u.traits.contains(&t.id)).count();
        assert_eq!(t.unique, carriers == 1 && t.breakpoints == [1], "{}", t.id);
        assert_eq!(t.lobby_dependent, LOBBY_DEPENDENT.contains(&t.id.as_str()));
        let one_unit = carriers <= 1 && t.breakpoints == [1];
        assert_eq!(t.kind, TraitKind::of(&t.id, one_unit), "{}", t.id);
    }
    for i in &c.items {
        assert_eq!(
            i.grants_trait.is_some(),
            i.kind == ItemKind::Emblem,
            "{}",
            i.id
        );
        if let Some(t) = &i.grants_trait {
            assert!(trait_ids.contains(t.as_str()), "{}", i.id);
        }
        for part in i.components.iter().flatten() {
            assert!(item_ids.contains(part.as_str()), "{}", i.id);
        }
    }
}

// The bundled data (`data/`) is refreshed from the live patch, so it has these two tests and no
// more, with no counts or names. Every other test runs on the frozen copies
// (`setpack.set19.json`, `gamedata.set19.json`).

/// `data/setpack.json` reads without losing a field and builds a catalog that keeps the
/// documented invariants, with what the board and team codes need on every unit.
#[test]
fn the_bundled_set_pack_builds_a_sound_catalog() {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data/setpack.json");
    let raw: Value = serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap();
    let pack = Catalog::bundled_pack();
    assert_eq!(
        serde_json::to_value(&pack).unwrap(),
        raw,
        "the Rust types read data/setpack.json losslessly"
    );
    // The app puts it to use as it is, so it speaks the contract version a cached pack must.
    assert_eq!(pack.schema, buddy_link::SCHEMA);
    let c = Catalog::from_setpack(&pack);
    check_catalog(&c);
    for u in &c.units {
        assert_ne!(u.role, Role::Unknown, "{} has a role", u.id);
        assert!(u.range.is_some_and(|r| r >= 1), "{} has a range", u.id);
        assert!(u.planner_id.is_some(), "{} has a planner id", u.id);
    }
}

/// `data/gamedata.json` parses, is the bundled catalog's set, has text for each of its units and
/// traits, and locks only units of it, each with a condition to show.
#[test]
fn the_bundled_game_text_covers_the_bundled_catalog() {
    let text: buddy_link::gamedata::GameData = serde_json::from_str(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../data/gamedata.json"
    )))
    .unwrap();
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

#[test]
fn the_fixture_catalog_keeps_its_invariants() {
    check_catalog(&load("catalog.json"));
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
