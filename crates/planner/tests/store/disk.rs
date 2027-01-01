//! `plans.json` on disk: restarts, damaged and missing files, and writes that fail or cross.

use super::*;

fn open(dir: &TempDir) -> (PlanStore, Disk) {
    Disk::open(catalog(), dir.join(PLANS_FILE), T0)
}

/// Makes an edit and writes it.
fn made(s: &mut PlanStore, disk: &Disk, edit: PlanEdit) {
    ok(s, edit);
    assert!(save(s, disk));
}

fn read(dir: &TempDir, file: &str) -> PlansFile {
    serde_json::from_str(&fs::read_to_string(dir.join(file)).unwrap()).unwrap()
}

#[test]
fn plans_survive_a_restart() {
    let dir = TempDir::new("restart");
    let (mut s, disk) = open(&dir);
    assert!(!s.state().dirty);
    assert_eq!(read(&dir, "plans.json").plans, s.plans(), "written at once");
    made(&mut s, &disk, add("DA_Jinx19"));
    made(&mut s, &disk, bonus("DA_Frontman19", true));
    let name = Some("Second".into());
    made(&mut s, &disk, PlanEdit::New { name });
    made(&mut s, &disk, add_at("DA_BaronNashor19", 1, 2));
    let plan_id = s.plans()[0].id.clone();
    made(
        &mut s,
        &disk,
        PlanEdit::Load {
            plan_id,
            picked: false,
        },
    );

    let (mut again, disk) = open(&dir);
    let was = PlanState {
        // The undo history isn't kept.
        can_undo: false,
        ..s.state()
    };
    assert_eq!(again.state(), was);
    // Edits carry on from the revision it had, and the .bak is the state before the last one.
    made(&mut again, &disk, PlanEdit::New { name: None });
    assert_eq!(read(&dir, "plans.json").revision, was.revision + 1);
    assert_eq!(read(&dir, "plans.json.bak").revision, was.revision);
}

/// The next match may be found only after the app was started again.
#[test]
fn a_comp_picked_for_the_next_match_is_still_its_after_a_restart() {
    let dir = TempDir::new("picked");
    let (mut s, disk) = open(&dir);
    let comp = |name: &str| PlanEdit::AddComp {
        name: Some(name.into()),
        unit_ids: vec!["DA_Jinx19".into()],
        bonus_traits: vec![],
        browsed: false,
    };
    made(&mut s, &disk, comp("Picked"));
    let plan_id = s.active().id.clone();
    made(&mut s, &disk, comp("Played"));
    let played_until = s.active().updated_ms;
    made(
        &mut s,
        &disk,
        PlanEdit::Load {
            plan_id,
            picked: true,
        },
    );

    let (mut s, _) = open(&dir);
    assert!(s.end_match(played_until, LATER));
    let names: Vec<_> = s.plans().iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names, ["Picked"]);
}

/// A later set's first start, and a new patch of the same one.
#[test]
fn the_last_sets_plans_are_deleted() {
    let next_set = || Arc::new(Catalog { set: 20, ..set19() });
    for says_its_set in [true, false] {
        let dir = TempDir::new("next-set");
        let path = dir.join("plans.json");
        let (mut s, disk) = open(&dir);
        made(&mut s, &disk, add("DA_Jinx19"));
        let name = "Mine".into();
        made(&mut s, &disk, PlanEdit::SaveAs { name });
        if !says_its_set {
            let mut file: Value =
                serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
            file.as_object_mut().unwrap().remove("set").unwrap();
            fs::write(&path, file.to_string()).unwrap();
        }
        let (s, _) = open(&dir);
        assert_eq!((s.plans().len(), s.state().error), (1, None));
        assert_eq!(s.active().name, "Mine");

        let (mut s, disk) = Disk::open(next_set(), path.clone(), T0);
        assert!(s.plans().len() == 1 && s.active().units.is_empty());
        let told = "Set 20 is here: your Set 19 boards were deleted";
        assert_eq!(s.state().error.as_deref(), Some(told));
        let file = read(&dir, "plans.json");
        assert_eq!((file.set, file.plans.as_slice()), (20, s.plans()));
        // Nothing of them is left after the first edit, and they're told of once.
        made(&mut s, &disk, add("DA_Lux19"));
        assert_eq!(read(&dir, "plans.json.bak").set, 20);
        let (s, _) = Disk::open(next_set(), path, T0);
        assert_eq!((s.active().units.len(), s.state().error), (1, None));
    }
}

#[test]
fn a_damaged_file_falls_back_to_the_last_good_copy() {
    let dir = TempDir::new("damaged");
    let (mut s, disk) = open(&dir);
    made(&mut s, &disk, add("DA_Jinx19"));
    let good = s.state();
    made(&mut s, &disk, add("DA_Lux19"));
    let damage = "{ \"format\": 1, \"revis";
    fs::write(dir.join("plans.json"), damage).unwrap();

    let (mut s, disk) = open(&dir);
    let st = s.state();
    assert_eq!((&st.active, st.revision), (&good.active, good.revision));
    let error = st.error.expect("the damage is reported");
    assert!(error.contains("restored the last good copy"), "{error}");
    let kept = fs::read_to_string(dir.join("plans.json.damaged")).unwrap();
    assert_eq!(kept, damage);
    // It's written anew at once, and the damage never becomes the .bak.
    assert_eq!(read(&dir, "plans.json").revision, good.revision);
    assert_eq!(read(&dir, "plans.json.bak").revision, good.revision);
    made(&mut s, &disk, add("DA_Braum19"));
    assert_eq!(read(&dir, "plans.json.bak").revision, good.revision);
    assert!(s.state().error.is_some(), "it's told all session");
}

/// Plans called `names`, each saved and in a tab, as `plans.json` has them.
fn file_of(names: &[&str]) -> Value {
    let mut s = new_store();
    for name in names {
        let name = Some(name.to_string());
        ok(&mut s, PlanEdit::New { name });
        ok(&mut s, add("DA_Jinx19"));
    }
    saved(&s)
}

/// Has a plan say something no version this old can read.
fn spoil(file: &mut Value, plan: usize) {
    file["plans"][plan]["source"] = "a friend".into();
}

fn names(s: &PlanStore) -> Vec<&str> {
    s.plans().iter().map(|p| p.name.as_str()).collect()
}

#[test]
fn a_plan_that_cant_be_read_costs_no_other() {
    let mut damaged = file_of(&["A", "B", "C"]);
    spoil(&mut damaged, 1);
    damaged["tabs"][0]["color"] = "teal".into();
    for (backup, plans, done) in [
        (None, vec!["A", "C"], "opened the others"),
        (
            Some(file_of(&["A", "B"])),
            vec!["A", "C", "B"],
            "opened the others, and restored 1 from the last good copy",
        ),
    ] {
        let dir = TempDir::new("one-bad");
        fs::write(dir.join("plans.json"), damaged.to_string()).unwrap();
        if let Some(backup) = &backup {
            fs::write(dir.join("plans.json.bak"), backup.to_string()).unwrap();
        }
        let (mut s, disk) = open(&dir);
        assert_eq!((names(&s), &*s.active().name), (plans, "C"));
        let error = s.state().error.unwrap();
        let told = format!(
            "plans.json was damaged (1 of its plans can't be read); {done}. \
             The old file is kept as plans.json.damaged"
        );
        assert_eq!(error, told);

        // The file is kept before it's written anew, and the .bak until there's an edit.
        let there = |file| -> Value {
            serde_json::from_str(&fs::read_to_string(dir.join(file)).unwrap()).unwrap()
        };
        assert_eq!(there("plans.json.damaged"), damaged);
        assert_eq!(read(&dir, "plans.json").plans, s.plans());
        if let Some(backup) = backup {
            assert_eq!(there("plans.json.bak"), backup);
        }
        made(&mut s, &disk, add("DA_Lux19"));
        let again = open(&dir).0;
        assert_eq!((again.plans(), again.state().error), (s.plans(), None));
    }
}

/// A tab is nothing to warn of: its plan is there.
#[test]
fn a_tab_that_cant_be_read_is_closed() {
    let dir = TempDir::new("bad-tab");
    let mut file = file_of(&["A", "B"]);
    file["tabs"][0]["color"] = "teal".into();
    fs::write(dir.join("plans.json"), file.to_string()).unwrap();
    let s = open(&dir).0;
    let st = s.state();
    assert_eq!(
        (names(&s), st.tabs.len(), st.error),
        (vec!["A", "B"], 1, None)
    );
}

#[test]
fn a_backup_with_a_plan_that_cant_be_read_gives_the_others_and_is_left_as_it_is() {
    let dir = TempDir::new("one-bad-backup");
    let mut file = file_of(&["A", "B"]);
    spoil(&mut file, 0);
    fs::write(dir.join("plans.json.bak"), file.to_string()).unwrap();
    let (mut s, disk) = open(&dir);
    assert_eq!(names(&s), ["B"]);
    let told = "plans.json is missing and plans.json.bak was damaged (1 of its plans can't be \
                read); restored the others. plans.json.bak is left as it is until the next start";
    assert_eq!(s.state().error.unwrap(), told);
    made(&mut s, &disk, add("DA_Lux19"));
    made(&mut s, &disk, add("DA_Ashe19"));
    let kept = fs::read_to_string(dir.join("plans.json.bak")).unwrap();
    assert_eq!(kept, file.to_string());
}

#[test]
fn without_a_good_copy_it_starts_over() {
    let newer = r#"{"format":99,"revision":1,"next_id":0,"active_id":"x","plans":[]}"#;
    for (text, why) in [("not json", "damaged"), (newer, "newer TFT Buddy")] {
        let dir = TempDir::new("start-over");
        fs::write(dir.join("plans.json"), text).unwrap();
        let st = open(&dir).0.state();
        assert!(st.plans.len() == 1 && st.active.units.is_empty());
        let error = st.error.unwrap();
        assert!(error.contains(why), "{error}");
        assert!(error.contains("no good copy"), "{error}");
        let kept = fs::read_to_string(dir.join("plans.json.damaged")).unwrap();
        assert_eq!(kept, text);
    }
}

/// Nothing can be copied or renamed to `.damaged` while a folder has that name.
#[test]
fn a_damaged_file_is_never_written_over_before_it_is_kept() {
    let dir = TempDir::new("not-kept");
    fs::write(dir.join("plans.json"), "not json").unwrap();
    let blocker = dir.join("plans.json.damaged");
    fs::create_dir(&blocker).unwrap();
    let (mut s, disk) = open(&dir);
    let error = s.state().error.unwrap();
    let told = "Nothing is saved until the old file can be kept as plans.json.damaged";
    assert!(error.ends_with(told), "{error}");

    ok(&mut s, add("DA_Jinx19"));
    assert!(!save(&mut s, &disk));
    let error = s.state().error.unwrap();
    assert!(
        error.contains("can't be kept as plans.json.damaged"),
        "{error}"
    );
    let there = |file| fs::read_to_string(dir.join(file)).unwrap();
    assert_eq!(there("plans.json"), "not json");

    fs::remove_dir(&blocker).unwrap();
    assert!(save(&mut s, &disk));
    assert_eq!(there("plans.json.damaged"), "not json");
    assert_eq!(read(&dir, "plans.json").plans, s.plans());
}

/// Another program holding the plans open, as a backup or a virus scanner does.
#[cfg(windows)]
mod locked {
    use std::os::windows::fs::OpenOptionsExt;
    use std::thread;
    use std::time::{Duration, Instant};

    use super::*;

    /// Two edits: the second is in `plans.json`, and only the first in the `.bak`.
    fn two_edits(name: &str) -> TempDir {
        let dir = TempDir::new(name);
        let (mut s, disk) = open(&dir);
        made(&mut s, &disk, add("DA_Jinx19"));
        made(&mut s, &disk, add("DA_Lux19"));
        dir
    }

    /// Holds a file, letting others do with it only what `share` says.
    fn hold(dir: &TempDir, file: &str, share: u32) -> fs::File {
        let mut options = fs::File::options();
        let options = options.read(true).share_mode(share);
        options.open(dir.join(file)).unwrap()
    }

    #[test]
    fn plans_locked_for_a_moment_are_waited_for() {
        let dir = two_edits("locked-briefly");
        let held = hold(&dir, "plans.json", 0);
        let other = thread::spawn(move || {
            thread::sleep(Duration::from_millis(300));
            drop(held);
        });
        let st = open(&dir).0.state();
        other.join().unwrap();
        assert_eq!((st.active.units.len(), st.error), (2, None));
    }

    #[test]
    fn plans_locked_for_longer_are_not_called_damaged_nor_written_over() {
        let dir = two_edits("locked");
        let held = hold(&dir, "plans.json", 0);
        let began = Instant::now();
        let (mut s, disk) = open(&dir);
        assert!(began.elapsed() < Duration::from_secs(2));
        assert_eq!(s.active().units.len(), 1, "the .bak");
        let error = s.state().error.unwrap();
        assert!(
            error.starts_with("plans.json couldn't be read ("),
            "{error}"
        );
        let told = "Nothing is saved until the old file can be kept as plans.json.unread";
        assert!(error.ends_with(told), "{error}");
        assert!(!error.contains("damaged"), "{error}");
        ok(&mut s, add("DA_Ashe19"));
        assert!(!save(&mut s, &disk));
        drop(held);

        // What was locked is the newest there is: with nothing changed since, the next start has it.
        let was = read(&dir, "plans.json");
        assert_eq!(open(&dir).0.active().units.len(), 2);
        assert!(save(&mut s, &disk));
        assert_eq!(read(&dir, "plans.json.unread"), was);
        assert_eq!(read(&dir, "plans.json").plans, s.plans());
    }

    #[test]
    fn a_locked_backup_is_not_called_damaged() {
        let dir = two_edits("locked-backup");
        fs::remove_file(dir.join("plans.json")).unwrap();
        let held = hold(&dir, "plans.json.bak", 0);
        let error = open(&dir).0.state().error.unwrap();
        let told = "plans.json is missing and plans.json.bak couldn't be read (";
        assert!(error.starts_with(told), "{error}");
        assert!(!error.contains("damaged"), "{error}");
        // Nothing was written in the meantime, so the next start has it.
        drop(held);
        let st = open(&dir).0.state();
        assert_eq!((st.active.units.len(), st.error), (1, None));
    }

    #[test]
    fn a_damaged_file_that_cannot_be_copied_is_renamed() {
        let dir = two_edits("no-copy");
        fs::write(dir.join("plans.json"), "not json").unwrap();
        // A `.damaged` from before, which can be replaced but not written into.
        fs::write(dir.join("plans.json.damaged"), "older").unwrap();
        const READ_AND_DELETE: u32 = 1 | 4;
        let _held = hold(&dir, "plans.json.damaged", READ_AND_DELETE);
        let (s, _) = open(&dir);
        let error = s.state().error.unwrap();
        let told = "The old file is kept as plans.json.damaged";
        assert!(error.ends_with(told), "{error}");
        let kept = fs::read_to_string(dir.join("plans.json.damaged")).unwrap();
        assert_eq!(kept, "not json");
        assert_eq!(read(&dir, "plans.json").plans, s.plans());
    }
}

#[test]
fn a_missing_file_with_a_backup_loads_the_backup() {
    let dir = TempDir::new("backup-only");
    let (mut s, disk) = open(&dir);
    made(&mut s, &disk, add("DA_Jinx19"));
    made(&mut s, &disk, add("DA_Lux19"));
    // A crash between the two renames.
    fs::remove_file(dir.join("plans.json")).unwrap();
    let (s, _) = open(&dir);
    assert_eq!((s.revision(), s.active().units.len()), (1, 1));
    assert_eq!(s.state().error, None);
    assert_eq!(read(&dir, "plans.json").revision, 1);
}

/// Whatever it holds may be worth saving by hand, so nothing takes its place while the player is told.
#[test]
fn a_damaged_backup_is_told_of_and_left_as_it_is_all_session() {
    for (plans, told) in [
        (
            None,
            "plans.json is missing and plans.json.bak was damaged (",
        ),
        (Some("not json"), "plans.json was damaged ("),
    ] {
        let dir = TempDir::new("bad-backup");
        fs::write(dir.join("plans.json.bak"), "{ \"form").unwrap();
        if let Some(text) = plans {
            fs::write(dir.join("plans.json"), text).unwrap();
        }
        let (mut s, disk) = open(&dir);
        for unit_id in ["DA_Jinx19", "DA_Lux19"] {
            made(&mut s, &disk, add(unit_id));
        }
        let error = s.state().error.expect("the damage is reported");
        assert!(error.starts_with(told), "{error}");
        assert!(error.contains("plans.json.bak was damaged ("), "{error}");
        let kept = fs::read_to_string(dir.join("plans.json.bak")).unwrap();
        assert_eq!(kept, "{ \"form");

        // The next start has a good plans.json, whose edits are backed up again.
        let (mut s, disk) = open(&dir);
        assert_eq!((s.active().units.len(), s.state().error), (2, None));
        let before = s.revision();
        made(&mut s, &disk, add("DA_Braum19"));
        assert_eq!(read(&dir, "plans.json.bak").revision, before);
    }
}

#[test]
fn one_line_says_what_was_damaged_and_what_was_dropped() {
    let dir = TempDir::new("notes");
    let mut s = new_store();
    ok(&mut s, add("DA_Jinx19"));
    let mut file = saved(&s);
    let units = file["plans"][0]["units"].as_array_mut().unwrap();
    for id in ["DA_Gone17", "DA_Gone17", "DA_Jinx19", "DA_Jinx19"] {
        units.push(json!({ "unit_id": id, "hex": null }));
    }
    fs::write(dir.join("plans.json.bak"), file.to_string()).unwrap();
    fs::write(dir.join("plans.json"), "").unwrap();

    let error = open(&dir).0.state().error.unwrap();
    assert!(error.starts_with("plans.json was damaged ("), "{error}");
    let rest = "); restored the last good copy. The old file is kept as plans.json.damaged. \
                Dropped 2 units not in Set 19 from your plans. \
                Dropped 1 extra copy: a plan holds at most 2 of a champion";
    assert!(error.ends_with(rest), "{error}");
}

#[test]
fn a_failed_write_keeps_going_and_retries() {
    let dir = TempDir::new("write-fails");
    // A file has the place of the plans' folder, so no write can succeed.
    let blocker = dir.join("data");
    fs::write(&blocker, "in the way").unwrap();
    let path = blocker.join("plans.json");
    let (mut s, disk) = Disk::open(catalog(), path.clone(), T0);
    let st = s.state();
    assert!(st.dirty && st.error.unwrap().contains("Couldn't save"));
    ok(&mut s, add("DA_Jinx19"));
    assert!(!save(&mut s, &disk));

    fs::remove_file(&blocker).unwrap();
    assert!(save(&mut s, &disk));
    let st = s.state();
    assert!(!st.dirty && st.error.is_none());
    let (again, _) = Disk::open(catalog(), path, T0);
    assert_eq!(again.active(), s.active());
}

#[test]
fn an_edit_made_during_a_write_waits_for_its_own() {
    let dir = TempDir::new("during");
    let (mut s, disk) = open(&dir);
    ok(&mut s, add("DA_Jinx19"));
    let first = s.unsaved().unwrap();
    ok(&mut s, add("DA_Lux19"));
    s.written(first.revision, disk.write(&first));
    assert!(s.state().dirty);
    assert!(save(&mut s, &disk));
    assert_eq!(read(&dir, "plans.json").plans, s.plans());
    assert_eq!(read(&dir, "plans.json.bak"), first);
}

#[test]
fn an_older_write_landing_late_changes_nothing() {
    let dir = TempDir::new("late");
    let (mut s, disk) = open(&dir);
    ok(&mut s, add("DA_Jinx19"));
    let older = s.unsaved().unwrap();
    ok(&mut s, add("DA_Lux19"));
    let newer = s.unsaved().unwrap();
    disk.write(&newer).unwrap();
    disk.write(&older).unwrap();
    assert_eq!(read(&dir, "plans.json"), newer);

    // Nor does hearing of it late clear what the newer one said.
    s.written(newer.revision, Err(std::io::Error::other("disk full")));
    s.written(older.revision, Ok(()));
    let st = s.state();
    assert!(st.dirty && st.error.unwrap().contains("disk full"));
    s.written(newer.revision, Ok(()));
    assert!(!s.state().dirty && s.state().error.is_none());
}
