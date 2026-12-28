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
fn switching_plans_drops_the_history() {
    let dir = TempDir::new("undo-switch");
    let mut s = open(&dir);
    let first = s.active().id.clone();
    ok(&mut s, add("DA_Jinx19"));
    let st = ok(&mut s, PlanEdit::New { name: None });
    assert!(!st.can_undo);
    let second = st.active.id.clone();
    ok(&mut s, add("DA_Lux19"));
    // Rename or delete of another plan leaves the history alone.
    ok(&mut s, PlanEdit::New { name: None });
    let third = ok(&mut s, add("DA_Ashe19")).active.id;
    ok(
        &mut s,
        PlanEdit::Load {
            plan_id: second.clone(),
        },
    );
    assert!(!s.state().can_undo);
    ok(&mut s, add("DA_Lux19"));
    ok(
        &mut s,
        PlanEdit::Rename {
            plan_id: first.clone(),
            name: "Other".into(),
        },
    );
    ok(&mut s, PlanEdit::Delete { plan_id: third });
    assert!(s.state().can_undo);
    // Loading the active plan again keeps it too.
    let st = ok(
        &mut s,
        PlanEdit::Load {
            plan_id: second.clone(),
        },
    );
    assert!(st.can_undo);
    // So does saving it, which stays on it; saved again, it's a copy.
    let save = PlanEdit::SaveAs {
        name: "Mine".into(),
    };
    assert!(ok(&mut s, save).can_undo);
    for edit in [
        PlanEdit::Load {
            plan_id: first.clone(),
        },
        PlanEdit::SaveAs {
            name: "Copy".into(),
        },
        PlanEdit::Import {
            code: "023e9445000000000000000000000000TFTSet19".into(),
            name: None,
        },
        PlanEdit::Delete {
            plan_id: second.clone(),
        },
    ] {
        ok(&mut s, PlanEdit::Clear);
        ok(&mut s, add("DA_Jinx19"));
        assert!(s.state().can_undo);
        let st = ok(&mut s, edit.clone());
        assert!(!st.can_undo, "{edit:?} drops the history");
        if let PlanEdit::Delete { .. } = edit {
            continue;
        }
        // Delete the active plan (not the one about to be deleted) on the next round.
        ok(
            &mut s,
            PlanEdit::Load {
                plan_id: second.clone(),
            },
        );
    }
}
