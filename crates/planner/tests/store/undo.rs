//! Undo.

use super::*;

#[test]
fn undo_goes_back_one_board_edit_at_a_time() {
    let dir = TempDir::new("undo");
    let mut s = open(&dir);
    assert_eq!(
        refused(&mut s, PlanEdit::Undo),
        EditErrorCode::NothingToUndo
    );
    ok(&mut s, add("DA_Jinx19"));
    ok(&mut s, bonus("DA_Frontman19", true));
    ok(&mut s, PlanEdit::Clear);
    // A rename of the active plan isn't undone and doesn't block undo.
    let id = s.active().id.clone();
    ok(
        &mut s,
        PlanEdit::Rename {
            plan_id: id,
            name: "Renamed".into(),
        },
    );
    let st = ok(&mut s, PlanEdit::Undo);
    assert_eq!(st.active.units.len(), 1);
    assert_eq!(st.active.name, "Renamed");
    let st = ok(&mut s, PlanEdit::Undo);
    assert!(st.active.bonus_traits.is_empty() && st.active.units.len() == 1);
    let st = ok(&mut s, PlanEdit::Undo);
    assert!(st.active.units.is_empty() && !st.can_undo);
    assert_eq!(
        refused(&mut s, PlanEdit::Undo),
        EditErrorCode::NothingToUndo
    );
}

#[test]
fn undo_is_at_least_100_deep() {
    let dir = TempDir::new("undo-depth");
    let mut s = open(&dir);
    fill(&mut s, None, 150);
    for _ in 0..UNDO_DEPTH {
        ok(&mut s, PlanEdit::Undo);
    }
    const { assert!(UNDO_DEPTH >= 100) };
    assert_eq!(s.active().units.len(), 150 - UNDO_DEPTH);
    assert_eq!(
        refused(&mut s, PlanEdit::Undo),
        EditErrorCode::NothingToUndo
    );
}

#[test]
fn each_open_plan_keeps_its_own_history() {
    let dir = TempDir::new("undo-switch");
    let mut s = open(&dir);
    let load = |id: &str| PlanEdit::Load { plan_id: id.into() };
    let first = ok(&mut s, add("DA_Jinx19")).active.id;
    let st = ok(&mut s, PlanEdit::New { name: None });
    assert!(!st.can_undo);
    let second = ok(&mut s, add("DA_Lux19")).active.id;

    // Undo is for the board that's up, however the player got there.
    assert!(ok(&mut s, load(&first)).can_undo);
    ok(&mut s, add("DA_Ashe19"));
    ok(&mut s, load(&second));
    ok(&mut s, add("DA_Ashe19"));
    ok(&mut s, load(&first));
    let units =
        |st: PlanState| -> Vec<String> { st.active.units.into_iter().map(|u| u.unit_id).collect() };
    assert_eq!(units(ok(&mut s, PlanEdit::Undo)), ["DA_Jinx19"]);
    ok(&mut s, load(&second));
    assert_eq!(units(ok(&mut s, PlanEdit::Undo)), ["DA_Lux19"]);

    // Saving it stays on it. Saved again it's a copy, a new board.
    let save = |name: &str| PlanEdit::SaveAs { name: name.into() };
    assert!(ok(&mut s, save("Mine")).can_undo);
    assert!(!ok(&mut s, save("Copy")).can_undo);

    // A closed tab's history goes with it.
    ok(
        &mut s,
        PlanEdit::Close {
            plan_id: second.clone(),
        },
    );
    assert!(!ok(&mut s, load(&second)).can_undo);
}
