//! Turns the shop reader's raw text into the planner's [`ShopFrame`]: each card's name resolved
//! to catalog units ([`ShopNames`]).

use buddy_planner::{NormRect, SHOP_SLOTS, ShopFrame, ShopSlot, SlotKind};
use buddy_set::{ShopNames, name_key};
use buddy_vision::shop::{CardRead, ShopRead};

/// One card's slot; `Unknown` while the shop isn't on screen. Only a slot with no name and no card in
/// it is `Empty`: a card that couldn't be read is `Unknown`, so it contradicts no mark.
fn slot(names: &ShopNames, card: &CardRead, visible: bool) -> ShopSlot {
    let [x, y, w, h] = card.rect;
    let candidate_ids = if visible {
        names.units(&card.name)
    } else {
        &[]
    };
    let kind = match candidate_ids {
        [_] => SlotKind::Resolved,
        [_, ..] => SlotKind::Ambiguous,
        [] if visible && !card.occupied && name_key(&card.name).is_empty() => SlotKind::Empty,
        [] => SlotKind::Unknown,
    };
    ShopSlot {
        kind,
        candidate_ids: candidate_ids.to_vec(),
        // A name is a champion's or no one's: nothing in between comes out of the reader.
        confidence: if kind == SlotKind::Unknown { 0.0 } else { 1.0 },
        changed: card.changed,
        rect: NormRect { x, y, w, h },
        traits: visible.then(|| card.traits.clone()).flatten(),
        confirmed: visible && card.confirmed,
    }
}

/// The planner's frame for one read.
pub fn frame(names: &ShopNames, read: &ShopRead, epoch: u64, seq: u64, t_ms: u64) -> ShopFrame {
    let slots: [ShopSlot; SHOP_SLOTS] =
        std::array::from_fn(|i| slot(names, &read.cards[i], read.visible));
    ShopFrame {
        epoch,
        seq,
        t_ms,
        visible: read.visible,
        slots,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use buddy_set::Catalog;

    /// The frozen Set 19 catalog, a copy of the bundled one (crates/planner/tests/fixtures).
    fn catalog() -> Catalog {
        let pack = include_str!("../../../crates/planner/tests/fixtures/setpack.set19.json");
        Catalog::from_setpack(&serde_json::from_str(pack).unwrap())
    }

    fn card(name: &str) -> CardRead {
        CardRead {
            name: name.into(),
            occupied: !name.is_empty(),
            confirmed: false,
            changed: false,
            rect: [0.3, 0.85, 0.07, 0.14],
            traits: None,
        }
    }

    #[test]
    fn a_slot_is_what_its_name_stands_for() {
        let names = ShopNames::new(&catalog());
        let akalis = ["DA_AkaliKDA19", "DA_Akali_TrueDamage19"];
        for (name, occupied, kind, ids, confidence) in [
            ("JINX", true, SlotKind::Resolved, &["DA_Jinx19"][..], 1.0),
            // A name read counts even where no card was seen.
            ("Jinx", false, SlotKind::Resolved, &["DA_Jinx19"], 1.0),
            ("Akali", true, SlotKind::Ambiguous, &akalis, 1.0),
            // The Vi case: a card whose name doesn't read is no bought slot, so it can't contradict
            // a held mark.
            ("Yi", true, SlotKind::Unknown, &[], 0.0),
            ("", true, SlotKind::Unknown, &[], 0.0),
            ("", false, SlotKind::Empty, &[], 1.0),
            ("-", false, SlotKind::Empty, &[], 1.0),
        ] {
            let read = CardRead {
                occupied,
                ..card(name)
            };
            let slot = slot(&names, &read, true);
            assert_eq!((slot.kind, slot.confidence), (kind, confidence), "{name:?}");
            assert_eq!(slot.candidate_ids, ids, "{name:?}");
        }
    }

    #[test]
    fn a_hidden_shops_cards_are_unknown() {
        let names = ShopNames::new(&catalog());
        let read = |visible| ShopRead {
            visible,
            cards: std::array::from_fn(|i| CardRead {
                changed: i == 2,
                rect: [0.1 * i as f32, 0.85, 0.07, 0.14],
                ..card("Jinx")
            }),
            ocr_ran: true,
            traits_ran: false,
            ms: 1.0,
        };
        let hidden = frame(&names, &read(false), 3, 4, 5);
        assert_eq!((hidden.epoch, hidden.seq, hidden.t_ms), (3, 4, 5));
        assert!(!hidden.visible);
        for (i, slot) in hidden.slots.iter().enumerate() {
            assert_eq!(slot.kind, SlotKind::Unknown);
            assert!(slot.candidate_ids.is_empty());
            assert_eq!(slot.confidence, 0.0);
            assert_eq!(slot.changed, i == 2);
            assert_eq!(slot.rect.x, 0.1 * i as f32);
        }
        let shown = frame(&names, &read(true), 3, 4, 5);
        assert!(shown.visible);
        for slot in &shown.slots {
            assert_eq!(slot.kind, SlotKind::Resolved);
            assert_eq!(slot.candidate_ids, ["DA_Jinx19"]);
        }
        assert!(shown.slots[2].changed && !shown.slots[1].changed);
    }
}
