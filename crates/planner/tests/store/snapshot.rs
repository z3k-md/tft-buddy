//! Snapshot: the player's board in the game takes over the active plan.

use super::*;

const IDOL: &str = "TFT19_Demonvision_InfernalIdol";

fn on(id: Option<&str>, row: u8, col: u8) -> FieldedUnit {
    FieldedUnit {
        unit_id: id.map(Into::into),
        star: None,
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
fn a_snapshot_takes_the_plan_over_in_one_step() {
    let dir = TempDir::new("snapshot");
    let mut s = open(&dir);
    let comp = PlanEdit::AddComp {
        name: Some("Jinx".into()),
        unit_ids: vec!["DA_Jinx19".into()],
        bonus_traits: vec!["DA_DemonVision19".into()],
        browsed: false,
    };
    let before = ok(&mut s, comp).active;
    let (plans, revision) = (s.plans().len(), s.revision());
    let board = [
        on(Some("DA_Olaf19"), 0, 3),
        on(Some("DA_Swain19"), 1, 1),
        on(Some("DA_Camille19"), 0, 5),
        on(Some(IDOL), 2, 2),
        on(None, 3, 3),
    ];
    assert_eq!(s.snapshot(&board, vec![], T0), Ok(copied(3, 1, 0)));
    persist(&mut s);
    let st = s.state();
    assert_eq!(st.revision, revision + 1);
    // The same plan, no longer the comp's.
    assert_eq!((&st.active.id, s.plans().len()), (&before.id, plans));
    assert_eq!(st.active.name, "New board");
    assert!(st.active.bonus_traits.is_empty());
    assert_eq!(hexes(&s), [hex(0, 3), hex(1, 1), hex(0, 5)]);
    // Its traits summon the Idol, which stands where it does in the game.
    assert_eq!(st.active.summons.len(), 1);
    assert_eq!(st.active.summons[0].hex, hex(2, 2));
    assert_eq!(open(&dir).state().active, st.active);

    let undone = ok(&mut s, PlanEdit::Undo).active;
    assert_eq!(
        (undone.units, undone.summons, undone.bonus_traits),
        (before.units, before.summons, before.bonus_traits)
    );
}

#[test]
fn a_snapshot_leaves_a_saved_plan_alone() {
    let dir = TempDir::new("snapshot-saved");
    let mut s = open(&dir);
    ok(&mut s, add("DA_Jinx19"));
    let save = PlanEdit::SaveAs {
        name: "Mine".into(),
    };
    let mine = ok(&mut s, save).active;
    s.snapshot(&[on(Some("DA_Olaf19"), 0, 3)], vec![], T0)
        .unwrap();
    // The next one takes over the board this one made.
    s.snapshot(&[on(Some("DA_Swain19"), 1, 1)], vec![], T0)
        .unwrap();
    assert_eq!(s.plans().len(), 2);
    assert_eq!(s.plans()[0], mine);
    assert_eq!(hexes(&s), [hex(1, 1)]);
}

#[test]
fn a_snapshot_leaves_the_instruments_where_they_stand() {
    let dir = TempDir::new("snapshot-instruments");
    let mut s = open(&dir);
    let pop = ["Taric", "Zoe", "Ashe", "Renekton", "Syndra"].map(|n| format!("DA_{n}19"));
    let mut board: Vec<FieldedUnit> = (0..).zip(&pop).map(|(c, id)| on(Some(id), 0, c)).collect();
    board.push(on(Some("TFT19_Panflute"), 2, 5));
    board.push(on(Some("TFT19_Maracas"), 3, 1));
    s.snapshot(&board, vec![], 1).unwrap();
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
    assert_eq!(s.snapshot(&board, vec![], T0), Ok(copied(3, 0, 1)));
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
    assert_eq!(s.snapshot(&board, vec![], T0), Ok(copied(1, 0, 0)));
    assert_eq!(hexes(&s), [hex(0, 5)]);

    let refused = s.snapshot(&dummies, vec![], T0).unwrap_err();
    assert_eq!(refused.message, "No champions on your board");
}

#[test]
fn a_board_it_cannot_name_changes_nothing() {
    let dir = TempDir::new("snapshot-unknown");
    let mut s = open(&dir);
    ok(&mut s, add("DA_Jinx19"));
    let before = s.state();
    for board in [&[][..], &[on(None, 0, 0)], &[on(Some(IDOL), 0, 0)]] {
        let refused = s.snapshot(board, vec![], T0).unwrap_err();
        assert_eq!(refused.code, EditErrorCode::NoKnownUnits);
        assert_eq!(s.state(), before);
    }
}

#[test]
fn a_snapshot_brings_the_emblems_there_are() {
    let dir = TempDir::new("snapshot-emblems");
    let mut s = open(&dir);
    // Encore has none.
    let emblems = ["DA_Encore19", "DA_Mosher19", "DA_Arcanist19", "DA_Mosher19"];
    let emblems = emblems.map(String::from).to_vec();
    s.snapshot(&[on(Some("DA_Olaf19"), 0, 3)], emblems, T0)
        .unwrap();
    let bonus = s.state().active.bonus_traits;
    assert_eq!(bonus, ["DA_Arcanist19", "DA_Mosher19", "DA_Mosher19"]);
}
