//! What's in `plans.json`: files from other versions, and the repair of odd ones.

use super::*;

/// Every field here is one that some version of the app refuses a file without, or reads. Taking one
/// out or renaming it loses the plans of whoever goes back a version.
#[test]
fn a_file_has_what_older_versions_read() {
    let mut s = new_store();
    let name = Some("Rock".into());
    edit_at_t0(&mut s, 0, PlanEdit::New { name }).unwrap();
    edit_at_t0(&mut s, 1, add_at("DA_Olaf19", 0, 3)).unwrap();
    for revision in 2..4 {
        let emblem = bonus("DA_DemonVision19", true);
        edit_at_t0(&mut s, revision, emblem).unwrap();
    }
    let id = "plan-1797000000000-1";
    let expected = json!({
        "format": 1,
        "revision": 4,
        "next_id": 2,
        "active_id": id,
        "tabs": [{ "plan_id": id, "color": "green", "lit": true, "browsed": false }],
        "plans": [{
            "id": id,
            "name": "Rock",
            "source": "mine",
            "saved": true,
            "units": [{ "unit_id": "DA_Olaf19", "hex": { "row": 0, "col": 3 } }],
            "summons": [{
                "summon_id": "TFT19_Demonvision_InfernalIdol",
                "hex": { "row": 0, "col": 2 },
            }],
            "bonus_traits": ["DA_DemonVision19", "DA_DemonVision19"],
            "updated_ms": T0,
            "schema": 2,
        }],
    });
    assert_eq!(saved(&s), expected);
    assert_eq!(opened(expected).plans(), s.plans());
}

#[test]
fn an_odd_file_is_repaired_and_the_player_told_what_was_dropped() {
    let mut s = new_store();
    ok(&mut s, add("DA_Jinx19"));
    let mut file = saved(&s);
    let good = file["plans"][0].clone();
    let mut odd = good.clone();
    odd["name"] = format!(" {} x", "é".repeat(MAX_NAME_CHARS - 1)).into();
    odd["schema"] = 0.into();
    let on = |unit_id: &str, row: u8, col: u8| json!({ "unit_id": unit_id, "hex": { "row": row, "col": col } });
    odd["units"] = json!([
        on("DA_BaronNashor19", 0, 3),
        on("DA_Jinx19", 0, 3), // Baron's hex
        on("DA_Lux19", 2, 6),
        on("DA_Gone17", 3, 3), // another set's
        on("DA_Annie19", 9, 0),
    ]);
    odd["bonus_traits"] = json!(["DA_Frontman19", "nope", "DA_Arcanist19", "DA_Frontman19"]);
    let mut nameless = good.clone();
    nameless["id"] = "".into();
    nameless["name"] = "  ".into();
    // The second repeats the first's id.
    file["plans"] = json!([good, odd, nameless]);
    file["active_id"] = "missing".into();

    let s = opened(file);
    let [good, odd, nameless] = s.plans() else {
        panic!("{:?}", s.plans())
    };
    assert_eq!(s.active(), good);
    assert!(odd.id != good.id && nameless.id != odd.id && !nameless.id.is_empty());
    assert_eq!(nameless.name, "Plan");
    assert_eq!(odd.name, "é".repeat(MAX_NAME_CHARS - 1));
    assert_eq!(odd.schema, PLAN_SCHEMA);
    // Jinx and Annie are auto-placed.
    let stand: Vec<_> = odd.units.iter().map(|u| (&*u.unit_id, u.hex)).collect();
    let expected = [
        ("DA_BaronNashor19", hex(0, 3)),
        ("DA_Jinx19", hex(3, 0)),
        ("DA_Lux19", hex(2, 6)),
        ("DA_Annie19", hex(0, 2)),
    ];
    assert_eq!(stand, expected);
    let bonus = ["DA_Arcanist19", "DA_Frontman19", "DA_Frontman19"];
    assert_eq!(odd.bonus_traits, bonus);
    let error = s.state().error.unwrap();
    assert_eq!(error, "Dropped 1 unit not in Set 19 from your plans");
}

#[test]
fn copies_past_two_are_dropped() {
    let mut s = new_store();
    ok(&mut s, add("DA_Jinx19"));
    let mut file = saved(&s);
    let jinx = json!({ "unit_id": "DA_Jinx19", "hex": null });
    file["plans"][0]["units"] = json!([jinx, jinx, jinx]);
    let s = opened(file);
    assert_eq!(hexes(&s), [hex(3, 0), hex(3, 6)]);
    assert!(s.state().error.unwrap().contains("1 extra copy"));
}

#[test]
fn plans_with_the_old_default_name_get_the_new_one() {
    let mut s = new_store();
    ok(&mut s, add("DA_Jinx19"));
    let mut file = saved(&s);
    let plan = file["plans"][0].clone();
    let named = |name: &str| {
        let mut plan = plan.clone();
        plan["name"] = name.into();
        plan
    };
    file["plans"] = ["New plan", "New plan 7", "New plan for Jinx"]
        .map(named)
        .to_vec()
        .into();
    let s = opened(file);
    let names: Vec<&str> = s.plans().iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names, ["New board", "New board 7", "New plan for Jinx"]);
}

/// Which plans the player saved wasn't written once: those with a board are kept, a blank one isn't.
#[test]
fn plans_from_before_saving_are_kept() {
    let mut s = new_store();
    ok(&mut s, add("DA_Jinx19"));
    let mut file = saved(&s);
    let mut old = file["plans"][0].clone();
    old.as_object_mut().unwrap().remove("saved").unwrap();
    old["name"] = "New board 2".into();
    let mut blank = old.clone();
    blank["id"] = "blank".into();
    blank["name"] = "New board 5".into();
    blank["units"] = json!([]);
    file["plans"] = json!([old, blank]);
    file["active_id"] = "blank".into();
    let s = opened(file);
    let plans: Vec<_> = (s.plans().iter())
        .map(|p| (p.name.as_str(), p.saved))
        .collect();
    assert_eq!(plans, [("New board 2", true), ("New board", false)]);
}

#[test]
fn plans_written_with_marks_goals_or_stars_load() {
    let mut s = new_store();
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
    // As earlier versions wrote it: an empty item list on each unit, and before that a marks
    // switch (Jinx's off), a shop goal or star levels.
    let mut file = saved(&s);
    let units = file["plans"][1]["units"].as_array_mut().unwrap();
    units[0]["marks"] = false.into();
    units[1]["marks"] = false.into();
    units[2]["marks"] = true.into();
    units[2]["items"] = json!([]);
    units[3]["goal"] = "off".into();
    units[4]["stars"] = 3.into();
    units[4]["goal"] = "three".into();

    let mut s = opened(file);
    let st = s.state();
    assert_eq!(st.error, None, "read as it is, no repair");
    assert!(!st.dirty);
    assert_eq!(st.revision, before.revision);
    assert_eq!(st.active.id, before.active.id);
    assert_eq!(st.active.units, before.active.units);
    // The old fields aren't written back.
    ok(&mut s, add("DA_Lux19"));
    let text = saved(&s).to_string();
    for field in ["\"marks\"", "\"goal\"", "\"stars\""] {
        assert!(!text.contains(field), "{field} written");
    }
}
