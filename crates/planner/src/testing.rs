//! The shops this crate's tests read.

use buddy_match::{SHOP_SLOTS, ShopSlot};

use crate::shop::{NormRect, ShopFrame, SlotRead};

/// A still card that could be any of these champions; unread without one.
pub(crate) fn card(ids: &[&str]) -> SlotRead {
    SlotRead {
        slot: ShopSlot::Card {
            unit_ids: ids.iter().map(|id| id.to_string()).collect(),
        },
        changed: false,
        rect: NormRect {
            x: 0.25,
            y: 0.86,
            w: 0.09,
            h: 0.12,
        },
        traits: None,
        confirmed: false,
    }
}

pub(crate) fn bought() -> SlotRead {
    SlotRead {
        slot: ShopSlot::Empty,
        ..card(&[])
    }
}

/// A shop on screen at `t_ms`.
pub(crate) fn shop(t_ms: u64, slots: [SlotRead; SHOP_SLOTS]) -> ShopFrame {
    ShopFrame {
        epoch: 1,
        seq: 0,
        t_ms,
        visible: true,
        slots,
    }
}

/// One of five such cards.
pub(crate) fn shop_of(t_ms: u64, card: &SlotRead) -> ShopFrame {
    shop(t_ms, std::array::from_fn(|_| card.clone()))
}

/// A screen without the shop at `t_ms`.
pub(crate) fn hidden(t_ms: u64) -> ShopFrame {
    ShopFrame {
        visible: false,
        ..shop_of(t_ms, &card(&[]))
    }
}
