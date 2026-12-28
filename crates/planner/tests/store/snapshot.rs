//! Snapshot: the player's board copied into the plan "My board".

use super::*;

const IDOL: &str = "TFT19_Demonvision_InfernalIdol";

fn on(id: Option<&str>, row: u8, col: u8) -> FieldedUnit {
    FieldedUnit {
        unit_id: id.map(Into::into),
        hex: Hex { row, col },
    }
}

fn copied(added: usize, unread: usize, extra: usize) -> Copied {
    Copied {
        added,
        unread,
        extra,
    }
}

#[test]
fn a_snapshot_goes_into_my_board_and_leaves_the_other_plans_alone() {
    let dir = TempDir::new("snapshot");
    let mut s = open(&dir);
    let mine = ok(&mut s, add("DA_Jinx19")).active;
    let revision = s.revision();
    let board = [
        on(Some("DA_Olaf19"), 0, 3),
        on(Some("DA_Swain19"), 1, 1),
        on(Some("DA_Camille19"), 0, 5),
        on(Some(IDOL), 2, 2),
        on(None, 3, 3),
    ];
    assert_eq!(s.snapshot(&board, T0), Ok(copied(3, 1, 0)));
    persist(&mut s);
    let st = s.state();
    assert_eq!(st.revision, revision + 1);
    assert_eq!(st.active.name, BOARD_PLAN);
    assert_eq!(hexes(&s), [hex(0, 3), hex(1, 1), hex(0, 5)]);
    // Its traits summon the Idol, which stands where it does in the game.
    assert_eq!(st.active.summons.len(), 1);
    assert_eq!(st.active.summons[0].hex, hex(2, 2));
    assert_eq!(s.plans()[0], mine);
    assert_eq!(open(&dir).state().active, st.active);

    // The next one takes its place, in one step undo takes back whole.
    ok(&mut s, bonus("DA_DemonVision19", true));
    let before = s.state().active;
    assert_eq!(
        s.snapshot(&[on(Some("DA_Jinx19"), 3, 6)], T0),
        Ok(copied(1, 0, 0))
    );
    let st = s.state();
    assert_eq!(st.active.id, before.id);
    assert_eq!(hexes(&s), [hex(3, 6)]);
    assert!(st.active.bonus_traits.is_empty() && st.active.summons.is_empty());
    let undone = ok(&mut s, PlanEdit::Undo).active;
    assert_eq!(
        (undone.units, undone.summons, undone.bonus_traits),
        (before.units, before.summons, before.bonus_traits)
    );
    assert_eq!(s.plans().len(), 2);

    // Saved, it's the player's: the next one makes a new plan.
    let kept = ok(
        &mut s,
        PlanEdit::Rename {
            plan_id: before.id,
            name: BOARD_PLAN.into(),
        },
    )
    .active;
    assert_eq!(s.snapshot(&board, T0), Ok(copied(3, 1, 0)));
    assert_eq!(s.plans().len(), 3);
    assert_eq!(s.plans()[1], kept);
}

#[test]
fn a_snapshot_leaves_the_instruments_where_they_stand() {
    let dir = TempDir::new("snapshot-instruments");
    let mut s = open(&dir);
    let pop = ["Taric", "Zoe", "Ashe", "Renekton", "Syndra"].map(|n| format!("DA_{n}19"));
    let mut board: Vec<FieldedUnit> = (0..).zip(&pop).map(|(c, id)| on(Some(id), 0, c)).collect();
    board.push(on(Some("TFT19_Panflute"), 2, 5));
    board.push(on(Some("TFT19_Maracas"), 3, 1));
    s.snapshot(&board, 1).unwrap();
    let summons = s.state().active.summons;
    let at = |id: &str| summons.iter().find(|x| x.summon_id == id).unwrap().hex;
    assert_eq!(at("TFT19_Maracas"), hex(3, 1));
    assert_eq!(at("TFT19_Panflute"), hex(2, 5));
}

#[test]
fn a_snapshot_places_what_shares_a_hex_and_leaves_a_third_copy_out() {
    let dir = TempDir::new("snapshot-odd");
    let mut s = open(&dir);
    let jinx = |col| on(Some("DA_Jinx19"), 3, col);
    let board = [jinx(0), jinx(1), jinx(2), on(Some("DA_Olaf19"), 3, 0)];
    assert_eq!(s.snapshot(&board, T0), Ok(copied(3, 0, 1)));
    assert_eq!(hexes(&s), [hex(3, 0), hex(3, 1), hex(0, 3)]);
}

#[test]
fn a_training_dummy_is_left_out_without_a_word() {
    let dir = TempDir::new("snapshot-dummy");
    let mut s = open(&dir);
    let dummies = DUMMIES.map(|(id, _)| on(Some(id), 0, 5));
    let [dummy, tower, egg] = dummies.clone();
    // One dragged over a champion doesn't take its hex.
    let board = [dummy, on(Some("DA_Olaf19"), 0, 5), tower, egg];
    assert_eq!(s.snapshot(&board, T0), Ok(copied(1, 0, 0)));
    assert_eq!(hexes(&s), [hex(0, 5)]);

    let refused = s.snapshot(&dummies, T0).unwrap_err();
    assert_eq!(refused.message, "No champions on your board");
}

#[test]
fn a_board_it_cannot_name_changes_nothing() {
    let dir = TempDir::new("snapshot-unknown");
    let mut s = open(&dir);
    ok(&mut s, add("DA_Jinx19"));
    let before = s.state();
    for board in [&[][..], &[on(None, 0, 0)], &[on(Some(IDOL), 0, 0)]] {
        let refused = s.snapshot(board, T0).unwrap_err();
        assert_eq!(refused.code, EditErrorCode::NoKnownUnits);
        assert_eq!(s.state(), before);
    }
}
