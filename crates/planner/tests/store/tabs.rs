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
    };
    ok(s, edit).active.id
}

fn load(id: &str) -> PlanEdit {
    PlanEdit::Load { plan_id: id.into() }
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

fn paint(id: &str, color: FlagColor) -> PlanEdit {
    PlanEdit::Paint {
        plan_id: id.into(),
        color,
    }
}

#[test]
fn one_light_follows_the_board_and_two_stay() {
    let dir = TempDir::new("tabs-lit");
    let mut s = open(&dir);
    let a = comp(&mut s, "A", &["DA_Jinx19"]);
    let b = comp(&mut s, "B", &["DA_Lux19"]);
    let c = comp(&mut s, "C", &["DA_Ashe19"]);
    assert_eq!(tabs(&s.state()), ["A", "B", "C*"]);
    assert_eq!(tabs(&ok(&mut s, load(&a))), ["A*", "B", "C"]);
    // The only light can't go out.
    assert_eq!(tabs(&ok(&mut s, light(&a, false))), ["A*", "B", "C"]);

    assert_eq!(tabs(&ok(&mut s, light(&b, true))), ["A*", "B*", "C"]);
    assert_eq!(tabs(&ok(&mut s, load(&c))), ["A*", "B*", "C"]);
    // A third takes the place of one the player isn't on.
    assert_eq!(tabs(&ok(&mut s, light(&c, true))), ["A", "B*", "C*"]);
    assert_eq!(tabs(&ok(&mut s, light(&a, true))), ["A*", "B", "C*"]);

    // One put out, or closed, leaves the other light on the board that's up.
    assert_eq!(tabs(&ok(&mut s, light(&c, false))), ["A", "B", "C*"]);
    ok(&mut s, light(&a, true));
    assert_eq!(tabs(&ok(&mut s, close(&a))), ["B", "C*"]);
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
        (vec!["A".into(), "C*".into()], 3)
    );
    let st = ok(&mut s, close(&c));
    assert_eq!((tabs(&st), st.saved.len()), (vec!["A*".into()], 2));
    // The last one leaves an empty board.
    let st = ok(&mut s, close(&a));
    assert_eq!(tabs(&st), ["New board*"]);
    assert!(st.active.units.is_empty() && st.saved.len() == 2);

    // Opened again, a saved one is last.
    ok(&mut s, add("DA_Jinx19"));
    assert_eq!(tabs(&ok(&mut s, load(&b))), ["New board", "B*"]);
    assert_eq!(refused(&mut s, close(&a)), EditErrorCode::UnknownPlan);
}

#[test]
fn a_duplicate_is_a_board_of_its_own() {
    let dir = TempDir::new("tabs-duplicate");
    let mut s = open(&dir);
    comp(&mut s, "A", &["DA_Jinx19"]);
    let first = ok(&mut s, bonus("DA_Frontman19", true)).active;
    let copy = ok(&mut s, PlanEdit::Duplicate).active;
    assert_eq!(
        (&copy.units, &copy.bonus_traits),
        (&first.units, &first.bonus_traits)
    );
    let st = ok(&mut s, add("DA_Lux19"));
    assert_eq!(tabs(&st), ["A", "A copy*"]);
    assert_eq!(s.plans()[0], first);
    assert_eq!(ok(&mut s, PlanEdit::Duplicate).active.name, "A copy");
}

#[test]
fn flags_differ_while_there_are_colours_for_all() {
    let dir = TempDir::new("tabs-colors");
    let mut s = open(&dir);
    let units = [
        "DA_Jinx19",
        "DA_Lux19",
        "DA_Ashe19",
        "DA_Elise19",
        "DA_Olaf19",
        "DA_Zoe19",
    ];
    let ids = units.map(|id| comp(&mut s, id, &[id]));
    let colors =
        |s: &PlanStore| -> Vec<FlagColor> { s.state().tabs.iter().map(|t| t.color).collect() };
    assert_eq!(colors(&s)[..5], FlagColor::ALL);
    assert_eq!(colors(&s)[5], FlagColor::Green, "they start over");

    // The two lit never share one.
    ok(&mut s, light(&ids[0], true));
    let lit: Vec<FlagColor> = s.lit().iter().map(|(_, color)| *color).collect();
    assert_ne!(lit[0], lit[1]);

    // A colour another board has changes hands.
    let (a, b) = (colors(&s)[1], colors(&s)[2]);
    ok(&mut s, paint(&ids[1], b));
    assert_eq!((colors(&s)[1], colors(&s)[2]), (b, a));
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
            confidence: 1.0,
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
        let marks = match_shop(&Wanted::lit(&s.lit(), s.revision()), &frame, T0).marks;
        marks.into_iter().next().map(|m| m.flags)
    };
    // One board lit: marked, with no flags to tell apart.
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
