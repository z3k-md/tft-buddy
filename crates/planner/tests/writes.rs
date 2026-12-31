//! Writing `plans.json`: edits leave it to the caller, who takes a `PendingWrite`, runs it off the
//! store's lock and reports back. Writes land one at a time, never older over newer.

use std::fs;
use std::sync::Arc;

use buddy_planner::*;

const T0: u64 = 1_797_000_000_000;

mod common;
use common::{TempDir, set19};

fn open(path: &std::path::Path) -> PlanStore {
    PlanStore::open(Arc::new(set19()), path.to_path_buf(), T0)
}

fn rename(s: &mut PlanStore, name: &str) {
    let edit = PlanEdit::Rename {
        plan_id: s.active().id.clone(),
        name: name.into(),
    };
    s.edit(s.revision(), edit, &[], T0).unwrap();
}

fn on_disk(path: &std::path::Path) -> PlansFile {
    serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
}

#[test]
fn an_edit_waits_for_its_write_and_the_write_catches_up() {
    let dir = TempDir::new("writes-catch-up");
    let path = dir.join("plans.json");
    let mut s = open(&path);
    assert!(
        s.pending_write().is_none(),
        "a fresh file is written at open"
    );
    let opened = on_disk(&path).revision;

    rename(&mut s, "Ahead");
    assert!(s.state().dirty);
    assert_eq!(
        on_disk(&path).revision,
        opened,
        "the edit left the file alone"
    );

    let first = s.pending_write().unwrap();
    rename(&mut s, "Further");
    // The older write lands; the newer edit still waits for its own.
    first.write().unwrap();
    s.written(first.revision(), Ok(()));
    assert!(s.state().dirty);
    let second = s.pending_write().unwrap();
    second.write().unwrap();
    s.written(second.revision(), Ok(()));
    assert!(!s.state().dirty && s.state().error.is_none());
    let file = on_disk(&path);
    assert_eq!(file.revision, s.revision());
    assert_eq!(file.plans[0].name, "Further");
    assert!(dir.join("plans.json.bak").exists());
}

#[test]
fn an_older_write_landing_after_a_newer_one_never_overwrites_it() {
    let dir = TempDir::new("writes-order");
    let path = dir.join("plans.json");
    let mut s = open(&path);
    rename(&mut s, "Older");
    let older = s.pending_write().unwrap();
    rename(&mut s, "Newer");
    let newer = s.pending_write().unwrap();
    newer.write().unwrap();
    // The older write, running late, leaves the newer file in place and counts as done.
    older.write().unwrap();
    let file = on_disk(&path);
    assert_eq!(file.revision, newer.revision());
    assert_eq!(file.plans[0].name, "Newer");
    // Reported in either order, the store ends up clean.
    s.written(newer.revision(), Ok(()));
    s.written(older.revision(), Ok(()));
    assert!(!s.state().dirty && s.state().error.is_none());
}

#[test]
fn a_failed_write_shows_and_the_next_pending_write_retries() {
    let dir = TempDir::new("writes-failed");
    let path = dir.join("plans.json");
    let mut s = open(&path);
    rename(&mut s, "Kept");
    let pending = s.pending_write().unwrap();
    s.written(pending.revision(), Err(std::io::Error::other("disk full")));
    let st = s.state();
    assert!(st.dirty && st.error.as_deref().unwrap_or("").contains("disk full"));
    let retry = s
        .pending_write()
        .expect("the failed write is still pending");
    assert_eq!(retry.revision(), pending.revision());
    retry.write().unwrap();
    s.written(retry.revision(), Ok(()));
    assert!(!s.state().dirty && s.state().error.is_none());
    assert_eq!(on_disk(&path).plans[0].name, "Kept");
}

#[test]
fn a_late_report_of_an_older_write_changes_nothing() {
    let dir = TempDir::new("writes-late");
    let path = dir.join("plans.json");
    let mut s = open(&path);
    rename(&mut s, "One");
    let older = s.pending_write().unwrap();
    rename(&mut s, "Two");
    let newer = s.pending_write().unwrap();
    // The newer write fails and reports first; the older one's success, reported late, must not
    // clear that error.
    s.written(newer.revision(), Err(std::io::Error::other("disk full")));
    s.written(older.revision(), Ok(()));
    let st = s.state();
    assert!(st.dirty);
    assert!(st.error.is_some_and(|e| e.contains("disk full")));
    // And the newer write landing clears it.
    newer.write().unwrap();
    s.written(newer.revision(), Ok(()));
    assert!(!s.state().dirty && s.state().error.is_none());
}
