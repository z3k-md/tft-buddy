//! Turns the shop reader's raw text into the planner's [`ShopFrame`]: each card's name resolved
//! to catalog units ([`ShopNames`]).

use buddy_planner::{NormRect, SHOP_SLOTS, ShopFrame, ShopNames, ShopSlot, SlotKind};
use buddy_vision::shop::{CardRead, ShopRead};

/// One card's slot; `Unknown` while the shop isn't on screen.
fn slot(names: &ShopNames, card: &CardRead, visible: bool) -> ShopSlot {
    let [x, y, w, h] = card.rect;
    let (kind, candidate_ids, confidence) = if visible {
        names.classify(&card.name, card.occupied)
    } else {
        (SlotKind::Unknown, Vec::new(), 0.0)
    };
    ShopSlot {
        kind,
        candidate_ids,
        confidence,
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
    use buddy_planner::Catalog;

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

    /// The Vi case: a card whose name doesn't read is no bought slot, so it can't contradict a
    /// held mark.
    #[test]
    fn an_unread_card_is_unknown_not_empty() {
        let names = ShopNames::new(&catalog());
        let unread = CardRead {
            occupied: true,
            ..card("")
        };
        let bought = slot(&names, &card(""), true);
        assert_eq!(bought.kind, SlotKind::Empty);
        let slot = slot(&names, &unread, true);
        assert_eq!((slot.kind, slot.confidence), (SlotKind::Unknown, 0.0));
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
