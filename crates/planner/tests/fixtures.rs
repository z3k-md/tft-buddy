//! The fixtures the UI's tests and its browser mock run on hold what Rust sends: each parses into
//! its type and writes back to the same JSON, with no field dropped, renamed or defaulted.

use std::fmt::Debug;

use buddy_planner::{CollabStatus, Plan, PlanState, PlanStrip};
use serde::{Serialize, de::DeserializeOwned};
use serde_json::Value;

mod common;
use common::{Case, ShopScenario};

fn round_trips<T: DeserializeOwned + Serialize + Debug>(text: &str) {
    let sent: Value = serde_json::from_str(text).unwrap();
    let typed: Vec<Case<T>> = serde_json::from_str(text).unwrap();
    // Through text, as the app sends it: `to_value` widens f32s (0.97 becomes 0.9700000286…).
    let back: Value = serde_json::from_str(&serde_json::to_string(&typed).unwrap()).unwrap();
    assert_eq!(back, sent);
}

#[test]
fn the_uis_fixtures_are_what_rust_sends() {
    round_trips::<Plan>(include_str!("fixtures/plans.json"));
    round_trips::<PlanState>(include_str!("fixtures/plan_states.json"));
    round_trips::<PlanStrip>(include_str!("fixtures/plan_strips.json"));
    round_trips::<CollabStatus>(include_str!("fixtures/collab_statuses.json"));
    round_trips::<ShopScenario>(include_str!("fixtures/shop_scenarios.json"));
}
