//! The boards open in tabs, and which the shop marks.

use super::*;

/// Every tab as "name", or "name*" while it's lit.
fn tabs(st: &PlanState) -> Vec<String> {
    let name = |id: &str| &st.saved.iter().find(|p| p.id == id).unwrap().name;
    st.tabs
        .iter()
        .map(|t| format!("{}{}", name(&t.plan_id), if t.lit { "*" } else { "" }))
        .collect()
}

/// A comp's board in a new tab, by its name.
fn comp(s: &mut PlanStore, name: &str, unit_ids: &[&str]) -> String {
    let edit = PlanEdit::AddComp {
        name: Some(name.into()),
        unit_ids: unit_ids.iter().map(|id| id.to_string()).collect(),
        bonus_traits: Vec::new(),
        browsed: false,
    };
    ok(s, edit).active.id
}

/// As [`comp`], to have a look at.
fn browse(s: &mut PlanStore, name: &str, unit_id: &str) -> String {
    let edit = PlanEdit::AddComp {
        name: Some(name.into()),
        unit_ids: vec![unit_id.into()],
        bonus_traits: Vec::new(),
        browsed: true,
    };
    ok(s, edit).active.id
}

fn load(id: &str) -> PlanEdit {
    PlanEdit::Load { plan_id: id.into() }
}

fn duplicate(id: &str) -> PlanEdit {
    PlanEdit::Duplicate { plan_id: id.into() }
}

fn close(id: &str) -> PlanEdit {
    PlanEdit::Close { plan_id: id.into() }
}

fn light(id: &str, on: bool) -> PlanEdit {
    PlanEdit::Light {
        plan_id: id.into(),
        on,
    }
}

#[test]
fn a_board_opens_lit_while_there_is_room_and_only_the_player_changes_it() {
    let dir = TempDir::new("tabs-lit");
    let mut s = open(&dir);
    let a = comp(&mut s, "A", &["DA_Jinx19"]);
    let b = comp(&mut s, "B", &["DA_Lux19"]);
    let c = comp(&mut s, "C", &["DA_Ashe19"]);
    assert_eq!(tabs(&s.state()), ["A*", "B*", "C"]);

    // The one that's up goes out as any other does, and none has to be lit.
    ok(&mut s, load(&a));
    assert_eq!(tabs(&ok(&mut s, light(&a, false))), ["A", "B*", "C"]);
    assert_eq!(tabs(&ok(&mut s, light(&b, false))), ["A", "B", "C"]);
    assert_eq!(tabs(&ok(&mut s, load(&b))), ["A", "B", "C"]);
    assert!(s.lit().is_empty());

    ok(&mut s, light(&a, true));
    ok(&mut s, light(&b, true));
    assert_eq!(tabs(&ok(&mut s, load(&c))), ["A*", "B*", "C"]);
    // A third takes the place of one the player isn't on.
    assert_eq!(tabs(&ok(&mut s, light(&c, true))), ["A", "B*", "C*"]);
    assert_eq!(tabs(&ok(&mut s, light(&a, true))), ["A*", "B", "C*"]);

    // One put out, or closed, leaves the others as they are.
    assert_eq!(tabs(&ok(&mut s, light(&c, false))), ["A*", "B", "C"]);
    assert_eq!(tabs(&ok(&mut s, close(&a))), ["B", "C"]);
}

#[test]
fn one_board_is_lit_alone() {
    let dir = TempDir::new("tabs-lit-only");
    let mut s = open(&dir);
    let a = comp(&mut s, "A", &["DA_Jinx19"]);
    let b = comp(&mut s, "B", &["DA_Lux19"]);
    let only = |id: &str| PlanEdit::LightOnly { plan_id: id.into() };
    assert_eq!(tabs(&ok(&mut s, only(&a))), ["A*", "B"]);
    assert_eq!(refused(&mut s, only("pl_gone")), EditErrorCode::UnknownPlan);

    // The one that's up, when there's none to show.
    assert!(!s.light_active_if_none());
    ok(&mut s, light(&a, false));
    assert!(s.light_active_if_none());
    assert_eq!(tabs(&s.state()), ["A", "B*"]);
    assert_eq!(s.active().id, b);
}

#[test]
fn closing_a_tab_keeps_a_saved_board_and_throws_away_another() {
    let dir = TempDir::new("tabs-close");
    let mut s = open(&dir);
    let a = comp(&mut s, "A", &["DA_Jinx19"]);
    let b = comp(&mut s, "B", &["DA_Lux19"]);
    let c = comp(&mut s, "C", &["DA_Ashe19"]);
    let keep = PlanEdit::Rename {
        plan_id: b.clone(),
        name: "B".into(),
    };
    ok(&mut s, keep);
    ok(&mut s, load(&b));

    // The tab after it takes over, or the one before it when it was last.
    let st = ok(&mut s, close(&b));
    assert_eq!(
        (tabs(&st), st.saved.len()),
        (vec!["A*".into(), "C".into()], 3)
    );
    let st = ok(&mut s, close(&c));
    assert_eq!((tabs(&st), st.saved.len()), (vec!["A*".into()], 2));
    // The last one leaves an empty board.
    let st = ok(&mut s, close(&a));
    assert_eq!(tabs(&st), ["New board*"]);
    assert!(st.active.units.is_empty() && st.saved.len() == 2);

    // Opened again, a saved one is last.
    ok(&mut s, add("DA_Jinx19"));
    assert_eq!(tabs(&ok(&mut s, load(&b))), ["New board*", "B*"]);
    assert_eq!(refused(&mut s, close(&a)), EditErrorCode::UnknownPlan);
}

#[test]
fn a_duplicate_is_a_board_of_its_own() {
    let dir = TempDir::new("tabs-duplicate");
    let mut s = open(&dir);
    comp(&mut s, "A", &["DA_Jinx19"]);
    let first = ok(&mut s, bonus("DA_Frontman19", true)).active;
    let copy = ok(&mut s, duplicate(&first.id)).active;
    assert_eq!(
        (&copy.units, &copy.bonus_traits),
        (&first.units, &first.bonus_traits)
    );
    let st = ok(&mut s, add("DA_Lux19"));
    assert_eq!(tabs(&st), ["A*", "A copy*"]);
    assert_eq!(s.plans()[0], first);
    assert_eq!(ok(&mut s, duplicate(&copy.id)).active.name, "A copy");

    // One that isn't up is copied as well, and the copy is up.
    let again = ok(&mut s, duplicate(&first.id)).active;
    assert_eq!(again.units, first.units);
    assert_eq!(tabs(&s.state()), ["A*", "A copy*", "A copy", "A copy"]);
    assert_eq!(
        refused(&mut s, duplicate("pl_gone")),
        EditErrorCode::UnknownPlan
    );
}

#[test]
fn every_tab_has_its_own_team_code() {
    let dir = TempDir::new("tabs-codes");
    let mut s = open(&dir);
    let ids = ["DA_Jinx19", "DA_Lux19", "DA_Ashe19"];
    let plans = ids.map(|id| comp(&mut s, id, &[id]));
    let c = set19();
    let st = ok(&mut s, load(&plans[1]));
    assert_eq!(
        st.team_codes,
        ids.map(|id| team_code::export_units(&c, [id].into_iter()))
    );
    let st = ok(&mut s, close(&plans[0]));
    assert_eq!(st.team_codes.len(), st.tabs.len());
    assert_eq!(
        st.team_codes[0],
        team_code::export_units(&c, ["DA_Lux19"].into_iter())
    );
}

#[test]
fn a_board_keeps_its_colour_until_its_tab_closes() {
    let dir = TempDir::new("tabs-colors");
    let mut s = open(&dir);
    let units = [
        "DA_Jinx19",
        "DA_Lux19",
        "DA_Ashe19",
        "DA_Elise19",
        "DA_Olaf19",
    ];
    let ids = units.map(|id| comp(&mut s, id, &[id]));
    let color = |s: &PlanStore, id: &str| {
        let tabs = s.state().tabs;
        tabs.iter().find(|t| t.plan_id == id).map(|t| t.color)
    };
    let all = |s: &PlanStore| ids.each_ref().map(|id| color(s, id));
    let first = FlagColor::ALL.map(Some);
    assert_eq!(all(&s), first);

    // Whichever is up, and whichever the shop marks.
    for id in &ids {
        ok(&mut s, load(id));
        assert_eq!(all(&s), first);
        ok(&mut s, light(&ids[0], true));
        assert_eq!(all(&s), first);
    }

    // The next board takes the colour one left; the others' stay.
    ok(&mut s, close(&ids[1]));
    let new = comp(&mut s, "New", &["DA_Zoe19"]);
    assert_eq!(color(&s, &new), Some(FlagColor::Blue));
    assert_eq!(color(&s, &ids[2]), Some(FlagColor::Red));
}

#[test]
fn a_sixth_tab_is_refused_whatever_would_open_it() {
    let dir = TempDir::new("tabs-full");
    let mut s = open(&dir);
    let keep = |id: &str| PlanEdit::Rename {
        plan_id: id.into(),
        name: "Kept".into(),
    };
    let closed = comp(&mut s, "Closed", &["DA_Zoe19"]);
    ok(&mut s, keep(&closed));
    ok(&mut s, close(&closed));
    for id in ["DA_Jinx19", "DA_Lux19", "DA_Ashe19", "DA_Elise19"] {
        comp(&mut s, id, &[id]);
    }

    // The fifth is empty, so what opens takes its place.
    ok(&mut s, PlanEdit::New { name: None });
    let last = comp(&mut s, "Last", &["DA_Olaf19"]);
    assert_eq!(s.state().tabs.len(), MAX_TABS);
    ok(&mut s, keep(&last));

    let before = s.state();
    let openers = [
        PlanEdit::New { name: None },
        duplicate(&last),
        PlanEdit::SaveAs {
            name: "Copy".into(),
        },
        load(&closed),
        PlanEdit::AddComp {
            name: None,
            unit_ids: vec!["DA_Zoe19".into()],
            bonus_traits: Vec::new(),
            browsed: false,
        },
    ];
    for edit in openers {
        assert_eq!(refused(&mut s, edit), EditErrorCode::TooManyTabs);
    }
    assert_eq!(s.state(), before);

    // A saved one that's cleared keeps its tab.
    ok(&mut s, PlanEdit::Clear);
    let new = PlanEdit::New { name: None };
    assert_eq!(refused(&mut s, new), EditErrorCode::TooManyTabs);
    ok(&mut s, PlanEdit::Undo);

    // One that's open already still comes up, and closing one makes room.
    ok(&mut s, load(&before.tabs[0].plan_id));
    ok(&mut s, close(&last));
    assert_eq!(ok(&mut s, load(&closed)).tabs.len(), MAX_TABS);
}

#[test]
fn a_comp_browsed_takes_the_flag_of_the_blank_board_it_replaces() {
    let dir = TempDir::new("tabs-browsed-blank");
    let mut s = open(&dir);
    let blank = s.state().tabs[0].clone();
    browse(&mut s, "A", "DA_Jinx19");
    let st = s.state();
    assert_eq!(tabs(&st), ["A*"]);
    assert_eq!((st.tabs[0].color, st.tabs[0].browsed), (blank.color, true));

    let mut s = open(&TempDir::new("tabs-browsed-lit"));
    comp(&mut s, "Mine", &["DA_Zoe19"]);
    ok(&mut s, PlanEdit::New { name: None });
    browse(&mut s, "A", "DA_Jinx19");
    assert_eq!(tabs(&s.state()), ["Mine*", "A*"]);
}

#[test]
fn comps_browsed_share_a_tab_until_one_is_used() {
    let dir = TempDir::new("tabs-browsed");
    let mut s = open(&dir);
    let mine = comp(&mut s, "Mine", &["DA_Zoe19"]);
    browse(&mut s, "A", "DA_Jinx19");
    let before = s.state().tabs;
    let b = browse(&mut s, "B", "DA_Lux19");
    let st = s.state();
    assert_eq!(
        (tabs(&st), st.saved.len()),
        (vec!["Mine*".into(), "B*".into()], 2)
    );
    // Its flag and place are the last one's.
    assert_eq!(
        (st.tabs[1].color, st.tabs[1].browsed),
        (before[1].color, true)
    );
    // From another tab, too.
    ok(&mut s, load(&mine));
    let c = browse(&mut s, "C", "DA_Ashe19");
    assert_eq!(tabs(&s.state()), ["Mine*", "C*"]);
    assert_eq!(refused(&mut s, load(&b)), EditErrorCode::UnknownPlan);

    // Changed, even back again, saved, or its flag clicked, it's the player's.
    ok(&mut s, add("DA_Jinx19"));
    ok(&mut s, PlanEdit::Undo);
    let d = browse(&mut s, "D", "DA_Elise19");
    let keep = PlanEdit::Rename {
        plan_id: d,
        name: "D".into(),
    };
    ok(&mut s, keep);
    let e = browse(&mut s, "E", "DA_Olaf19");
    ok(&mut s, light(&e, true));
    assert_eq!(s.state().tabs.len(), MAX_TABS - 1);
    browse(&mut s, "F", "DA_Lux19");
    assert_eq!(tabs(&s.state()), ["Mine", "C*", "D", "E*", "F"]);
    // Every tab taken, one browsed still makes way.
    browse(&mut s, "G", "DA_Ashe19");
    assert_eq!(tabs(&s.state()), ["Mine", "C*", "D", "E*", "G"]);
    ok(&mut s, load(&c));
    assert_eq!(open(&dir).state().tabs, s.state().tabs);
}

#[test]
fn a_new_match_closes_every_tab() {
    let dir = TempDir::new("tabs-match");
    let mut s = open(&dir);
    let a = comp(&mut s, "A", &["DA_Jinx19"]);
    let keep = PlanEdit::Rename {
        plan_id: a.clone(),
        name: "A".into(),
    };
    ok(&mut s, keep);
    comp(&mut s, "B", &["DA_Lux19"]);
    ok(&mut s, light(&a, true));
    assert!(s.start_empty(T0));
    assert_eq!(tabs(&s.state()), ["New board*"]);
    assert_eq!(s.plans().len(), 2);
    assert!(!s.start_empty(T0));

    // A blank board beside a saved one that's open isn't a fresh start.
    ok(&mut s, load(&a));
    ok(&mut s, PlanEdit::New { name: None });
    assert!(s.start_empty(T0));
    assert_eq!(tabs(&s.state()), ["New board*"]);
}

#[test]
fn a_match_starts_on_the_comp_beside_an_unused_board() {
    let dir = TempDir::new("tabs-unused");
    let mut s = open(&dir);
    // The only board stays, blank or not.
    assert!(!s.leave_unused());
    let a = comp(&mut s, "A", &["DA_Jinx19"]);
    assert!(!s.leave_unused());

    ok(&mut s, PlanEdit::New { name: None });
    assert!(s.leave_unused());
    assert_eq!(tabs(&s.state()), ["A*"]);
    assert_eq!((&s.active().id, s.plans().len()), (&a, 1));

    // One with an emblem, or that undo could fill again, was used.
    ok(&mut s, PlanEdit::New { name: None });
    ok(&mut s, bonus("DA_Arcanist19", true));
    assert!(!s.leave_unused());
    ok(&mut s, PlanEdit::Clear);
    assert!(!s.leave_unused());
}

#[test]
fn tabs_are_kept_and_files_from_before_them_open() {
    let dir = TempDir::new("tabs-file");
    let mut s = open(&dir);
    let a = comp(&mut s, "A", &["DA_Jinx19"]);
    let b = comp(&mut s, "B", &["DA_Lux19"]);
    for (id, name) in [(&a, "A"), (&b, "B")] {
        let keep = PlanEdit::Rename {
            plan_id: id.clone(),
            name: name.into(),
        };
        ok(&mut s, keep);
    }
    comp(&mut s, "C", &["DA_Ashe19"]);
    ok(&mut s, light(&b, true));
    let tabs_were = s.state().tabs;
    assert_eq!(open(&dir).state().tabs, tabs_were);

    // Without tabs: what isn't saved, and the active board.
    let path = dir.join("plans.json");
    let mut json: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
    json.as_object_mut().unwrap().remove("tabs");
    json["active_id"] = b.into();
    fs::write(&path, json.to_string()).unwrap();
    assert_eq!(tabs(&open(&dir).state()), ["B*", "C"]);
}

#[test]
fn a_card_flies_the_flag_of_each_lit_board_that_wants_it() {
    let dir = TempDir::new("tabs-marks");
    let mut s = open(&dir);
    let a = comp(&mut s, "A", &["DA_Jinx19", "DA_Lux19", "DA_AkaliKDA19"]);
    comp(
        &mut s,
        "B",
        &["DA_Lux19", "DA_Ashe19", "DA_Akali_TrueDamage19"],
    );
    let shop = |s: &PlanStore, ids: &[&str]| -> Option<Vec<FlagColor>> {
        let kind = if ids.len() > 1 {
            SlotKind::Ambiguous
        } else {
            SlotKind::Resolved
        };
        let card = ShopSlot {
            kind,
            candidate_ids: ids.iter().map(|id| id.to_string()).collect(),
            changed: false,
            rect: NormRect {
                x: 0.1,
                y: 0.9,
                w: 0.1,
                h: 0.08,
            },
            traits: None,
            confirmed: false,
        };
        let frame = ShopFrame {
            epoch: 1,
            seq: 0,
            t_ms: T0,
            visible: true,
            slots: std::array::from_fn(|_| card.clone()),
        };
        let wanted = Wanted::lit(&s.lit(), s.revision());
        let marks = ShopMarker::default().read(&wanted, &frame, T0)?.marks;
        marks.into_iter().next().map(|m| m.flags)
    };
    // One board lit: marked, with no flags to tell apart.
    ok(&mut s, light(&a, false));
    assert_eq!(shop(&s, &["DA_Jinx19"]), None);
    assert_eq!(shop(&s, &["DA_Lux19"]), Some(vec![]));

    ok(&mut s, light(&a, true));
    let both = vec![FlagColor::Green, FlagColor::Blue];
    assert_eq!(shop(&s, &["DA_Jinx19"]), Some(vec![FlagColor::Green]));
    assert_eq!(shop(&s, &["DA_Ashe19"]), Some(vec![FlagColor::Blue]));
    assert_eq!(shop(&s, &["DA_Lux19"]), Some(both.clone()));
    assert_eq!(shop(&s, &["DA_Olaf19"]), None);
    let akalis = ["DA_AkaliKDA19", "DA_Akali_TrueDamage19"];
    assert_eq!(shop(&s, &akalis), Some(both));
}
