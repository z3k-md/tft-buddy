//! The planner core's behaviour: the catalog, the store (edits, undo, auto-placement,
//! persistence, recovery, migration), team codes and shop matching. One test binary, one
//! module per part.

use std::collections::BTreeSet;
use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, LazyLock};

use buddy_match::ShopSlot;
use buddy_planner::team_code;
use buddy_planner::*;
use buddy_set::testing::set19;
use buddy_set::*;
use serde::Deserialize;
use serde_json::{Value, json};

#[path = "../common/mod.rs"]
mod common;
use common::{Case, ShopScenario, TempDir, save};

const T0: u64 = 1_797_000_000_000;
/// After every edit a test makes.
const LATER: u64 = T0 + 1_000_000;

fn fixture<T: serde::de::DeserializeOwned>(file: &str) -> T {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(file);
    serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap()
}

fn catalog() -> Arc<Catalog> {
    static SET19: LazyLock<Arc<Catalog>> = LazyLock::new(|| Arc::new(set19()));
    SET19.clone()
}

fn new_store() -> PlanStore {
    PlanStore::new(catalog(), None, T0)
}

/// What `plans.json` holds once the last edit is written.
fn saved(s: &PlanStore) -> Value {
    serde_json::to_value(s.unsaved().expect("an edit not written yet")).unwrap()
}

fn opened(plans_json: Value) -> PlanStore {
    PlanStore::new(
        catalog(),
        Some(serde_json::from_value(plans_json).unwrap()),
        T0,
    )
}

/// Applies an edit against the current revision.
fn apply(s: &mut PlanStore, edit: PlanEdit) -> Result<EditOutcome, EditError> {
    apply_for(s, edit, |_| Vec::new())
}

/// The same, with who of its team holds items.
fn apply_for(
    s: &mut PlanStore,
    edit: PlanEdit,
    holders: impl FnOnce(&Team) -> Vec<String>,
) -> Result<EditOutcome, EditError> {
    let expected_revision = s.revision();
    let args = PlannerEditArgs {
        expected_revision,
        edit,
    };
    let now = T0 + 1000 * (expected_revision + 1);
    let edit = s.prepare(args).held_by(holders);
    let report = s.edit(edit, now)?;
    let state = s.state();
    Ok(EditOutcome { state, report })
}

/// Applies an edit made against `expected_revision`, at [`T0`].
fn edit_at_t0(s: &mut PlanStore, expected_revision: u64, edit: PlanEdit) -> Result<(), EditError> {
    let args = PlannerEditArgs {
        expected_revision,
        edit,
    };
    let edit = s.prepare(args).held_by(|_| Vec::new());
    s.edit(edit, T0).map(|_| ())
}

fn ok(s: &mut PlanStore, edit: PlanEdit) -> PlanState {
    apply(s, edit.clone())
        .unwrap_or_else(|e| panic!("{edit:?}: {e:?}"))
        .state
}

fn refused(s: &mut PlanStore, edit: PlanEdit) -> EditErrorCode {
    let before = s.state();
    let code = apply(s, edit.clone())
        .map(|o| panic!("{edit:?} was applied: {:?}", o.state.active))
        .unwrap_err()
        .code;
    assert_eq!(s.state(), before, "a refused {edit:?} changed nothing");
    code
}

/// The team code of the plan that's up.
fn active_code(st: &PlanState) -> &TeamCodeExport {
    let at = st.tabs.iter().position(|t| t.plan_id == st.active.id);
    &st.team_codes[at.expect("the active plan has a tab")]
}

fn add(unit_id: &str) -> PlanEdit {
    PlanEdit::Add {
        unit_id: unit_id.into(),
        hex: None,
    }
}

fn add_at(unit_id: &str, row: u8, col: u8) -> PlanEdit {
    PlanEdit::Add {
        unit_id: unit_id.into(),
        hex: Some(Hex { row, col }),
    }
}

/// Units of a role (front-liners, the rest, or any), every id once and then again, so
/// none is asked for more than [`MAX_COPIES`] times.
fn ids(front: Option<bool>) -> Vec<String> {
    let c = catalog();
    let one: Vec<String> = c
        .units
        .iter()
        .filter(|u| front.is_none_or(|f| u.front_liner() == f))
        .map(|u| u.id.clone())
        .collect();
    one.iter().chain(one.iter()).cloned().collect()
}

/// Adds `n` auto-placed units of a role, skipping champions the plan already holds twice.
fn fill(s: &mut PlanStore, front: Option<bool>, n: usize) {
    let mut pool = ids(front).into_iter();
    for _ in 0..n {
        let id = pool
            .by_ref()
            .find(|id| s.active().units.iter().filter(|u| &u.unit_id == id).count() < MAX_COPIES)
            .expect("enough units in the catalog");
        ok(s, add(&id));
    }
}

fn hex(row: u8, col: u8) -> Option<Hex> {
    Some(Hex { row, col })
}

fn hexes(s: &PlanStore) -> Vec<Option<Hex>> {
    s.active().units.iter().map(|u| u.hex).collect()
}

fn bonus(trait_id: &str, add: bool) -> PlanEdit {
    PlanEdit::AdjustBonus {
        trait_id: trait_id.into(),
        add,
    }
}

mod catalog;
mod disk;
mod edits;
mod import;
mod loading;
mod marks;
mod snapshot;
mod summons;
mod tabs;
mod team_codes;
mod undo;
