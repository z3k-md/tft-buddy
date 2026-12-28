//! Shop marks, and plans written when marks were set per champion.

use super::*;

#[test]
fn shop_scenarios_give_the_expected_marks() {
    let plans: std::collections::HashMap<String, Plan> = fixture::<Vec<Case<Plan>>>("plans.json")
        .into_iter()
        .map(|c| (c.name, c.value))
        .collect();
    let scenarios: Vec<Case<ShopScenario>> = fixture("shop_scenarios.json");
    let mut steps = 0;
    for case in &scenarios {
        let sc = &case.value;
        let plan = &plans[&sc.plan];
        let mut m = ShopMatcher::new();
        for (n, step) in sc.steps.iter().enumerate() {
            let got = m.accept(
                &Wanted::all(plan, sc.plan_revision),
                &step.frame,
                step.now_ms,
            );
            assert_eq!(got, step.expect, "{} step {n}", case.name);
            steps += 1;
        }
    }
    assert!(steps > 10);
}

fn slot(kind: SlotKind, ids: &[&str], confidence: f32, x: f32) -> ShopSlot {
    ShopSlot {
        kind,
        candidate_ids: ids.iter().map(|s| s.to_string()).collect(),
        confidence,
        changed: false,
        rect: NormRect {
            x,
            y: 0.9,
            w: 0.1,
            h: 0.08,
        },
        traits: None,
        confirmed: false,
    }
}

fn frame(epoch: u64, seq: u64, t_ms: u64) -> ShopFrame {
    ShopFrame {
        epoch,
        seq,
        t_ms,
        visible: true,
        slots: [
            slot(SlotKind::Resolved, &["DA_Jinx19"], 0.97, 0.1),
            slot(
                SlotKind::Ambiguous,
                &["DA_AkaliKDA19", "DA_Akali_TrueDamage19"],
                0.95,
                0.25,
            ),
            slot(SlotKind::Resolved, &["DA_Jinx19"], 0.79, 0.4),
            slot(SlotKind::Unknown, &[], 0.5, 0.55),
            slot(SlotKind::Empty, &[], 1.0, 0.7),
        ],
    }
}

fn plan_of(units: &[&str]) -> Plan {
    Plan {
        id: "p1".into(),
        name: "P".into(),
        source: PlanSource::Mine,
        saved: true,
        units: units.iter().map(|u| PlanUnit::new(*u, None)).collect(),
        summons: vec![],
        bonus_traits: vec![],
        updated_ms: 0,
        schema: PLAN_SCHEMA,
    }
}

fn marked(m: &ShopMarks) -> Vec<(u8, bool)> {
    m.marks.iter().map(|m| (m.index, m.ambiguous)).collect()
}

#[test]
fn marks_follow_the_rules() {
    let plan = plan_of(&["DA_Jinx19", "DA_AkaliKDA19"]);
    let f = frame(1, 0, 1000);
    let m = match_shop(&Wanted::all(&plan, 7), &f, 1000);
    // Slot 2 is under the confidence gate; the Akali card is marked with a "?".
    assert_eq!(marked(&m), [(0, false), (1, true)]);
    assert_eq!(m.expires_ms, 1000 + MARK_TTL_MS);
    assert_eq!(m.marks[0].rect, f.slots[0].rect);

    let both = plan_of(&["DA_AkaliKDA19", "DA_Akali_TrueDamage19"]);
    assert_eq!(
        marked(&match_shop(&Wanted::all(&both, 0), &f, 1000)),
        [(1, false)]
    );

    // Fresh up to FRESH_MS, then nothing.
    assert_eq!(
        match_shop(&Wanted::all(&plan, 0), &f, 1000 + FRESH_MS)
            .marks
            .len(),
        2
    );
    assert!(
        match_shop(&Wanted::all(&plan, 0), &f, 1001 + FRESH_MS)
            .marks
            .is_empty()
    );
    // Hidden: nothing.
    let mut hidden = f.clone();
    hidden.visible = false;
    assert!(
        match_shop(&Wanted::all(&plan, 0), &hidden, 1000)
            .marks
            .is_empty()
    );
    // A changed slot loses its mark.
    let mut changed = f.clone();
    changed.slots[0].changed = true;
    assert_eq!(
        marked(&match_shop(&Wanted::all(&plan, 0), &changed, 1000)),
        [(1, true)]
    );
    // An empty plan marks nothing.
    assert!(
        match_shop(&Wanted::all(&plan_of(&[]), 0), &f, 1000)
            .marks
            .is_empty()
    );
}

#[test]
fn a_champion_ticked_off_is_marked_no_more() {
    let plan = plan_of(&["DA_Jinx19", "DA_AkaliKDA19"]);
    let f = frame(1, 0, 1000);
    let ids = |m: &ShopMarks| {
        m.marks
            .iter()
            .map(|m| m.unit_id.clone())
            .collect::<Vec<_>>()
    };
    let all = match_shop(&Wanted::all(&plan, 0), &f, 1000);
    assert_eq!(
        ids(&all),
        [Some("DA_Jinx19".into()), Some("DA_AkaliKDA19".into())]
    );
    let done = |ids: &[&str]| ids.iter().map(|s| s.to_string()).collect();
    let left = Wanted::all(&plan, 0).without(&done(&["DA_Jinx19", "DA_Lux19"]));
    assert_eq!(marked(&match_shop(&left, &f, 1000)), [(1, true)]);

    // The hold lets go of its mark at once, on a read that wouldn't have.
    let (mut m, mut hold) = (ShopMatcher::new(), MarkHold::new());
    assert_eq!(held(&mut m, &mut hold, &plan, 0, &f).len(), 2);
    let mut shaky = frame(1, 1, 1100);
    shaky.slots[0] = slot(SlotKind::Unknown, &[], 0.0, 0.1);
    let fresh = m.accept(&left, &shaky, 1100).unwrap();
    assert_eq!(marked(&hold.apply(&left, &shaky, fresh, 1100)), [(1, true)]);

    // Both Akalis planned: the card could be either, until one is ticked off.
    let both = plan_of(&["DA_AkaliKDA19", "DA_Akali_TrueDamage19"]);
    let wanted = Wanted::all(&both, 0);
    assert_eq!(ids(&match_shop(&wanted, &f, 1000)), [None]);
    let one = wanted.without(&done(&["DA_AkaliKDA19"]));
    let m = match_shop(&one, &f, 1000);
    assert_eq!(ids(&m), [Some("DA_Akali_TrueDamage19".into())]);
    assert!(m.marks[0].ambiguous);
}

#[test]
fn stale_and_out_of_order_frames() {
    let plan = plan_of(&["DA_Jinx19"]);
    let mut m = ShopMatcher::new();
    assert!(
        m.accept(&Wanted::all(&plan, 0), &frame(2, 5, 1000), 1000)
            .is_some()
    );
    // Same or older (epoch, seq): dropped.
    assert!(
        m.accept(&Wanted::all(&plan, 0), &frame(2, 5, 1100), 1100)
            .is_none()
    );
    assert!(
        m.accept(&Wanted::all(&plan, 0), &frame(2, 4, 1100), 1100)
            .is_none()
    );
    assert!(
        m.accept(&Wanted::all(&plan, 0), &frame(1, 99, 1100), 1100)
            .is_none()
    );
    // A dropped frame doesn't become the one to beat.
    assert!(
        m.accept(&Wanted::all(&plan, 0), &frame(2, 5, 1100), 1100)
            .is_none()
    );
    // Newer seq: accepted.
    assert!(
        m.accept(&Wanted::all(&plan, 0), &frame(2, 6, 1200), 1200)
            .is_some()
    );
    // A new epoch restarts seq at 0 and is accepted; the old epoch is then dropped.
    assert!(
        m.accept(&Wanted::all(&plan, 0), &frame(3, 0, 1300), 1300)
            .is_some()
    );
    assert!(
        m.accept(&Wanted::all(&plan, 0), &frame(2, 7, 1300), 1300)
            .is_none()
    );
    // A stale but newer frame is accepted and clears.
    let stale = m
        .accept(&Wanted::all(&plan, 0), &frame(3, 1, 1000), 2000)
        .unwrap();
    assert!(stale.marks.is_empty());

    // The watchdog's clear: no marks, and the overlay stops drawing at once.
    let clear = ShopMarks::none(5000);
    assert_eq!(clear.expires_ms, 5000);
    assert!(clear.marks.is_empty());
}

/// One frame through the matcher and the hold, read at `now`: the marked slots.
fn held_at(
    m: &mut ShopMatcher,
    hold: &mut MarkHold,
    plan: &Plan,
    revision: u64,
    f: &ShopFrame,
    now: u64,
) -> Vec<(u8, bool)> {
    let wanted = Wanted::all(plan, revision);
    let fresh = m.accept(&wanted, f, now).unwrap();
    let out = hold.apply(&wanted, f, fresh, now);
    assert!(out.expires_ms <= f.t_ms + HOLD_MS);
    marked(&out)
}

fn held(
    m: &mut ShopMatcher,
    hold: &mut MarkHold,
    plan: &Plan,
    revision: u64,
    f: &ShopFrame,
) -> Vec<(u8, bool)> {
    held_at(m, hold, plan, revision, f, f.t_ms)
}

#[test]
fn held_marks_ride_out_shaky_reads() {
    let plan = plan_of(&["DA_Jinx19", "DA_AkaliKDA19"]);
    let (mut m, mut hold) = (ShopMatcher::new(), MarkHold::new());
    let steady = [(0, false), (1, true)];
    assert_eq!(
        held(&mut m, &mut hold, &plan, 0, &frame(1, 0, 1000)),
        steady
    );

    // Slot 0 shakes while slot 1 reads fine: moving under the cursor (its name still reads, so
    // that's a good read), an OCR miss, one hidden blip.
    let mut f = frame(1, 1, 1100);
    f.slots[0].changed = true;
    assert_eq!(held(&mut m, &mut hold, &plan, 0, &f), steady);
    let unknown = slot(SlotKind::Unknown, &[], 0.0, 0.1);
    let mut f = frame(1, 2, 1200);
    f.slots[0] = unknown.clone();
    assert_eq!(held(&mut m, &mut hold, &plan, 0, &f), steady);
    let mut f = frame(1, 3, 1300);
    f.visible = false;
    assert_eq!(held(&mut m, &mut hold, &plan, 0, &f), steady);
    // A read that arrives stale.
    let f = frame(1, 4, 1400);
    assert_eq!(
        held_at(&mut m, &mut hold, &plan, 0, &f, 1401 + FRESH_MS),
        steady
    );

    // Slot 0 last read well at 1100: held through HOLD_MS, then gone.
    let mut f = frame(1, 5, 1100 + HOLD_MS);
    f.slots[0] = unknown.clone();
    assert_eq!(held(&mut m, &mut hold, &plan, 0, &f), steady);
    let mut f = frame(1, 6, 1101 + HOLD_MS);
    f.slots[0] = unknown;
    assert_eq!(held(&mut m, &mut hold, &plan, 0, &f), [(1, true)]);
}

#[test]
fn a_card_under_the_cursor_keeps_its_mark() {
    let plan = plan_of(&["DA_Jinx19"]);
    let (mut m, mut hold) = (ShopMatcher::new(), MarkHold::new());
    for seq in 0..20 {
        let mut f = frame(1, seq, 1000 + 100 * seq);
        f.slots[0].changed = seq > 0;
        assert_eq!(held(&mut m, &mut hold, &plan, 0, &f), [(0, false)], "{seq}");
    }
    // A moving card isn't marked from a stale read.
    let (mut m, mut hold) = (ShopMatcher::new(), MarkHold::new());
    let mut f = frame(1, 0, 1000);
    f.slots[0].changed = true;
    assert!(held_at(&mut m, &mut hold, &plan, 0, &f, 1001 + FRESH_MS).is_empty());
}

#[test]
fn a_partial_reroll_drops_only_changed_marks_before_the_names_arrive() {
    let plan = plan_of(&["DA_Jinx19", "DA_AkaliKDA19"]);
    let (mut m, mut hold) = (ShopMatcher::new(), MarkHold::new());
    assert_eq!(
        held(&mut m, &mut hold, &plan, 0, &frame(1, 0, 1000)).len(),
        2
    );
    let moved = [true, false, true, true, true];
    assert_eq!(marked(&hold.invalidate(moved, 1017).unwrap()), [(1, true)]);
    assert!(hold.invalidate(moved, 1017).is_none());
    let mut f = frame(1, 1, 1017);
    f.slots[0] = slot(SlotKind::Unknown, &[], 0.0, 0.1);
    f.slots[0].changed = true;
    assert_eq!(held(&mut m, &mut hold, &plan, 0, &f), [(1, true)]);
    for (seq, ms) in [0, 17, 34, 50].into_iter().enumerate() {
        let mut f = frame(1, seq as u64 + 2, 1034 + ms);
        f.visible = false;
        assert_eq!(held(&mut m, &mut hold, &plan, 0, &f).is_empty(), ms >= 50);
    }
}

#[test]
fn held_marks_drop_when_the_card_is_gone() {
    let plan = plan_of(&["DA_Jinx19", "DA_AkaliKDA19"]);
    let start = |hold: &mut MarkHold, m: &mut ShopMatcher| {
        assert_eq!(held(m, hold, &plan, 0, &frame(1, 0, 1000)).len(), 2);
    };

    // Bought: a settled empty slot drops its mark at once.
    let (mut m, mut hold) = (ShopMatcher::new(), MarkHold::new());
    start(&mut hold, &mut m);
    let mut f = frame(1, 1, 1100);
    f.slots[0] = slot(SlotKind::Empty, &[], 1.0, 0.1);
    assert_eq!(held(&mut m, &mut hold, &plan, 0, &f), [(1, true)]);

    // A settled, confident read of an unplanned unit drops it too.
    let mut f = frame(1, 2, 1200);
    f.slots[0] = slot(SlotKind::Empty, &[], 1.0, 0.1);
    f.slots[1] = slot(SlotKind::Resolved, &["DA_Vi19"], 1.0, 0.25);
    assert!(held(&mut m, &mut hold, &plan, 0, &f).is_empty());

    // A reroll: every card changes at once in an open shop. The old marks go, and a new card
    // is marked on the reroll's first read when its name already reads.
    let (mut m, mut hold) = (ShopMatcher::new(), MarkHold::new());
    start(&mut hold, &mut m);
    let mut f = frame(1, 1, 1100);
    f.slots.iter_mut().for_each(|s| s.changed = true);
    f.slots[0] = slot(SlotKind::Unknown, &[], 0.0, 0.1);
    f.slots[0].changed = true;
    f.slots[1] = slot(SlotKind::Resolved, &["DA_Vi19"], 1.0, 0.25);
    f.slots[1].changed = true;
    f.slots[2].confidence = 1.0;
    assert_eq!(held(&mut m, &mut hold, &plan, 0, &f), [(2, false)]);
    let mut f = frame(1, 2, 1200);
    f.slots.iter_mut().for_each(|s| s.changed = true);
    assert_eq!(
        held(&mut m, &mut hold, &plan, 0, &f),
        [(0, false), (1, true)]
    );

    // The shop comes back from a blip with every card changed: not a reroll.
    let (mut m, mut hold) = (ShopMatcher::new(), MarkHold::new());
    start(&mut hold, &mut m);
    let mut f = frame(1, 1, 1100);
    f.visible = false;
    assert_eq!(held(&mut m, &mut hold, &plan, 0, &f).len(), 2);
    let mut f = frame(1, 2, 1200);
    f.slots.iter_mut().for_each(|s| s.changed = true);
    assert_eq!(held(&mut m, &mut hold, &plan, 0, &f).len(), 2);

    // Hidden for at least 50 ms: the shop closed.
    let (mut m, mut hold) = (ShopMatcher::new(), MarkHold::new());
    start(&mut hold, &mut m);
    for seq in 1..=2 {
        let mut f = frame(1, seq, 1000 + 100 * seq);
        f.visible = false;
        assert_eq!(
            held(&mut m, &mut hold, &plan, 0, &f).len(),
            2 - 2 * (seq as usize - 1)
        );
    }

    // A plan edit drops what was held for the old revision.
    let (mut m, mut hold) = (ShopMatcher::new(), MarkHold::new());
    start(&mut hold, &mut m);
    let mut f = frame(1, 1, 1100);
    f.slots[0] = slot(SlotKind::Unknown, &[], 0.0, 0.1);
    assert_eq!(held(&mut m, &mut hold, &plan, 1, &f), [(1, true)]);
}

#[test]
fn plans_written_with_marks_goals_or_stars_load_and_every_champion_is_marked() {
    let dir = TempDir::new("marks-old");
    let mut s = open(&dir);
    // The plan is the second, and active: loading keeps it so, not the first.
    ok(&mut s, add("DA_Jinx19"));
    ok(
        &mut s,
        PlanEdit::New {
            name: Some("Second".into()),
        },
    );
    for id in [
        "DA_Jinx19",
        "DA_Jinx19",
        "DA_Lux19",
        "DA_Ashe19",
        "DA_Annie19",
    ] {
        ok(&mut s, add(id));
    }
    let before = s.state();
    drop(s);
    // As earlier versions wrote it: an empty item list on each unit, and before that a marks
    // switch (Jinx's off), a shop goal or star levels.
    let path = dir.join("plans.json");
    let mut json: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
    let units = json["plans"][1]["units"].as_array_mut().unwrap();
    units[0]["marks"] = false.into();
    units[1]["marks"] = false.into();
    units[2]["marks"] = true.into();
    units[2]["items"] = serde_json::json!([]);
    units[3]["goal"] = "off".into();
    units[4]["stars"] = 3.into();
    units[4]["goal"] = "three".into();
    fs::write(&path, serde_json::to_string(&json).unwrap()).unwrap();

    let mut s = open(&dir);
    let st = s.state();
    assert_eq!(st.error, None, "read as it is, no repair");
    assert!(!st.dirty);
    assert_eq!(st.revision, before.revision);
    assert_eq!(st.active.id, before.active.id);
    assert_eq!(st.active.units, before.active.units);
    // Jinx, whose marks were off, is marked.
    let m = match_shop(
        &Wanted::all(s.active(), s.revision()),
        &frame(1, 0, 1000),
        1000,
    );
    assert!(marked(&m).contains(&(0, false)));
    // The old fields aren't written back.
    ok(&mut s, add("DA_Lux19"));
    let text = fs::read_to_string(&path).unwrap();
    for field in ["\"marks\"", "\"goal\"", "\"stars\""] {
        assert!(!text.contains(field), "{field} written");
    }
}

/// A held mark lasts HOLD_MS from its own last good read: a later frame that only keeps it
/// doesn't push its expiry out.
#[test]
fn a_held_mark_expires_from_its_own_last_good_read() {
    let plan = plan_of(&["DA_Jinx19"]);
    let wanted = Wanted::all(&plan, 0);
    let (mut m, mut hold) = (ShopMatcher::new(), MarkHold::new());
    let good = frame(1, 0, 1000);
    let out = hold.apply(
        &wanted,
        &good,
        m.accept(&wanted, &good, 1000).unwrap(),
        1000,
    );
    assert_eq!(
        (marked(&out), out.expires_ms),
        (vec![(0, false)], 1000 + MARK_TTL_MS)
    );
    // Unread at 1500: still held, but only until 1600, not 2100.
    let mut f = frame(1, 1, 1500);
    f.slots[0] = slot(SlotKind::Unknown, &[], 0.0, 0.1);
    f.slots[2] = slot(SlotKind::Unknown, &[], 0.0, 0.4);
    let out = hold.apply(&wanted, &f, m.accept(&wanted, &f, 1500).unwrap(), 1500);
    assert_eq!(
        (marked(&out), out.expires_ms),
        (vec![(0, false)], 1000 + HOLD_MS)
    );
    // A second mark read well later: the earliest expiry goes out.
    let mut f = frame(1, 2, 1550);
    f.slots[0] = slot(SlotKind::Unknown, &[], 0.0, 0.1);
    f.slots[2] = slot(SlotKind::Resolved, &["DA_Jinx19"], 1.0, 0.4);
    let out = hold.apply(&wanted, &f, m.accept(&wanted, &f, 1550).unwrap(), 1550);
    assert_eq!(marked(&out), [(0, false), (2, false)]);
    assert_eq!(out.expires_ms, 1000 + HOLD_MS);
    // Once the first is gone, the shorter of the second's hold and the feed's TTL.
    let mut f = frame(1, 3, 1601);
    f.slots[0] = slot(SlotKind::Unknown, &[], 0.0, 0.1);
    f.slots[2] = slot(SlotKind::Unknown, &[], 0.0, 0.4);
    let out = hold.apply(&wanted, &f, m.accept(&wanted, &f, 1601).unwrap(), 1601);
    assert_eq!(
        (marked(&out), out.expires_ms),
        (vec![(2, false)], 1601 + MARK_TTL_MS)
    );
}
