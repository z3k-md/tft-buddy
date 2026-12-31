//! Persistence: restarts, damaged and missing files, repair and failed writes.

use super::*;

#[test]
fn plans_survive_a_restart() {
    let dir = TempDir::new("persist");
    let mut s = open(&dir);
    ok(&mut s, add("DA_Jinx19"));
    ok(&mut s, bonus("DA_Frontman19", true));
    ok(
        &mut s,
        PlanEdit::New {
            name: Some("Second".into()),
        },
    );
    ok(&mut s, add_at("DA_BaronNashor19", 1, 2));
    let first = s.plans()[0].id.clone();
    ok(&mut s, PlanEdit::Load { plan_id: first });
    let before = s.state();
    drop(s);

    let mut s = open(&dir);
    let after = s.state();
    // Undo history isn't persisted.
    assert_eq!(
        after,
        PlanState {
            can_undo: false,
            ..before.clone()
        }
    );
    assert_eq!(after.revision, 5);
    // Edits carry on from the stored revision, and new ids don't collide.
    let st = ok(&mut s, PlanEdit::New { name: None });
    assert_eq!(st.revision, 6);
    assert_eq!(st.saved.len(), 3);

    let file: PlansFile =
        serde_json::from_str(&fs::read_to_string(dir.join("plans.json")).unwrap()).unwrap();
    assert_eq!(file.format, PLANS_FORMAT);
    assert_eq!(file.revision, 6);
    assert_eq!(file.active_id, st.active.id);
    // The .bak is the state before the last edit.
    let bak: PlansFile =
        serde_json::from_str(&fs::read_to_string(dir.join("plans.json.bak")).unwrap()).unwrap();
    assert_eq!(bak.revision, 5);
}

#[test]
fn a_damaged_file_falls_back_to_the_last_good_copy() {
    let dir = TempDir::new("corrupt");
    let mut s = open(&dir);
    ok(&mut s, add("DA_Jinx19"));
    let good = s.state();
    ok(&mut s, add("DA_Lux19"));
    drop(s);
    fs::write(dir.join("plans.json"), b"{ \"format\": 1, \"revis").unwrap();

    let mut s = open(&dir);
    let st = s.state();
    assert_eq!(st.active, good.active);
    assert_eq!(st.revision, good.revision);
    let error = st.error.clone().expect("the damage is reported");
    assert!(error.contains("restored the last good copy"), "{error}");
    assert!(dir.join("plans.json.damaged").exists());
    // plans.json was rewritten from the good copy, and the .bak wasn't replaced by the damage.
    let on_disk: PlansFile =
        serde_json::from_str(&fs::read_to_string(dir.join("plans.json")).unwrap()).unwrap();
    assert_eq!(on_disk.revision, good.revision);
    let read_bak = || -> PlansFile {
        serde_json::from_str(&fs::read_to_string(dir.join("plans.json.bak")).unwrap()).unwrap()
    };
    assert_eq!(
        read_bak().revision,
        good.revision,
        "the damage never becomes the .bak"
    );
    ok(&mut s, add("DA_Braum19"));
    // Now plans.json is a good copy again, so it rotates into the .bak as usual.
    assert_eq!(read_bak().revision, good.revision);
    // The message stays for the session.
    assert!(s.state().error.is_some());
}

#[test]
fn a_damaged_file_without_a_backup_starts_over() {
    let dir = TempDir::new("corrupt-nobak");
    fs::write(dir.join("plans.json"), b"not json").unwrap();
    let s = open(&dir);
    let st = s.state();
    assert_eq!(st.saved.len(), 1);
    assert!(st.active.units.is_empty());
    assert!(st.error.unwrap().contains("no good copy"));
    assert_eq!(
        fs::read(dir.join("plans.json.damaged")).unwrap(),
        b"not json"
    );
}

#[test]
fn a_file_from_a_newer_version_is_kept_aside() {
    let dir = TempDir::new("newer");
    let text = r#"{"format":99,"revision":1,"next_id":0,"active_id":"x","plans":[]}"#;
    fs::write(dir.join("plans.json"), text).unwrap();
    let s = open(&dir);
    assert!(s.state().error.unwrap().contains("newer TFT Buddy"));
    assert_eq!(
        fs::read_to_string(dir.join("plans.json.damaged")).unwrap(),
        text
    );
}

#[test]
fn a_missing_file_with_a_backup_loads_the_backup() {
    let dir = TempDir::new("bak-only");
    let mut s = open(&dir);
    ok(&mut s, add("DA_Jinx19"));
    ok(&mut s, add("DA_Lux19"));
    drop(s);
    // A crash between the two renames: only the .bak is left.
    fs::remove_file(dir.join("plans.json")).unwrap();
    let s = open(&dir);
    assert_eq!(s.revision(), 1);
    assert_eq!(s.active().units.len(), 1);
    assert!(s.state().error.is_none());
    assert!(dir.join("plans.json").exists());
}

#[test]
fn loading_repairs_the_plans() {
    let dir = TempDir::new("repair");
    let mut s = open(&dir);
    ok(&mut s, add("DA_Jinx19"));
    let id = s.active().id.clone();
    drop(s);
    let mut file: PlansFile =
        serde_json::from_str(&fs::read_to_string(dir.join("plans.json")).unwrap()).unwrap();
    let mut copy = file.plans[0].clone();
    copy.name = "  ".into();
    copy.units.push(PlanUnit::new("DA_Gone17", None));
    file.plans.push(copy); // repeats the id
    file.plans.push(Plan {
        id: String::new(),
        ..file.plans[0].clone()
    });
    file.active_id = "missing".into();
    fs::write(
        dir.join("plans.json"),
        serde_json::to_string(&file).unwrap(),
    )
    .unwrap();

    let s = open(&dir);
    let st = s.state();
    assert_eq!(st.saved.len(), 3);
    assert_eq!(
        st.active.id, id,
        "an unknown active id falls back to the first plan"
    );
    assert_eq!(st.saved[1].name, "Plan");
    assert_eq!(st.saved[1].unit_ids, ["DA_Jinx19"]);
    let ids: std::collections::HashSet<&str> = st.saved.iter().map(|p| p.id.as_str()).collect();
    assert_eq!(ids.len(), 3);
    assert!(!ids.contains(""));
    assert!(st.error.unwrap().contains("Dropped 1 unit"));
}

#[test]
fn one_line_says_what_was_damaged_and_what_was_dropped() {
    let dir = TempDir::new("notes");
    let mut s = open(&dir);
    ok(&mut s, add("DA_Jinx19"));
    drop(s);
    let mut file: PlansFile =
        serde_json::from_str(&fs::read_to_string(dir.join("plans.json")).unwrap()).unwrap();
    let units = &mut file.plans[0].units;
    for id in ["DA_Gone17", "DA_Gone17", "DA_Jinx19", "DA_Jinx19"] {
        units.push(PlanUnit::new(id, None));
    }
    fs::write(
        dir.join("plans.json.bak"),
        serde_json::to_string(&file).unwrap(),
    )
    .unwrap();
    fs::write(dir.join("plans.json"), b"").unwrap();

    let error = open(&dir).state().error.unwrap();
    assert!(error.starts_with("plans.json was damaged ("), "{error}");
    let rest = "); restored the last good copy. Dropped 2 units not in Set 19 from your plans. \
                Dropped 1 extra copy: a plan holds at most 2 of a champion";
    assert!(error.ends_with(rest), "{error}");
}

#[test]
fn plans_with_the_old_default_name_get_the_new_one() {
    let dir = TempDir::new("old-default-name");
    let mut s = open(&dir);
    ok(&mut s, add("DA_Jinx19"));
    let mut file: PlansFile =
        serde_json::from_str(&fs::read_to_string(dir.join("plans.json")).unwrap()).unwrap();
    drop(s);
    let plan = file.plans[0].clone();
    file.plans = ["New plan", "New plan 7", "New plan for Jinx"]
        .map(|name| Plan {
            name: name.into(),
            ..plan.clone()
        })
        .into();
    fs::write(
        dir.join("plans.json"),
        serde_json::to_string(&file).unwrap(),
    )
    .unwrap();

    let saved = open(&dir).state().saved;
    let names: Vec<&str> = saved.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names, ["New board", "New board 7", "New plan for Jinx"]);
}

/// Which plans the player saved wasn't written once: those with a board are kept, a blank one isn't.
#[test]
fn plans_from_before_saving_are_kept() {
    let dir = TempDir::new("before-saving");
    let mut s = open(&dir);
    ok(&mut s, add("DA_Jinx19"));
    drop(s);
    let path = dir.join("plans.json");
    let mut file: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
    let mut old = file["plans"][0].clone();
    old.as_object_mut().unwrap().remove("saved").unwrap();
    old["name"] = "New board 2".into();
    let mut blank = old.clone();
    blank["id"] = "blank".into();
    blank["name"] = "New board 5".into();
    blank["units"] = serde_json::json!([]);
    file["plans"] = serde_json::json!([old, blank]);
    file["active_id"] = "blank".into();
    fs::write(&path, file.to_string()).unwrap();

    let saved = open(&dir).state().saved;
    let plans: Vec<_> = saved.iter().map(|p| (p.name.as_str(), p.saved)).collect();
    assert_eq!(plans, [("New board 2", true), ("New board", false)]);
}

#[test]
fn a_failed_write_keeps_going_and_retries() {
    let dir = TempDir::new("write-fail");
    // The plans folder's place is taken by a file, so no write can succeed.
    let blocker = dir.join("data");
    fs::write(&blocker, b"in the way").unwrap();
    let path = blocker.join("plans.json");
    let mut s = PlanStore::open(catalog(), path.clone(), T0);
    let st = s.state();
    assert!(st.dirty);
    assert!(st.error.unwrap().contains("Couldn't save"));
    let st = ok(&mut s, add("DA_Jinx19"));
    assert!(st.dirty && st.revision == 1 && st.active.units.len() == 1);
    assert!(!persist(&mut s));

    fs::remove_file(&blocker).unwrap();
    assert!(persist(&mut s));
    assert!(!s.state().dirty && s.state().error.is_none());
    let st = ok(&mut s, add("DA_Lux19"));
    assert!(!st.dirty);
    drop(s);
    let s = PlanStore::open(catalog(), path, T0);
    assert_eq!(s.active().units.len(), 2);
}

#[test]
fn plans_written_with_marks_goals_or_stars_load() {
    let dir = TempDir::new("marks-old");
    let mut s = open(&dir);
    // The plan is the second, and active: loading keeps it so, not the first.
    ok(&mut s, add("DA_Jinx19"));
    ok(
        &mut s,
        PlanEdit::New {
            name: Some("Second".into()),
        },
    );
    for id in [
        "DA_Jinx19",
        "DA_Jinx19",
        "DA_Lux19",
        "DA_Ashe19",
        "DA_Annie19",
    ] {
        ok(&mut s, add(id));
    }
    let before = s.state();
    drop(s);
    // As earlier versions wrote it: an empty item list on each unit, and before that a marks
    // switch (Jinx's off), a shop goal or star levels.
    let path = dir.join("plans.json");
    let mut json: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
    let units = json["plans"][1]["units"].as_array_mut().unwrap();
    units[0]["marks"] = false.into();
    units[1]["marks"] = false.into();
    units[2]["marks"] = true.into();
    units[2]["items"] = serde_json::json!([]);
    units[3]["goal"] = "off".into();
    units[4]["stars"] = 3.into();
    units[4]["goal"] = "three".into();
    fs::write(&path, serde_json::to_string(&json).unwrap()).unwrap();

    let mut s = open(&dir);
    let st = s.state();
    assert_eq!(st.error, None, "read as it is, no repair");
    assert!(!st.dirty);
    assert_eq!(st.revision, before.revision);
    assert_eq!(st.active.id, before.active.id);
    assert_eq!(st.active.units, before.active.units);
    // The old fields aren't written back.
    ok(&mut s, add("DA_Lux19"));
    let text = fs::read_to_string(&path).unwrap();
    for field in ["\"marks\"", "\"goal\"", "\"stars\""] {
        assert!(!text.contains(field), "{field} written");
    }
}
