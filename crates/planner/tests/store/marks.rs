//! The marks on the shop's cards.

use super::*;

const JINX: &str = "DA_Jinx19";
const KDA: &str = "DA_AkaliKDA19";
const TRUE_DAMAGE: &str = "DA_Akali_TrueDamage19";

/// The marker, and what it marks.
struct Shop {
    marker: ShopMarker,
    wanted: Wanted,
}

impl Shop {
    fn planning(units: &[&str]) -> Shop {
        Shop {
            marker: ShopMarker::default(),
            wanted: wanted(units),
        }
    }

    /// The marks after a read that took no time.
    fn read(&mut self, frame: &ShopFrame) -> ShopMarks {
        self.read_at(frame, frame.t_ms)
    }

    fn read_at(&mut self, frame: &ShopFrame, now_ms: u64) -> ShopMarks {
        let read = self.marker.read(&self.wanted, frame, now_ms);
        read.expect("newer than the last")
    }
}

fn wanted(units: &[&str]) -> Wanted {
    let plan = Lit {
        unit_ids: units.iter().map(|id| id.to_string()).collect(),
        flag: None,
    };
    Wanted::lit(vec![plan])
}

pub(super) fn slot(ids: &[&str], x: f32) -> ShopSlot {
    ShopSlot {
        kind: match ids {
            [] => SlotKind::Unknown,
            [_] => SlotKind::Resolved,
            _ => SlotKind::Ambiguous,
        },
        candidate_ids: ids.iter().map(|s| s.to_string()).collect(),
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

fn unread() -> ShopSlot {
    slot(&[], 0.0)
}

fn bought() -> ShopSlot {
    ShopSlot {
        kind: SlotKind::Empty,
        ..unread()
    }
}

/// A shop with Jinx in slot 0 and an Akali in slot 1.
fn frame(seq: u64, t_ms: u64) -> ShopFrame {
    ShopFrame {
        epoch: 1,
        seq,
        t_ms,
        visible: true,
        slots: [
            slot(&[JINX], 0.1),
            slot(&[KDA, TRUE_DAMAGE], 0.25),
            unread(),
            unread(),
            bought(),
        ],
    }
}

/// The same, all but slot 0's card, which is `card`.
pub(super) fn with_first(seq: u64, t_ms: u64, card: ShopSlot) -> ShopFrame {
    let mut f = frame(seq, t_ms);
    f.slots[0] = card;
    f
}

fn hidden(seq: u64, t_ms: u64) -> ShopFrame {
    ShopFrame {
        visible: false,
        slots: std::array::from_fn(|_| unread()),
        ..frame(seq, t_ms)
    }
}

/// The marked slots, and whether each has a "?".
fn marked(m: &ShopMarks) -> Vec<(u8, bool)> {
    m.marks.iter().map(|m| (m.index, m.ambiguous)).collect()
}

const BOTH: [(u8, bool); 2] = [(0, false), (1, true)];
const AKALI: [(u8, bool); 1] = [(1, true)];

#[test]
fn shop_scenarios_give_the_expected_marks() {
    let plans: std::collections::HashMap<String, Plan> = fixture::<Vec<Case<Plan>>>("plans.json")
        .into_iter()
        .map(|c| (c.name, c.value))
        .collect();
    for Case { name, value, .. } in fixture::<Vec<Case<ShopScenario>>>("shop_scenarios.json") {
        let units = plans[&value.plan].units.iter();
        let ids: Vec<&str> = units.map(|u| u.unit_id.as_str()).collect();
        let wanted = wanted(&ids);
        let mut marker = ShopMarker::default();
        for (n, step) in value.steps.iter().enumerate() {
            let got = marker.read(&wanted, &step.frame, step.now_ms);
            assert_eq!(got, step.expect, "{name} step {n}");
        }
    }
}

#[test]
fn a_card_that_could_be_two_champions_is_ticked_off_as_the_one_left() {
    let ids = |shop: &mut Shop| -> Vec<_> {
        let marks = shop.read(&frame(0, 1000)).marks;
        marks
            .into_iter()
            .map(|m| (m.unit_id, m.ambiguous))
            .collect()
    };
    let both = [JINX, KDA, TRUE_DAMAGE];
    let jinx = (Some(JINX.to_owned()), false);
    // The card could be either: no box to tick, and no doubt that it's planned.
    let mut shop = Shop::planning(&both);
    assert_eq!(ids(&mut shop), [jinx.clone(), (None, false)]);
    let mut shop = Shop::planning(&both);
    shop.wanted = shop.wanted.without(&BTreeSet::from([KDA.to_owned()]));
    assert_eq!(ids(&mut shop), [jinx, (Some(TRUE_DAMAGE.to_owned()), true)]);
}

#[test]
fn a_mark_rides_out_shaky_reads_until_its_hold_ends() {
    let mut shop = Shop::planning(&[JINX, KDA]);
    assert_eq!(marked(&shop.read(&frame(0, 1000))), BOTH);
    // Its name still reads under the cursor, so that's a good read.
    let mut under_cursor = frame(1, 1100);
    under_cursor.slots[0].changed = true;
    assert_eq!(marked(&shop.read(&under_cursor)), BOTH);
    assert_eq!(marked(&shop.read(&with_first(2, 1200, unread()))), BOTH);
    assert_eq!(marked(&shop.read(&hidden(3, 1300))), BOTH);
    let stale = shop.read_at(&frame(4, 1400), 1401 + FRESH_MS);
    assert_eq!(marked(&stale), BOTH);
    let last = shop.read(&with_first(5, 1100 + HOLD_MS, unread()));
    assert_eq!(marked(&last), BOTH);
    let over = shop.read(&with_first(6, 1101 + HOLD_MS, unread()));
    assert_eq!(marked(&over), AKALI);
}

#[test]
fn a_moving_card_is_marked_as_soon_as_its_name_reads_but_not_from_a_stale_read() {
    let mut f = frame(0, 1000);
    f.slots[0].changed = true;
    assert_eq!(marked(&Shop::planning(&[JINX]).read(&f)), [(0, false)]);
    let late = Shop::planning(&[JINX]).read_at(&f, 1001 + FRESH_MS);
    assert_eq!(marked(&late), []);
}

#[test]
fn a_partial_reroll_drops_only_changed_marks_before_the_names_arrive() {
    let mut shop = Shop::planning(&[JINX, KDA]);
    shop.read(&frame(0, 1000));
    let changed = [true, false, true, true, true];
    let left = shop.marker.cards_changed(changed, 1017).unwrap();
    assert_eq!(marked(&left), AKALI);
    assert_eq!(shop.marker.cards_changed(changed, 1017), None);
    let mut moving = unread();
    moving.changed = true;
    assert_eq!(marked(&shop.read(&with_first(1, 1017, moving))), AKALI);
}

#[test]
fn a_mark_drops_once_a_read_contradicts_it() {
    let mut moving = unread();
    moving.changed = true;
    let vi = slot(&["DA_Vi19"], 0.1);
    for card in [bought(), vi, moving] {
        let mut shop = Shop::planning(&[JINX, KDA]);
        shop.read(&frame(0, 1000));
        let marks = shop.read(&with_first(1, 1100, card.clone()));
        assert_eq!(marked(&marks), AKALI, "{card:?}");
    }
    // Hidden for longer than a blip: the shop closed.
    let mut shop = Shop::planning(&[JINX, KDA]);
    shop.read(&frame(0, 1000));
    for (seq, t_ms, left) in [(1, 1010, 2), (2, 1059, 2), (3, 1060, 0)] {
        assert_eq!(shop.read(&hidden(seq, t_ms)).marks.len(), left, "{t_ms}");
    }
}

#[test]
fn nothing_is_held_once_a_champion_leaves_the_plan_or_is_ticked_off() {
    let done = BTreeSet::from([JINX.to_owned()]);
    let ticked = wanted(&[JINX, KDA]).without(&done);
    for changed in [ticked, wanted(&[KDA])] {
        let mut shop = Shop::planning(&[JINX, KDA]);
        shop.read(&frame(0, 1000));
        shop.wanted = changed;
        // A read that would have kept Jinx's mark.
        let marks = shop.read(&with_first(1, 1100, unread()));
        assert_eq!(marked(&marks), AKALI);
    }
}

#[test]
fn marks_are_held_through_an_edit_that_leaves_the_champions_as_they_are() {
    let mut s = new_store();
    ok(&mut s, add_at(JINX, 0, 0));
    let mut marker = ShopMarker::default();
    let mut read = |s: &PlanStore, frame| {
        let wanted = Wanted::lit(s.lit());
        marked(&marker.read(&wanted, &frame, frame.t_ms).unwrap())
    };
    assert_eq!(read(&s, frame(0, 1000)), [(0, false)]);
    let hex = Hex { row: 1, col: 1 };
    ok(&mut s, PlanEdit::Place { index: 0, hex });
    assert_eq!(read(&s, with_first(1, 1100, unread())), [(0, false)]);
}

/// A later frame that only keeps a mark doesn't push its expiry out.
#[test]
fn marks_expire_with_the_first_of_their_holds() {
    let mut shop = Shop::planning(&[JINX]);
    let jinx_in_2 = |seq, t_ms, id: &[&str]| {
        let mut f = with_first(seq, t_ms, unread());
        f.slots[2] = slot(id, 0.4);
        f
    };
    let mut read = |f: ShopFrame| {
        let marks = shop.read(&f);
        (marked(&marks), marks.expires_ms)
    };
    let (first, second) = ((0, false), (2, false));
    assert_eq!(read(frame(0, 1000)), (vec![first], 1000 + MARK_TTL_MS));
    let kept = read(jinx_in_2(1, 1500, &[]));
    assert_eq!(kept, (vec![first], 1000 + HOLD_MS));
    let two = read(jinx_in_2(2, 1550, &[JINX]));
    assert_eq!(two, (vec![first, second], 1000 + HOLD_MS));
    let one = read(jinx_in_2(3, 1601, &[]));
    assert_eq!(one, (vec![second], 1601 + MARK_TTL_MS));
}
