//! Summons (the Infernal Idol, Beach Pop's instruments) and the room units and summons need.

use super::*;

const IDOL: &str = "TFT19_Demonvision_InfernalIdol";

fn idol(s: &PlanState) -> Option<Option<Hex>> {
    s.active
        .summons
        .iter()
        .find(|x| x.summon_id == IDOL)
        .map(|x| x.hex)
}

#[test]
fn three_rock_summons_the_infernal_idol() {
    let c = catalog();
    let summon = c.summon(IDOL).expect("Set 19 has the Idol");
    assert_eq!(
        (summon.trait_id.as_str(), summon.count),
        ("DA_DemonVision19", 3)
    );

    let dir = TempDir::new("idol");
    let mut s = open(&dir);
    ok(&mut s, add("DA_Olaf19")); // (0,3)
    ok(&mut s, add("DA_Swain19")); // (0,2)
    // A second copy counts once: still two Rock.
    let st = ok(&mut s, add("DA_Olaf19")); // (0,4)
    assert_eq!(idol(&st), None);
    // The third Rock unit brings the Idol, on the next front hex.
    let st = ok(&mut s, add("DA_Camille19")); // (0,1)
    assert_eq!(idol(&st), Some(Some(Hex { row: 0, col: 5 })));
    assert_eq!(st.active.units.len(), 4, "the Idol isn't a unit");
    assert_eq!(st.saved.last().unwrap().unit_ids.len(), 4);
    // Auto-placement steps around it.
    let st = ok(&mut s, add("DA_Braum19"));
    assert_eq!(st.active.units[4].hex, Some(Hex { row: 0, col: 0 }));

    // Moved by hand, onto a free hex only.
    let st = ok(
        &mut s,
        PlanEdit::PlaceSummon {
            index: 0,
            hex: Hex { row: 1, col: 3 },
        },
    );
    assert_eq!(idol(&st), Some(Some(Hex { row: 1, col: 3 })));
    let to = |index, row, col| PlanEdit::PlaceSummon {
        index,
        hex: Hex { row, col },
    };
    assert_eq!(refused(&mut s, to(0, 0, 3)), EditErrorCode::Occupied);
    assert_eq!(refused(&mut s, to(0, 4, 0)), EditErrorCode::BadHex);
    assert_eq!(refused(&mut s, to(1, 3, 3)), EditErrorCode::BadIndex);

    // A unit dropped on its hex wins; the Idol moves to the next front hex.
    let st = ok(
        &mut s,
        PlanEdit::Place {
            index: 0,
            hex: Hex { row: 1, col: 3 },
        },
    );
    assert_eq!(st.active.units[0].hex, Some(Hex { row: 1, col: 3 }));
    assert_eq!(idol(&st), Some(Some(Hex { row: 0, col: 3 })));

    // Below three it goes; undo brings it back where it stood.
    let st = ok(&mut s, PlanEdit::Remove { index: 3 });
    assert_eq!(idol(&st), None);
    let st = ok(&mut s, PlanEdit::Undo);
    assert_eq!(idol(&st), Some(Some(Hex { row: 0, col: 3 })));
    // It isn't in the team code.
    let TeamCodeExport::Ok { code } = active_code(&st) else {
        panic!("{:?}", st.team_codes)
    };
    assert_eq!(team_code::import(&c, code).unwrap().added.len(), 4);
}

#[test]
fn two_rock_emblems_and_one_champion_summon_the_idol() {
    let dir = TempDir::new("idol-emblem");
    let mut s = open(&dir);
    ok(&mut s, add("DA_Olaf19"));
    ok(&mut s, bonus("DA_DemonVision19", true));
    let st = ok(&mut s, add("DA_Jinx19"));
    assert_eq!(idol(&st), None);
    let st = ok(&mut s, bonus("DA_DemonVision19", true));
    assert!(idol(&st).is_some());
    let st = ok(&mut s, bonus("DA_DemonVision19", false));
    assert_eq!(idol(&st), None);
    ok(&mut s, bonus("DA_DemonVision19", true));
    let st = ok(&mut s, PlanEdit::Clear);
    assert!(st.active.summons.is_empty());
}

#[test]
fn a_plan_saved_before_summons_gets_its_idol_on_load() {
    let dir = TempDir::new("idol-load");
    let units = r#"[
        {"unit_id":"DA_Olaf19","hex":{"row":0,"col":3},"items":[]},
        {"unit_id":"DA_Swain19","hex":{"row":0,"col":2},"items":[]},
        {"unit_id":"DA_Camille19","hex":{"row":0,"col":4},"items":[]}]"#;
    let file = format!(
        r#"{{"format":1,"revision":3,"next_id":1,"active_id":"p",
        "plans":[{{"id":"p","name":"Rock","source":"mine","units":{units},"updated_ms":1,"schema":1}}]}}"#
    );
    fs::write(dir.join("plans.json"), file).unwrap();
    let s = open(&dir);
    assert_eq!(idol(&s.state()), Some(Some(Hex { row: 0, col: 1 })));
}

const MARACAS: &str = "TFT19_Maracas";
const PAN_FLUTE: &str = "TFT19_Panflute";

fn summon_hex(s: &PlanState, id: &str) -> Option<Option<Hex>> {
    s.active
        .summons
        .iter()
        .find(|x| x.summon_id == id)
        .map(|x| x.hex)
}

#[test]
fn beach_pop_brings_its_instruments_beside_its_units() {
    let c = catalog();
    for (id, count) in [(MARACAS, 3), (PAN_FLUTE, 5)] {
        let summon = c.summon(id).expect("Set 19 has the instrument");
        assert_eq!(
            (summon.trait_id.as_str(), summon.count),
            ("DA_OceanSong19", count)
        );
        assert!(summon.empowers_adjacent);
    }
    assert!(!c.summon(IDOL).unwrap().empowers_adjacent);

    let dir = TempDir::new("beach-pop");
    let mut s = open(&dir);
    let h = |row, col| Hex { row, col };
    ok(&mut s, add_at("DA_Taric19", 2, 2));
    let st = ok(&mut s, add_at("DA_Zoe19", 3, 2));
    assert!(st.active.summons.is_empty());
    // The third Beach Pop brings the Maracas, onto the one free hex next to all three.
    let st = ok(&mut s, add_at("DA_Ashe19", 3, 3));
    assert_eq!(summon_hex(&st, MARACAS), Some(Some(h(2, 3))));
    assert_eq!(summon_hex(&st, PAN_FLUTE), None);

    // The fifth brings the Pan Flute, next to the most Beach Pop left: Taric and Zoe.
    ok(&mut s, add_at("DA_Renekton19", 0, 0));
    let st = ok(&mut s, add_at("DA_Syndra19", 0, 6));
    assert_eq!(summon_hex(&st, MARACAS), Some(Some(h(2, 3))));
    assert_eq!(summon_hex(&st, PAN_FLUTE), Some(Some(h(3, 1))));

    // A unit dropped on an instrument moves it beside the Beach Pop units again.
    let st = ok(
        &mut s,
        PlanEdit::Place {
            index: 3,
            hex: h(2, 3),
        },
    );
    let at = summon_hex(&st, MARACAS).flatten().unwrap();
    assert_ne!(at, h(2, 3));
    assert!(st.active.units.iter().all(|u| u.hex != Some(at)));

    // Below five the flute goes, below three the maracas.
    let st = ok(&mut s, PlanEdit::Remove { index: 4 });
    assert_eq!(summon_hex(&st, PAN_FLUTE), None);
    assert!(summon_hex(&st, MARACAS).is_some());
    let st = ok(&mut s, PlanEdit::Remove { index: 3 });
    let st2 = ok(&mut s, PlanEdit::Remove { index: 2 });
    assert!(summon_hex(&st, MARACAS).is_some());
    assert!(st2.active.summons.is_empty());
}

/// `n` distinct units of the Set 19 catalog without the Rock trait.
fn non_rock(n: usize) -> Vec<String> {
    let ids: Vec<String> = catalog()
        .units
        .iter()
        .filter(|u| !u.traits.iter().any(|t| t == "DA_DemonVision19"))
        .map(|u| u.id.clone())
        .take(n)
        .collect();
    assert_eq!(ids.len(), n);
    ids
}

#[test]
fn the_idol_waits_out_a_full_board_and_lands_when_a_hex_frees() {
    let dir = TempDir::new("idol-full");
    let mut s = open(&dir);
    for id in non_rock(25) {
        ok(&mut s, add(&id));
    }
    for id in ["DA_Olaf19", "DA_Swain19", "DA_Camille19"] {
        ok(&mut s, add(id));
    }
    let st = s.state();
    assert!(st.active.units.iter().all(|u| u.hex.is_some()));
    assert_eq!(idol(&st), Some(None), "28 units fill the board");
    let freed = st.active.units[0].hex;
    let st = ok(&mut s, PlanEdit::Remove { index: 0 });
    assert_eq!(idol(&st), Some(freed));
}

#[test]
fn a_unit_dropped_on_the_idol_moves_it() {
    let dir = TempDir::new("idol-drop");
    let mut s = open(&dir);
    for id in ["DA_Olaf19", "DA_Swain19", "DA_Camille19"] {
        ok(&mut s, add(id));
    }
    let st = ok(
        &mut s,
        PlanEdit::PlaceSummon {
            index: 0,
            hex: Hex { row: 2, col: 4 },
        },
    );
    assert_eq!(idol(&st), Some(Some(Hex { row: 2, col: 4 })));
    let st = ok(&mut s, add_at("DA_BaronNashor19", 2, 4));
    let at = idol(&st).flatten().unwrap();
    assert_ne!(at, Hex { row: 2, col: 4 });
}

#[test]
fn a_unit_with_no_room_lands_once_room_opens() {
    let dir = TempDir::new("no-room");
    let mut s = open(&dir);
    for id in non_rock(28) {
        ok(&mut s, add(&id));
    }
    let st = ok(&mut s, add("DA_BaronNashor19"));
    assert_eq!(st.active.units[28].hex, None, "the board is full");
    let freed = st.active.units[0].hex;
    let st = ok(&mut s, PlanEdit::Remove { index: 0 });
    let baron = st
        .active
        .units
        .iter()
        .find(|u| u.unit_id == "DA_BaronNashor19");
    assert_eq!(baron.unwrap().hex, freed, "Baron lands");
}

#[test]
fn loading_drops_copies_past_two() {
    let dir = TempDir::new("copies-load");
    let jinx = r#"{"unit_id":"DA_Jinx19","hex":null,"items":[]}"#;
    let file = format!(
        r#"{{"format":1,"revision":1,"next_id":1,"active_id":"p",
        "plans":[{{"id":"p","name":"J","source":"mine","units":[{jinx},{jinx},{jinx}],"updated_ms":1,"schema":1}}]}}"#
    );
    fs::write(dir.join("plans.json"), file).unwrap();
    let st = open(&dir).state();
    assert_eq!(st.active.units.len(), 2);
    assert!(st.active.units.iter().all(|u| u.hex.is_some()));
    assert!(st.error.unwrap().contains("1 extra copy"));
}

#[test]
fn repair_places_units_around_a_saved_idol() {
    let dir = TempDir::new("idol-repair");
    let file = r#"{"format":1,"revision":1,"next_id":1,"active_id":"p",
        "plans":[{"id":"p","name":"Rock","source":"mine","units":[
            {"unit_id":"DA_Olaf19","hex":null,"items":[]},
            {"unit_id":"DA_Swain19","hex":{"row":1,"col":3},"items":[]},
            {"unit_id":"DA_Camille19","hex":{"row":1,"col":2},"items":[]}],
        "summons":[{"summon_id":"TFT19_Demonvision_InfernalIdol","hex":{"row":0,"col":3}}],
        "updated_ms":1,"schema":1}]}"#;
    fs::write(dir.join("plans.json"), file).unwrap();
    let st = open(&dir).state();
    assert_eq!(st.active.units[0].hex, Some(Hex { row: 0, col: 2 }));
    assert_eq!(idol(&st), Some(Some(Hex { row: 0, col: 3 })));
}

#[test]
fn holds_at_most_two_of_a_champion() {
    let dir = TempDir::new("copies");
    let mut s = open(&dir);
    ok(&mut s, add("DA_Jinx19"));
    ok(&mut s, add("DA_Jinx19"));
    assert_eq!(
        refused(&mut s, add("DA_Jinx19")),
        EditErrorCode::TooManyCopies
    );
    assert_eq!(
        refused(&mut s, add_at("DA_Jinx19", 3, 3)),
        EditErrorCode::TooManyCopies
    );
    // Removing one makes room again.
    ok(&mut s, PlanEdit::Remove { index: 0 });
    ok(&mut s, add("DA_Jinx19"));
    assert_eq!(s.active().units.len(), MAX_COPIES);
}
