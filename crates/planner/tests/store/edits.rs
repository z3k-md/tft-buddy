//! The store: opening, edits, auto-placement, plans and errors.

use super::*;

#[test]
fn a_first_start_has_one_empty_plan_on_disk() {
    let dir = TempDir::new("first");
    let s = open(&dir);
    let st = s.state();
    assert_eq!(st.revision, 0);
    assert_eq!(st.saved.len(), 1);
    assert_eq!(st.active.name, "New board");
    assert!(st.active.units.is_empty());
    assert!(!st.dirty && st.error.is_none() && !st.can_undo);
    assert_eq!(
        *active_code(&st),
        TeamCodeExport::Refused {
            reason: ExportRefusal::Empty,
            missing: vec![]
        }
    );
    assert!(dir.join("plans.json").exists());
}

#[test]
fn auto_placement_puts_front_liners_front_and_the_rest_back() {
    let dir = TempDir::new("place");
    let mut s = open(&dir);
    ok(&mut s, add("DA_Braum19")); // tank → (0,3)
    ok(&mut s, add("DA_Jinx19")); // carry → (3,0)
    ok(&mut s, add("DA_Lux19")); // caster → (3,6)
    ok(&mut s, add("DA_Briar19")); // assassin → (0,2)
    ok(&mut s, add("DA_BaronNashor19")); // one hex, like everyone → (0,4)
    ok(&mut s, add("DA_Jinx19")); // a second Jinx → (3,1)
    assert_eq!(
        hexes(&s),
        [
            hex(0, 3),
            hex(3, 0),
            hex(3, 6),
            hex(0, 2),
            hex(0, 4),
            hex(3, 1)
        ]
    );
}

#[test]
fn a_unit_put_in_for_another_takes_its_hex_or_goes_where_its_role_stands() {
    let dir = TempDir::new("replace");
    let mut s = open(&dir);
    ok(&mut s, add_at("DA_Braum19", 0, 5));
    ok(&mut s, add_at("DA_Jinx19", 3, 2));
    let put_in = |index, unit_id: &str| PlanEdit::Replace {
        index,
        unit_id: unit_id.into(),
    };
    // One front-liner for another.
    ok(&mut s, put_in(0, "DA_Briar19"));
    assert_eq!(hexes(&s), [hex(0, 5), hex(3, 2)]);
    // A front-liner for a carry stands in front.
    let st = ok(&mut s, put_in(1, "DA_Braum19"));
    assert_eq!(hexes(&s), [hex(0, 5), hex(0, 3)]);
    assert_eq!(st.active.units[1].unit_id, "DA_Braum19");
    // One step to undo.
    let st = ok(&mut s, PlanEdit::Undo);
    assert_eq!(st.active.units[1].unit_id, "DA_Jinx19");
    assert_eq!(hexes(&s), [hex(0, 5), hex(3, 2)]);

    assert_eq!(
        refused(&mut s, put_in(2, "DA_Braum19")),
        EditErrorCode::BadIndex
    );
    assert_eq!(
        refused(&mut s, put_in(0, "DA_Nobody")),
        EditErrorCode::UnknownUnit
    );
    ok(&mut s, add("DA_Briar19"));
    assert_eq!(
        refused(&mut s, put_in(1, "DA_Briar19")),
        EditErrorCode::TooManyCopies
    );
}

#[test]
fn a_unit_added_onto_others_bumps_them_to_auto_placement() {
    let dir = TempDir::new("bump");
    let mut s = open(&dir);
    ok(&mut s, add("DA_Braum19")); // (0,3)
    ok(&mut s, add("DA_Briar19")); // (0,2)
    ok(&mut s, add("DA_BaronNashor19")); // (0,4)
    let before = hexes(&s);
    // A second Braum onto Baron: Baron steps aside to the next front hex.
    ok(&mut s, add_at("DA_Braum19", 0, 4));
    assert_eq!(hexes(&s), [hex(0, 3), hex(0, 2), hex(0, 1), hex(0, 4)]);
    // Baron dropped onto Briar bumps only her.
    ok(&mut s, add_at("DA_BaronNashor19", 0, 2));
    assert_eq!(hexes(&s)[..4], [hex(0, 3), hex(0, 5), hex(0, 1), hex(0, 4)]);
    assert_eq!(hexes(&s)[4], hex(0, 2));
    // Off the board is still refused, and each drop is one undo step.
    assert_eq!(
        refused(&mut s, add_at("DA_Jinx19", 0, 7)),
        EditErrorCode::BadHex
    );
    ok(&mut s, PlanEdit::Undo);
    ok(&mut s, PlanEdit::Undo);
    assert_eq!(hexes(&s), before);
}

#[test]
fn a_full_side_spills_and_only_a_full_board_leaves_units_off() {
    let dir = TempDir::new("full");
    let mut s = open(&dir);
    fill(&mut s, Some(true), 14);
    // Rows 0 and 1 are full: a front-liner spills into row 2, nearest the front.
    fill(&mut s, Some(true), 1);
    assert_eq!(s.active().units[14].hex.map(|h| h.row), Some(2));
    fill(&mut s, Some(false), 13);
    let placed = s.active().units.iter().filter(|u| u.hex.is_some()).count();
    assert_eq!(placed, 28);
    // The board is full: the next unit has nowhere to go.
    fill(&mut s, Some(false), 1);
    assert_eq!(s.active().units.last().unwrap().hex, None);
    // Nor for Baron.
    ok(&mut s, add("DA_BaronNashor19"));
    assert_eq!(s.active().units.last().unwrap().hex, None);
}

#[test]
fn add_remove_place_and_swap() {
    let dir = TempDir::new("edits");
    let mut s = open(&dir);
    ok(&mut s, add("DA_Braum19"));
    ok(&mut s, add("DA_Jinx19"));
    ok(&mut s, add_at("DA_Lux19", 2, 2));
    assert_eq!(
        refused(&mut s, add("DA_Nobody19")),
        EditErrorCode::UnknownUnit
    );
    assert_eq!(
        refused(&mut s, add_at("DA_Lux19", 4, 0)),
        EditErrorCode::BadHex
    );
    assert_eq!(
        refused(&mut s, add_at("DA_Lux19", 0, 7)),
        EditErrorCode::BadHex
    );

    // Place
    let place = |index, row, col| PlanEdit::Place {
        index,
        hex: Hex { row, col },
    };
    ok(&mut s, place(0, 1, 1));
    ok(&mut s, place(0, 1, 1)); // onto its own hex: fine
    assert_eq!(refused(&mut s, place(0, 3, 0)), EditErrorCode::Occupied);
    assert_eq!(refused(&mut s, place(0, 3, 7)), EditErrorCode::BadHex);
    assert_eq!(refused(&mut s, place(9, 0, 0)), EditErrorCode::BadIndex);

    // Swap.
    ok(&mut s, PlanEdit::Swap { a: 0, b: 1 });
    assert_eq!(hexes(&s), [hex(3, 0), hex(1, 1), hex(2, 2)]);
    assert_eq!(
        refused(&mut s, PlanEdit::Swap { a: 1, b: 1 }),
        EditErrorCode::BadIndex
    );
    assert_eq!(
        refused(&mut s, PlanEdit::Swap { a: 0, b: 3 }),
        EditErrorCode::BadIndex
    );
    ok(&mut s, add_at("DA_BaronNashor19", 0, 0));
    fill(&mut s, Some(false), 12); // rows 2 and 3 fill up
    // Baron swaps onto a back-liner's corner hex (3,6) like anyone.
    let corner = s
        .active()
        .units
        .iter()
        .position(|u| u.hex == hex(3, 6))
        .unwrap();
    ok(&mut s, PlanEdit::Swap { a: 3, b: corner });
    assert_eq!(s.active().units[3].hex, hex(3, 6));
    assert_eq!(s.active().units[corner].hex, hex(0, 0));

    // Remove keeps the order.
    let n = s.active().units.len();
    ok(&mut s, PlanEdit::Remove { index: 0 });
    assert_eq!(s.active().units.len(), n - 1);
    assert_eq!(s.active().units[0].unit_id, "DA_Jinx19");
    assert_eq!(
        refused(&mut s, PlanEdit::Remove { index: n }),
        EditErrorCode::BadIndex
    );

    ok(&mut s, PlanEdit::Clear);
    assert!(s.active().units.is_empty());
}

#[test]
fn plus_one_traits() {
    let dir = TempDir::new("bonus");
    let mut s = open(&dir);
    // Kept in catalog order, including repeated copies.
    ok(&mut s, bonus("DA_Frontman19", true));
    ok(&mut s, bonus("DA_Arcanist19", true));
    let st = ok(&mut s, bonus("DA_Arcanist19", true));
    assert_eq!(
        st.active.bonus_traits,
        ["DA_Arcanist19", "DA_Arcanist19", "DA_Frontman19"]
    );
    assert_eq!(
        refused(&mut s, bonus("DA_Nothing19", true)),
        EditErrorCode::UnknownTrait
    );
    // A unit's own one-unit trait has no emblem.
    let unique = set19().traits.iter().find(|t| t.unique).unwrap().id.clone();
    assert_eq!(
        refused(&mut s, bonus(&unique, true)),
        EditErrorCode::UnknownTrait
    );
    let st = ok(&mut s, bonus("DA_Frontman19", false));
    assert_eq!(st.active.bonus_traits, ["DA_Arcanist19", "DA_Arcanist19"]);
    let st = ok(&mut s, PlanEdit::Undo);
    assert_eq!(
        st.active.bonus_traits,
        ["DA_Arcanist19", "DA_Arcanist19", "DA_Frontman19"]
    );
    // Clear empties the board, +1 traits included, and a copy keeps them.
    ok(
        &mut s,
        PlanEdit::SaveAs {
            name: "Copy".into(),
        },
    );
    assert_eq!(s.active().bonus_traits.len(), 3);
    let st = ok(&mut s, PlanEdit::Clear);
    assert!(st.active.bonus_traits.is_empty());
}

#[test]
fn matching_emblems_survive_reload_and_come_off_one_at_a_time() {
    let dir = TempDir::new("heartsteel");
    let mut s = open(&dir);
    let heart = "DA_Heartsteel19";
    ok(&mut s, bonus(heart, true));
    ok(&mut s, bonus(heart, true));
    drop(s);

    let mut s = open(&dir);
    assert_eq!(s.active().bonus_traits, [heart, heart]);
    let st = ok(&mut s, bonus(heart, false));
    assert_eq!(st.active.bonus_traits, [heart]);
    let st = ok(&mut s, PlanEdit::Undo);
    assert_eq!(st.active.bonus_traits, [heart, heart]);
    for _ in 0..3 {
        ok(&mut s, bonus(heart, false));
    }
    assert!(s.active().bonus_traits.is_empty());
    assert_eq!(ok(&mut s, PlanEdit::Undo).active.bonus_traits, [heart]);
}

#[test]
fn a_stale_revision_is_refused() {
    let dir = TempDir::new("stale");
    let mut s = open(&dir);
    ok(&mut s, add("DA_Jinx19"));
    let e = s.edit(0, add("DA_Lux19"), &[], T0).unwrap_err();
    assert_eq!(e.code, EditErrorCode::StaleRevision);
    assert_eq!(s.revision(), 1);
    assert_eq!(s.active().units.len(), 1);
}

#[test]
fn revisions_count_applied_edits_only() {
    let dir = TempDir::new("revision");
    let mut s = open(&dir);
    let st = ok(&mut s, add("DA_Jinx19"));
    assert_eq!(st.revision, 1);
    refused(&mut s, add("nobody"));
    assert_eq!(s.revision(), 1);
    // An edit that changes nothing is still applied, but leaves no undo step.
    ok(&mut s, PlanEdit::Undo);
    let st = ok(&mut s, PlanEdit::Clear);
    assert_eq!(st.revision, 3);
    assert!(!st.can_undo);
}

#[test]
fn plans_new_save_as_load_rename_delete() {
    let dir = TempDir::new("plans");
    let mut s = open(&dir);
    let first = s.active().id.clone();
    ok(&mut s, add("DA_Jinx19"));
    let st = ok(&mut s, PlanEdit::New { name: None });
    assert_eq!(st.active.name, "New board");
    assert!(st.active.units.is_empty());
    let second = st.active.id.clone();
    ok(&mut s, add("DA_Elise19"));
    let st = ok(
        &mut s,
        PlanEdit::New {
            name: Some("  Reroll  ".into()),
        },
    );
    assert_eq!(st.active.name, "Reroll");
    ok(&mut s, add("DA_Elise19"));
    assert_eq!(
        refused(
            &mut s,
            PlanEdit::New {
                name: Some("   ".into())
            }
        ),
        EditErrorCode::BadName
    );
    assert_eq!(
        refused(
            &mut s,
            PlanEdit::New {
                name: Some("x".repeat(61))
            }
        ),
        EditErrorCode::BadName
    );

    ok(
        &mut s,
        PlanEdit::Load {
            plan_id: first.clone(),
        },
    );
    // Never saved: saved where it is.
    let save_as = |name: &str| PlanEdit::SaveAs { name: name.into() };
    let st = ok(&mut s, save_as("Jinx"));
    assert_eq!((&st.active.id, st.active.name.as_str()), (&first, "Jinx"));
    assert!(st.active.saved && st.saved.len() == 3);
    let st = ok(&mut s, save_as("Jinx copy"));
    assert_eq!(st.active.name, "Jinx copy");
    assert_eq!(st.active.units.len(), 1);
    assert_ne!(st.active.id, first);
    let copy = st.active.id.clone();
    assert_eq!(
        st.saved.iter().map(|p| p.id.as_str()).collect::<Vec<_>>(),
        [
            first.as_str(),
            second.as_str(),
            st.saved[2].id.as_str(),
            copy.as_str()
        ]
    );
    assert_eq!(
        refused(&mut s, PlanEdit::SaveAs { name: "".into() }),
        EditErrorCode::BadName
    );
    assert_eq!(
        refused(
            &mut s,
            PlanEdit::Load {
                plan_id: "nope".into()
            }
        ),
        EditErrorCode::UnknownPlan
    );

    let st = ok(
        &mut s,
        PlanEdit::Rename {
            plan_id: second.clone(),
            name: "Fast 9".into(),
        },
    );
    assert_eq!(st.saved[1].name, "Fast 9");
    assert_eq!(st.active.id, copy);
    assert_eq!(
        refused(
            &mut s,
            PlanEdit::Rename {
                plan_id: "nope".into(),
                name: "x".into()
            }
        ),
        EditErrorCode::UnknownPlan
    );
    assert_eq!(
        refused(
            &mut s,
            PlanEdit::Rename {
                plan_id: second.clone(),
                name: " ".into()
            }
        ),
        EditErrorCode::BadName
    );

    // Deleting the active last plan activates the one before it.
    let st = ok(
        &mut s,
        PlanEdit::Delete {
            plan_id: copy.clone(),
        },
    );
    assert_eq!(st.active.name, "Reroll");
    // Deleting the active first plan activates the one now in its place.
    ok(
        &mut s,
        PlanEdit::Load {
            plan_id: first.clone(),
        },
    );
    let st = ok(&mut s, PlanEdit::Delete { plan_id: first });
    assert_eq!(st.active.id, second);
    // Deleting another plan keeps the active one.
    let reroll = st.saved[1].id.clone();
    let st = ok(&mut s, PlanEdit::Delete { plan_id: reroll });
    assert_eq!(st.active.id, second);
    assert_eq!(
        refused(
            &mut s,
            PlanEdit::Delete {
                plan_id: "nope".into()
            }
        ),
        EditErrorCode::UnknownPlan
    );
    // Deleting the only plan leaves a new empty one.
    let st = ok(&mut s, PlanEdit::Delete { plan_id: second });
    assert_eq!(st.saved.len(), 1);
    assert!(st.active.units.is_empty());
}

#[test]
fn delete_before_the_active_plan_keeps_it_active() {
    let dir = TempDir::new("delete-before");
    let mut s = open(&dir);
    let first = ok(&mut s, add("DA_Jinx19")).active.id;
    ok(&mut s, PlanEdit::New { name: None });
    let second = s.active().id.clone();
    let st = ok(&mut s, PlanEdit::Delete { plan_id: first });
    assert_eq!(st.active.id, second);
}

#[test]
fn ids_are_unique_and_never_reused() {
    let dir = TempDir::new("ids");
    let mut s = open(&dir);
    let mut seen = vec![s.active().id.clone()];
    for _ in 0..5 {
        let st = ok(&mut s, PlanEdit::New { name: None });
        let id = st.active.id.clone();
        ok(
            &mut s,
            PlanEdit::Delete {
                plan_id: id.clone(),
            },
        );
        assert!(!seen.contains(&id));
        seen.push(id);
    }
    // Same clock, still new ids.
    let rev = s.revision();
    s.edit(rev, PlanEdit::New { name: None }, &[], T0).unwrap();
    ok(&mut s, add("DA_Jinx19"));
    let rev = s.revision();
    s.edit(rev, PlanEdit::New { name: None }, &[], T0).unwrap();
    assert_eq!(s.plans().len(), 2);
    let ids: Vec<&str> = s.plans().iter().map(|p| p.id.as_str()).collect();
    let mut dedup = ids.clone();
    dedup.sort();
    dedup.dedup();
    assert_eq!(dedup.len(), ids.len());
}

#[test]
fn a_new_match_starts_on_an_empty_plan() {
    let dir = TempDir::new("start-empty");
    let mut s = open(&dir);
    // Already empty: nothing to do.
    let revision = s.revision();
    assert!(!s.start_empty(T0));
    assert_eq!(s.revision(), revision);

    // Of the boards of the match just played, only those the player named stay, whole; the undo
    // history goes.
    let comp = PlanEdit::AddComp {
        name: Some("Reroll Lux".into()),
        unit_ids: vec!["DA_Lux19".into()],
        bonus_traits: Vec::new(),
        browsed: false,
    };
    ok(&mut s, add("DA_Elise19"));
    ok(&mut s, comp.clone());
    ok(&mut s, PlanEdit::New { name: None });
    ok(&mut s, add("DA_Jinx19"));
    let plan_id = s.active().id.clone();
    let played = ok(
        &mut s,
        PlanEdit::Rename {
            plan_id,
            name: "New board".into(),
        },
    )
    .active;
    assert!(played.saved);
    ok(&mut s, comp);
    assert_eq!(s.plans().len(), 4);
    let revision = s.revision();
    assert!(s.start_empty(T0));
    persist(&mut s);
    assert_eq!(s.revision(), revision + 1);
    let state = s.state();
    assert_eq!(state.active.name, "New board");
    assert!(state.active.units.is_empty() && !state.active.saved && !state.can_undo);
    assert_eq!(s.plans(), [played, state.active.clone()]);
    assert_eq!(open(&dir).state().active, state.active);

    // Emblems alone go too, and the plan they were on with them.
    ok(&mut s, bonus("DA_Arcanist19", true));
    assert!(s.start_empty(T0));
    assert!(s.active().bonus_traits.is_empty());
    assert_eq!(s.plans().len(), 2);

    // A blank one stays, but not the unsaved ones beside it, nor what undo could bring back to it.
    ok(&mut s, add("DA_Jinx19"));
    let blank = ok(&mut s, PlanEdit::New { name: None }).active.id;
    assert!(s.start_empty(T0));
    assert_eq!((&s.active().id, s.plans().len()), (&blank, 2));
    ok(&mut s, add("DA_Jinx19"));
    ok(&mut s, PlanEdit::Clear);
    assert!(s.start_empty(T0));
    assert!(!s.state().can_undo && s.plans().len() == 2);
}

#[test]
fn a_board_left_empty_goes_unless_it_is_saved_and_open() {
    let dir = TempDir::new("no-empties");
    let mut s = open(&dir);
    let names =
        |st: &PlanState| -> Vec<String> { st.saved.iter().map(|p| p.name.clone()).collect() };
    let new = |name: Option<&str>| PlanEdit::New {
        name: name.map(Into::into),
    };

    // A new board made on an empty one takes its place, and its name.
    assert_eq!(names(&ok(&mut s, new(None))), ["New board"]);
    let kept = ok(&mut s, add("DA_Jinx19")).active.id;

    // One not saved goes once it's left, cleared or never filled.
    let load = |plan_id: &str| PlanEdit::Load {
        plan_id: plan_id.into(),
    };
    ok(&mut s, new(None));
    ok(&mut s, add("DA_Jinx19"));
    ok(&mut s, PlanEdit::Clear);
    assert_eq!(names(&ok(&mut s, load(&kept))), ["New board"]);

    // A saved one keeps its tab and its undo, until that tab closes.
    ok(&mut s, new(Some("Reroll")));
    ok(&mut s, add("DA_Jinx19"));
    let reroll = ok(&mut s, PlanEdit::Clear).active.id;
    assert_eq!(names(&ok(&mut s, load(&kept))), ["New board", "Reroll"]);
    ok(&mut s, load(&reroll));
    assert_eq!(ok(&mut s, PlanEdit::Undo).active.units.len(), 1);
    ok(&mut s, PlanEdit::Clear);
    ok(&mut s, load(&kept));
    let st = ok(&mut s, PlanEdit::Close { plan_id: reroll });
    assert_eq!(names(&st), ["New board"]);

    // Those saved by an older version go on load.
    let mut file: PlansFile =
        serde_json::from_str(&fs::read_to_string(dir.join("plans.json")).unwrap()).unwrap();
    for id in ["a", "b"] {
        let blank = Plan {
            id: id.into(),
            units: Vec::new(),
            ..file.plans[0].clone()
        };
        file.plans.insert(0, blank);
    }
    file.active_id = "a".into();
    let text = serde_json::to_string(&file).unwrap();
    fs::write(dir.join("plans.json"), text).unwrap();
    let st = open(&dir).state();
    assert_eq!(st.active.id, "a");
    assert_eq!(st.saved.len(), 2);
}
