//! The boards open in tabs, and which the shop marks.

use super::*;

/// Every tab as "name", or "name*" while it's lit.
fn tabs(st: &PlanState) -> Vec<String> {
    let name = |id: &str| &st.plans.iter().find(|p| p.id == id).unwrap().name;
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

/// A click on its tab.
fn load(id: &str) -> PlanEdit {
    PlanEdit::Load {
        plan_id: id.into(),
        picked: false,
    }
}

/// A click on it under Comps.
fn pick(id: &str) -> PlanEdit {
    PlanEdit::Load {
        plan_id: id.into(),
        picked: true,
    }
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
    let mut s = new_store();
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
    let mut s = new_store();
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
fn a_board_without_a_tab_cant_be_lit() {
    let mut s = new_store();
    let closed = comp(&mut s, "Closed", &["DA_Jinx19"]);
    let name = "Closed".into();
    let plan_id = closed.clone();
    ok(&mut s, PlanEdit::Rename { plan_id, name });
    comp(&mut s, "Open", &["DA_Lux19"]);
    ok(&mut s, close(&closed));
    let only = PlanEdit::LightOnly {
        plan_id: closed.clone(),
    };
    for edit in [only, light(&closed, true), light(&closed, false)] {
        assert_eq!(refused(&mut s, edit), EditErrorCode::UnknownPlan);
    }
    assert_eq!(tabs(&s.state()), ["Open*"]);
}

#[test]
fn closing_a_tab_keeps_a_saved_board_and_throws_away_another() {
    let mut s = new_store();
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
        (tabs(&st), st.plans.len()),
        (vec!["A*".into(), "C".into()], 3)
    );
    let st = ok(&mut s, close(&c));
    assert_eq!((tabs(&st), st.plans.len()), (vec!["A*".into()], 2));
    // The last one leaves an empty board.
    let st = ok(&mut s, close(&a));
    assert_eq!(tabs(&st), ["New board*"]);
    assert!(st.active.units.is_empty() && st.plans.len() == 2);

    // Opened again, a saved one is last.
    ok(&mut s, add("DA_Jinx19"));
    assert_eq!(tabs(&ok(&mut s, load(&b))), ["New board*", "B*"]);
    assert_eq!(refused(&mut s, close(&a)), EditErrorCode::UnknownPlan);
}

#[test]
fn a_duplicate_is_a_board_of_its_own() {
    let mut s = new_store();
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
    let mut s = new_store();
    let ids = ["DA_Jinx19", "DA_Lux19", "DA_Ashe19"];
    let plans = ids.map(|id| comp(&mut s, id, &[id]));
    let c = set19();
    let st = ok(&mut s, load(&plans[1]));
    assert_eq!(st.team_codes, ids.map(|id| team_code::export(&c, [id])));
    let st = ok(&mut s, close(&plans[0]));
    assert_eq!(st.team_codes.len(), st.tabs.len());
    assert_eq!(st.team_codes[0], team_code::export(&c, ["DA_Lux19"]));
}

#[test]
fn a_board_keeps_its_colour_until_its_tab_closes() {
    let mut s = new_store();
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
    let mut s = new_store();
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
    let mut s = new_store();
    let blank = s.state().tabs[0].clone();
    browse(&mut s, "A", "DA_Jinx19");
    let st = s.state();
    assert_eq!(tabs(&st), ["A*"]);
    assert_eq!((st.tabs[0].color, st.tabs[0].browsed), (blank.color, true));

    let mut s = new_store();
    comp(&mut s, "Mine", &["DA_Zoe19"]);
    ok(&mut s, PlanEdit::New { name: None });
    browse(&mut s, "A", "DA_Jinx19");
    assert_eq!(tabs(&s.state()), ["Mine*", "A*"]);
}

#[test]
fn comps_browsed_share_a_tab_until_one_is_used() {
    let mut s = new_store();
    let mine = comp(&mut s, "Mine", &["DA_Zoe19"]);
    browse(&mut s, "A", "DA_Jinx19");
    let before = s.state().tabs;
    let b = browse(&mut s, "B", "DA_Lux19");
    let st = s.state();
    assert_eq!(
        (tabs(&st), st.plans.len()),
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
    assert_eq!(opened(saved(&s)).state().tabs, s.state().tabs);
}

#[test]
fn a_new_match_closes_every_tab() {
    let mut s = new_store();
    let a = comp(&mut s, "A", &["DA_Jinx19"]);
    let keep = PlanEdit::Rename {
        plan_id: a.clone(),
        name: "A".into(),
    };
    ok(&mut s, keep);
    comp(&mut s, "B", &["DA_Lux19"]);
    ok(&mut s, light(&a, true));
    assert!(s.end_match(LATER, LATER));
    assert_eq!(tabs(&s.state()), ["New board*"]);
    assert_eq!(s.plans().len(), 2);
    assert!(!s.end_match(LATER, LATER));

    // A blank board beside a saved one that's open isn't a fresh start.
    ok(&mut s, load(&a));
    ok(&mut s, PlanEdit::New { name: None });
    assert!(s.end_match(LATER, LATER));
    assert_eq!(tabs(&s.state()), ["New board*"]);
}

/// The match is found to be over only a while after its last shop, and by then the player may have
/// built a comp for the next one.
#[test]
fn what_was_built_since_the_last_match_was_played_stays() {
    let keep = |id: &str| PlanEdit::Rename {
        plan_id: id.into(),
        name: "Kept".into(),
    };
    let mut s = new_store();
    let saved_one = comp(&mut s, "Saved", &["DA_Zoe19"]);
    ok(&mut s, keep(&saved_one));
    ok(&mut s, close(&saved_one));
    comp(&mut s, "A", &["DA_Jinx19"]);
    let played = comp(&mut s, "B", &["DA_Lux19"]);
    let played_until = s.active().updated_ms;

    // Built since: it stays as it is, undo and all, but for the flag the two left it none of.
    let built = comp(&mut s, "C", &["DA_Ashe19"]);
    ok(&mut s, add("DA_Elise19"));
    assert_eq!(tabs(&s.state()), ["A*", "B*", "C"]);
    assert!(s.end_match(played_until, LATER));
    let st = s.state();
    assert_eq!(tabs(&st), ["C*"]);
    assert_eq!((st.active.units.len(), st.can_undo), (2, true));
    assert!(!s.end_match(played_until, LATER), "nothing left of it");

    // With one of the last match's up, what was built since takes over, and a saved one opened since
    // is as good.
    let played = comp(&mut s, &played, &["DA_Lux19"]);
    let played_until = s.active().updated_ms;
    ok(&mut s, load(&saved_one));
    ok(&mut s, load(&built));
    ok(&mut s, add("DA_Olaf19"));
    ok(&mut s, load(&played));
    assert!(s.end_match(played_until, LATER));
    assert_eq!(s.active().id, saved_one);
    assert_eq!(tabs(&s.state()), ["C*", "Kept"]);

    // Only looked at since, a board is still the last match's.
    let played = comp(&mut s, "D", &["DA_Lux19"]);
    let played_until = s.active().updated_ms;
    ok(&mut s, load(&built));
    ok(&mut s, load(&played));
    assert!(s.end_match(played_until, LATER));
    assert_eq!(tabs(&s.state()), ["New board*"]);
}

/// Picked under Comps since, a board is for the next match, though its tab was open already, or it
/// was up.
#[test]
fn a_comp_picked_since_the_last_match_was_played_stays() {
    let mut s = new_store();
    let a = comp(&mut s, "A", &["DA_Jinx19"]);
    comp(&mut s, "B", &["DA_Lux19"]);
    let played_until = s.active().updated_ms;
    ok(&mut s, pick(&a));
    assert!(s.end_match(played_until, LATER));
    assert_eq!(tabs(&s.state()), ["A*"]);

    let played_until = ok(&mut s, add("DA_Lux19")).active.updated_ms;
    ok(&mut s, pick(&a));
    assert!(!s.end_match(played_until, LATER));
    assert_eq!((&s.active().id, s.state().can_undo), (&a, true));
}

/// Closing its tab would throw it away, undo and all, and nobody was asked.
#[test]
fn a_saved_board_that_was_cleared_outlives_the_match() {
    let save = || PlanEdit::SaveAs {
        name: "Mine".into(),
    };
    let mut s = new_store();
    let mine = comp(&mut s, "Comp", &["DA_Jinx19"]);
    ok(&mut s, save());
    ok(&mut s, PlanEdit::Clear);
    comp(&mut s, "B", &["DA_Lux19"]);
    assert_eq!(tabs(&s.state()), ["Mine*", "B*"]);

    // The next match starts on a blank board all the same, and only once.
    assert!(s.end_match(LATER, LATER));
    assert_eq!(tabs(&s.state()), ["Mine*", "New board*"]);
    assert!(s.active().units.is_empty() && s.active().id != mine);
    assert!(!s.end_match(LATER, LATER));

    // What was built for it gets a flag: the empty one has nothing to mark.
    let mut s = new_store();
    comp(&mut s, "Comp", &["DA_Jinx19"]);
    ok(&mut s, save());
    ok(&mut s, PlanEdit::Clear);
    let played_until = {
        comp(&mut s, "B", &["DA_Lux19"]);
        s.active().updated_ms
    };
    comp(&mut s, "C", &["DA_Ashe19"]);
    assert_eq!(tabs(&s.state()), ["Mine*", "B*", "C"]);
    assert!(s.end_match(played_until, LATER));
    assert_eq!(tabs(&s.state()), ["Mine*", "C*"]);

    // It's still there to undo.
    let mine = s.plans()[0].id.clone();
    ok(&mut s, load(&mine));
    assert_eq!(ok(&mut s, PlanEdit::Undo).active.units.len(), 1);
}

/// A flag put out by hand stays out.
#[test]
fn the_last_matchs_end_lights_no_board_the_player_put_out() {
    let mut s = new_store();
    comp(&mut s, "A", &["DA_Jinx19"]);
    let played_until = s.active().updated_ms;
    let built = comp(&mut s, "B", &["DA_Lux19"]);
    ok(&mut s, light(&built, false));
    assert!(s.end_match(played_until, LATER));
    assert_eq!(tabs(&s.state()), ["B"]);
}

#[test]
fn a_match_starts_on_the_comp_beside_an_unused_board() {
    let mut s = new_store();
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
    let mut s = new_store();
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
    let mut file = saved(&s);
    assert_eq!(opened(file.clone()).state().tabs, s.state().tabs);

    // Without tabs: what isn't saved, and the active board.
    file.as_object_mut().unwrap().remove("tabs");
    file["active_id"] = b.into();
    assert_eq!(tabs(&opened(file).state()), ["B*", "C"]);
}

#[test]
fn a_card_flies_the_flag_of_each_lit_board_that_wants_it() {
    let mut s = new_store();
    let a = comp(&mut s, "A", &["DA_Jinx19", "DA_Lux19", "DA_AkaliKDA19"]);
    comp(
        &mut s,
        "B",
        &["DA_Lux19", "DA_Ashe19", "DA_Akali_TrueDamage19"],
    );
    let shop = |s: &PlanStore, ids: &[&str]| -> Option<Vec<FlagColor>> {
        let card = marks::slot(ids, 0.1);
        let wanted = Wanted::lit(s.lit());
        let read = ShopMarker::default().read(&wanted, &marks::with_first(0, T0, card), T0)?;
        let first = read.marks.into_iter().find(|m| m.index == 0)?;
        Some(first.flags)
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

    // One lit with no champions left still takes two to tell apart.
    ok(&mut s, load(&a));
    ok(&mut s, PlanEdit::Clear);
    assert_eq!(shop(&s, &["DA_Lux19"]), Some(vec![FlagColor::Blue]));
}
