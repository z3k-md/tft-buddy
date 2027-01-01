//! The store: opening, edits, auto-placement, plans and errors.

use super::*;

#[test]
fn a_first_start_has_one_empty_plan() {
    let s = new_store();
    let st = s.state();
    assert_eq!(st.revision, 0);
    assert_eq!(st.plans.len(), 1);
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
}

#[test]
fn auto_placement_puts_front_liners_front_and_the_rest_back() {
    let mut s = new_store();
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
    let mut s = new_store();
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
    let mut s = new_store();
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
    let mut s = new_store();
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
fn a_unit_is_added_only_if_the_set_has_it_and_the_board_its_hex() {
    let mut s = new_store();
    let st = ok(&mut s, add_at("DA_Lux19", 2, 2));
    assert_eq!(st.active.units, [PlanUnit::new("DA_Lux19", hex(2, 2))]);
    let nobody = refused(&mut s, add("DA_Nobody19"));
    assert_eq!(nobody, EditErrorCode::UnknownUnit);
    for (row, col) in [(4, 0), (0, 7)] {
        let off = refused(&mut s, add_at("DA_Jinx19", row, col));
        assert_eq!(off, EditErrorCode::BadHex);
    }
}

#[test]
fn a_unit_moves_to_a_free_hex() {
    let mut s = new_store();
    ok(&mut s, add_at("DA_Braum19", 0, 3));
    ok(&mut s, add_at("DA_Jinx19", 3, 0));
    let place = |index, row, col| PlanEdit::Place {
        index,
        hex: Hex { row, col },
    };
    ok(&mut s, place(0, 1, 1));
    ok(&mut s, place(0, 1, 1)); // onto its own hex: fine
    assert_eq!(hexes(&s), [hex(1, 1), hex(3, 0)]);
    for (edit, why) in [
        (place(0, 3, 0), EditErrorCode::Occupied),
        (place(0, 3, 7), EditErrorCode::BadHex),
        (place(9, 0, 0), EditErrorCode::BadIndex),
    ] {
        assert_eq!(refused(&mut s, edit), why);
    }
}

#[test]
fn two_units_trade_hexes() {
    let mut s = new_store();
    ok(&mut s, add_at("DA_BaronNashor19", 0, 0));
    ok(&mut s, add_at("DA_Jinx19", 3, 6));
    ok(&mut s, PlanEdit::Swap { a: 0, b: 1 });
    assert_eq!(hexes(&s), [hex(3, 6), hex(0, 0)]);
    for b in [1, 2] {
        let edit = PlanEdit::Swap { a: 1, b };
        assert_eq!(refused(&mut s, edit), EditErrorCode::BadIndex);
    }
}

#[test]
fn a_removed_unit_leaves_no_gap() {
    let mut s = new_store();
    for id in ["DA_Braum19", "DA_Jinx19", "DA_Lux19"] {
        ok(&mut s, add(id));
    }
    let units = ok(&mut s, PlanEdit::Remove { index: 0 }).active.units;
    let ids: Vec<&str> = units.iter().map(|u| u.unit_id.as_str()).collect();
    assert_eq!(ids, ["DA_Jinx19", "DA_Lux19"]);
    let past = PlanEdit::Remove { index: 2 };
    assert_eq!(refused(&mut s, past), EditErrorCode::BadIndex);
}

#[test]
fn plus_one_traits() {
    let mut s = new_store();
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
    let sonas = "DA_Sona19_UniqueTrait";
    assert_eq!(
        refused(&mut s, bonus(sonas, true)),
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
    let mut s = new_store();
    let heart = "DA_Heartsteel19";
    ok(&mut s, bonus(heart, true));
    ok(&mut s, bonus(heart, true));

    let mut s = opened(saved(&s));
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
    let mut s = new_store();
    ok(&mut s, add("DA_Jinx19"));
    let e = edit_at_t0(&mut s, 0, add("DA_Lux19")).unwrap_err();
    assert_eq!(e.code, EditErrorCode::StaleRevision);
    assert_eq!(s.revision(), 1);
    assert_eq!(s.active().units.len(), 1);
}

#[test]
fn revisions_count_applied_edits_only() {
    let mut s = new_store();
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

fn new(name: Option<&str>) -> PlanEdit {
    PlanEdit::New {
        name: name.map(Into::into),
    }
}

fn save_as(name: &str) -> PlanEdit {
    PlanEdit::SaveAs { name: name.into() }
}

fn load(plan_id: &str) -> PlanEdit {
    PlanEdit::Load {
        plan_id: plan_id.into(),
        picked: false,
    }
}

fn rename(plan_id: &str, name: &str) -> PlanEdit {
    PlanEdit::Rename {
        plan_id: plan_id.into(),
        name: name.into(),
    }
}

fn delete(plan_id: &str) -> PlanEdit {
    PlanEdit::Delete {
        plan_id: plan_id.into(),
    }
}

/// Another new board with a champion on it: its id.
fn another(s: &mut PlanStore, unit_id: &str) -> String {
    ok(s, new(None));
    ok(s, add(unit_id)).active.id
}

#[test]
fn a_new_board_is_saved_once_it_has_a_name() {
    let mut s = new_store();
    let st = ok(&mut s, new(None));
    assert_eq!((&*st.active.name, st.active.saved), ("New board", false));
    let st = ok(&mut s, new(Some("  Reroll  ")));
    assert_eq!((&*st.active.name, st.active.saved), ("Reroll", true));
    assert!(st.active.units.is_empty());

    let plan = another(&mut s, "DA_Jinx19");
    let st = ok(&mut s, rename(&plan, "New board"));
    assert!(st.active.saved, "even under the name it had");
}

#[test]
fn a_name_has_1_to_60_characters() {
    let mut s = new_store();
    let id = s.active().id.clone();
    for name in ["   ", &"x".repeat(MAX_NAME_CHARS + 1)] {
        for edit in [new(Some(name)), save_as(name), rename(&id, name)] {
            assert_eq!(refused(&mut s, edit), EditErrorCode::BadName);
        }
    }
    ok(&mut s, save_as(&"é".repeat(MAX_NAME_CHARS)));
}

#[test]
fn a_board_is_saved_where_it_is_and_a_saved_one_as_a_copy() {
    let mut s = new_store();
    let board = ok(&mut s, add("DA_Jinx19")).active;
    let first = ok(&mut s, save_as("Jinx")).active;
    assert_eq!((&first.id, &*first.name), (&board.id, "Jinx"));
    let copy = ok(&mut s, save_as("Jinx copy")).active;
    assert!(copy.saved && copy.id != first.id);
    assert_eq!((&*copy.name, &copy.units), ("Jinx copy", &first.units));
    assert_eq!(s.plans(), [first, copy]);
}

#[test]
fn any_plan_can_be_loaded_or_renamed() {
    let mut s = new_store();
    let first = ok(&mut s, add("DA_Jinx19")).active.id;
    let second = another(&mut s, "DA_Lux19");
    let st = ok(&mut s, rename(&first, "Fast 9"));
    assert_eq!((&st.active.id, &*s.plans()[0].name), (&second, "Fast 9"));
    assert_eq!(ok(&mut s, load(&first)).active.id, first);
    for edit in [load("nope"), rename("nope", "x"), delete("nope")] {
        assert_eq!(refused(&mut s, edit), EditErrorCode::UnknownPlan);
    }
}

#[test]
fn deleting_the_plan_that_is_up_brings_up_the_one_beside_it() {
    let mut s = new_store();
    let first = ok(&mut s, add("DA_Jinx19")).active.id;
    let [second, third, last] =
        ["DA_Lux19", "DA_Ashe19", "DA_Elise19"].map(|id| another(&mut s, id));
    // The last one's goes to the one before it, the first one's to the one after.
    assert_eq!(ok(&mut s, delete(&last)).active.id, third);
    ok(&mut s, load(&first));
    assert_eq!(ok(&mut s, delete(&first)).active.id, second);
    // One that isn't up, before or after the one that is.
    assert_eq!(ok(&mut s, delete(&third)).active.id, second);
    let fourth = another(&mut s, "DA_Jinx19");
    assert_eq!(ok(&mut s, delete(&second)).active.id, fourth);
    // The only one leaves a new empty one.
    let st = ok(&mut s, delete(&fourth));
    assert!(st.plans.len() == 1 && st.active.units.is_empty());
}

#[test]
fn ids_are_unique_and_never_reused() {
    let mut s = new_store();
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
    edit_at_t0(&mut s, rev, PlanEdit::New { name: None }).unwrap();
    ok(&mut s, add("DA_Jinx19"));
    let rev = s.revision();
    edit_at_t0(&mut s, rev, PlanEdit::New { name: None }).unwrap();
    assert_eq!(s.plans().len(), 2);
    let ids: Vec<&str> = s.plans().iter().map(|p| p.id.as_str()).collect();
    let mut dedup = ids.clone();
    dedup.sort();
    dedup.dedup();
    assert_eq!(dedup.len(), ids.len());
}

#[test]
fn a_new_match_starts_on_an_empty_plan() {
    let mut s = new_store();
    // Already empty: nothing to do.
    let revision = s.revision();
    assert!(!s.end_match(LATER, LATER));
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
    assert!(s.end_match(LATER, LATER));
    assert_eq!(s.revision(), revision + 1);
    let state = s.state();
    assert_eq!(state.active.name, "New board");
    assert!(state.active.units.is_empty() && !state.active.saved && !state.can_undo);
    assert_eq!(s.plans(), [played, state.active.clone()]);
    assert_eq!(opened(saved(&s)).state().active, state.active);

    // Emblems alone go too, and the plan they were on with them.
    ok(&mut s, bonus("DA_Arcanist19", true));
    assert!(s.end_match(LATER, LATER));
    assert!(s.active().bonus_traits.is_empty());
    assert_eq!(s.plans().len(), 2);

    // A blank one stays, but not the unsaved ones beside it, nor what undo could bring back to it.
    ok(&mut s, add("DA_Jinx19"));
    let blank = ok(&mut s, PlanEdit::New { name: None }).active.id;
    assert!(s.end_match(LATER, LATER));
    assert_eq!((&s.active().id, s.plans().len()), (&blank, 2));
    ok(&mut s, add("DA_Jinx19"));
    ok(&mut s, PlanEdit::Clear);
    assert!(s.end_match(LATER, LATER));
    assert!(!s.state().can_undo && s.plans().len() == 2);
}

/// It's the player's as much as one with champions, whatever leaves it.
#[test]
fn a_board_of_emblems_alone_isnt_an_empty_one() {
    let mut s = new_store();
    let emblems = ok(&mut s, bonus("DA_Arcanist19", true)).active;
    let st = ok(&mut s, PlanEdit::New { name: None });
    assert_eq!((st.tabs.len(), st.plans.len()), (2, 2));
    let plan_id = emblems.id.clone();
    let st = ok(&mut s, load(&plan_id));
    assert_eq!(st.active, emblems);
    assert!(st.can_undo);

    // Saved, it's kept when its tab closes, and by a restart.
    let name = PlanEdit::SaveAs {
        name: "Arcanist".into(),
    };
    let saved_one = ok(&mut s, name).active;
    ok(&mut s, add("DA_Jinx19"));
    ok(&mut s, PlanEdit::Undo);
    let plan_id = saved_one.id.clone();
    ok(&mut s, PlanEdit::Close { plan_id });
    let st = opened(saved(&s)).state();
    let kept = st.plans.iter().find(|p| p.id == saved_one.id).unwrap();
    assert_eq!(kept.bonus_traits, saved_one.bonus_traits);
}

#[test]
fn a_board_left_empty_goes_unless_it_is_saved_and_open() {
    let mut s = new_store();
    let names =
        |st: &PlanState| -> Vec<String> { st.plans.iter().map(|p| p.name.clone()).collect() };

    // A new board made on an empty one takes its place, and its name.
    assert_eq!(names(&ok(&mut s, new(None))), ["New board"]);
    let kept = ok(&mut s, add("DA_Jinx19")).active.id;

    // One not saved goes once it's left, cleared or never filled.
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
    let mut file = saved(&s);
    let plans = file["plans"].as_array_mut().unwrap();
    for id in ["a", "b"] {
        let mut blank = plans[0].clone();
        blank["id"] = id.into();
        blank["units"] = json!([]);
        plans.insert(0, blank);
    }
    file["active_id"] = "a".into();
    let st = opened(file).state();
    assert_eq!(st.active.id, "a");
    assert_eq!(st.plans.len(), 2);
}
