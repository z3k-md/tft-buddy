//! Helpers the planner's test binaries share.

#![allow(dead_code)]

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

use buddy_link::contract::SetPack;
use buddy_planner::{Catalog, PlanStore, ShopFrame, ShopMarks};
use serde::{Deserialize, Serialize};

/// A fresh, empty folder under the system temp dir, removed when dropped.
pub struct TempDir(PathBuf);

impl TempDir {
    pub fn new(name: &str) -> TempDir {
        static N: AtomicU32 = AtomicU32::new(0);
        let dir = std::env::temp_dir().join(format!(
            "buddy-planner-{name}-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        TempDir(dir)
    }

    pub fn join(&self, p: &str) -> PathBuf {
        self.0.join(p)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Runs the store's pending write and reports it back, as the app does after an edit and at exit.
/// True when `plans.json` is up to date.
pub fn persist(s: &mut PlanStore) -> bool {
    if let Some(pending) = s.pending_write() {
        let result = pending.write();
        s.written(pending.revision(), result);
    }
    s.pending_write().is_none()
}

/// The frozen Set 19 set pack (`tests/fixtures/setpack.set19.json`), a copy of the bundled
/// one: the logic tests run on it, so refreshing `data/setpack.json` changes none of them.
pub fn set19_pack() -> SetPack {
    serde_json::from_str(include_str!("../fixtures/setpack.set19.json")).unwrap()
}

/// The catalog of [`set19_pack`].
pub fn set19() -> Catalog {
    Catalog::from_setpack(&set19_pack())
}

// The shapes of the shared JSON fixtures in `tests/fixtures/`; `manifest.json` names each fixture
// file and its shape.

/// A named example.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Case<T> {
    /// Unique in its file, snake_case.
    pub name: String,
    /// What the case shows.
    pub note: String,
    pub value: T,
}

/// Frames fed one by one to the matcher, with the marks each must produce.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ShopScenario {
    /// The name of the case in `plans.json` that is the active plan.
    pub plan: String,
    /// The plan revision to match against.
    pub plan_revision: u64,
    pub steps: Vec<ShopStep>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ShopStep {
    /// The matcher's clock when the frame arrives, Unix ms.
    pub now_ms: u64,
    pub frame: ShopFrame,
    /// The marks emitted, or `None` when the frame is dropped as out of order.
    pub expect: Option<ShopMarks>,
}
