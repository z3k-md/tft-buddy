//! What the shop says: a card that leaves it is a buy, and the unit that lands is that champion.

use buddy_match::{Buy, SHOP_SLOTS, ShopSlot as Card, StarUp, StarWatch};

use super::{ALIKE, Came, MAX_GAP_MS, Tracked, TrackedAt, Units, has_one_more, only, shown};
use crate::set;
use crate::state::{BoardRead, BoardUnit, ShopSlot};

/// How long after a card was gone its unit may first be seen: the shop and the board are read
/// apart.
const LANDS_MS: u64 = 1_500;
/// How long before a card was last seen: it may still be drawn as its unit lands.
const EARLY_MS: u64 = 300;
/// How long a buy waits for its unit once the board is in sight. Longer than any unit it could
/// be is weighed for, so that a buy forgotten never leaves its unit to another.
const WAITS_MS: u64 = 4 * LANDS_MS;

/// The buys so far, and those no unit has answered for yet.
#[derive(Debug, Clone, Default, PartialEq)]
pub(super) struct Buys {
    watch: StarWatch,
    due: Vec<Due>,
}

/// A buy whose unit is still to come.
#[derive(Debug, Clone, PartialEq)]
struct Due {
    buy: Buy,
    /// When the board was first read after it, Unix ms.
    board_ms: Option<u64>,
}

impl Due {
    /// Whether a unit can be what it brought, by when it came.
    fn may_be(&self, tracked: &Tracked) -> bool {
        tracked.bought.is_none() && tracked.star == Some(1) && self.came_with(&tracked.came)
    }

    /// Around the buy or, for one made with the board out of sight, on the first board after it.
    fn came_with(&self, came: &Came) -> bool {
        let buy = &self.buy;
        let around = buy.seen_ms.saturating_sub(EARLY_MS)..=buy.t_ms + LANDS_MS;
        let after =
            Some(came.t_ms) == self.board_ms && came.before_ms.is_some_and(|b| b <= buy.t_ms);
        came.before_ms.is_some() && (after || around.contains(&came.t_ms) && !came.over_a_gap())
    }
}

impl Buys {
    pub fn any_due(&self) -> bool {
        !self.due.is_empty()
    }

    /// Whether a unit that comes now may be one bought.
    pub fn may_land(&self, t_ms: u64) -> bool {
        self.due.iter().any(|d| t_ms <= d.buy.t_ms + LANDS_MS)
    }
}

impl Units {
    /// Takes the shop as read from a cut captured at `t_ms`, left to right.
    pub fn shop(&mut self, slots: &[ShopSlot], t_ms: u64) {
        let Ok(slots) = <&[ShopSlot; SHOP_SLOTS]>::try_from(slots) else {
            return;
        };
        let changed = slots.each_ref().map(|slot| slot.changed);
        let cards = slots.each_ref().map(card);
        let bought = self.buys.watch.shop(&cards, changed, t_ms);
        self.buys.due.extend(bought.into_iter().map(|buy| Due {
            buy,
            board_ms: None,
        }));
    }

    /// The shop looked at `t_ms` as it did when it was last read.
    pub fn shop_unchanged(&mut self, t_ms: u64) {
        self.buys.watch.shop_unchanged(t_ms);
    }

    /// Who the shop said a starred-up unit's copies were: units a star lower that look like it
    /// and have just left the board. `None` when no one said, or they were said to differ.
    pub(super) fn starred_up(&self, unit: &BoardUnit, left: &[TrackedAt]) -> Option<String> {
        let look = shown(unit)?;
        let is_copy = |h: &&Tracked| {
            has_one_more(h.star, unit.star)
                && (h.sign.as_ref()).is_some_and(|sign| sign.likeness(&look.sign) >= ALIKE)
        };
        let copies = left.iter().map(|&h| &self.tracked[h]).filter(is_copy);
        let mut names = copies.filter_map(|h| h.bought.as_ref());
        let name = names.next()?;
        names.all(|other| other == name).then(|| name.clone())
    }

    /// Gives the units that have just come the names of the cards bought.
    pub(super) fn land(&mut self, board: &BoardRead) {
        let t_ms = board.t_ms;
        for due in &mut self.buys.due {
            if due.buy.t_ms <= t_ms {
                due.board_ms.get_or_insert(t_ms);
            }
        }
        // What the buys starred up, once the star counts settle.
        let starred_up = board.stars().and_then(|s| self.buys.watch.board(s, t_ms));
        if let Some(StarUp::Sure { unit_id, star, .. }) = starred_up {
            self.merge(unit_id, star, t_ms);
        }
        self.buys.due.retain(|Due { buy, board_ms }| {
            board_ms.is_none_or(|from| t_ms.saturating_sub(from.max(buy.t_ms)) <= WAITS_MS)
        });
        // Those seen for who they are answer for their own buys, and one unit and one buy left
        // over belong together.
        self.pair_buys_seen();
        self.pair_the_last_buy(t_ms);
    }

    /// Buys of this champion merged into a unit that has this many stars now, which explains every
    /// change to the board. So a unit that came with them is a copy left over, and none still to come
    /// is. The merge took one of them at least.
    fn merge(&mut self, unit_id: String, star: u8, t_ms: u64) {
        let of_it = |d: &mut Due| d.buy.unit_ids.contains(&unit_id);
        let merged: Vec<Due> = self.buys.due.extract_if(.., of_it).collect();
        let is_left = |h: &&mut Tracked| {
            h.gone_ms.is_none() && !h.came.may_have_moved && merged.iter().any(|d| d.may_be(h))
        };
        let left: Vec<&mut Tracked> = self.tracked.iter_mut().filter(is_left).collect();
        if left.len() < merged.len() {
            for tracked in left.into_iter().filter(|h| !h.seen.named) {
                tracked.bought = Some(unit_id.clone());
            }
        }
        let new = self.tracked.iter_mut().filter(|h| {
            h.star == Some(star)
                && h.gone_ms.is_none()
                && !h.came.over_a_gap()
                && t_ms.saturating_sub(h.came.t_ms) <= MAX_GAP_MS
        });
        if let Some(tracked) = only(new) {
            tracked.bought = Some(unit_id);
        }
    }

    /// Pairs each buy with a unit that came with it and is seen to be its champion.
    fn pair_buys_seen(&mut self) {
        let tracked = &mut self.tracked;
        self.buys.due.retain(|due| {
            let own = tracked.iter_mut().find(|h| {
                let seen = h.pictured();
                h.gone_ms.is_none()
                    && due.may_be(h)
                    && due.buy.unit_ids.iter().any(|id| Some(&**id) == seen)
            });
            let Some(own) = own else { return true };
            own.bought = own.pictured().map(str::to_owned);
            false
        });
    }

    /// Pairs the only buy left with the only unit that can be its.
    fn pair_the_last_buy(&mut self, t_ms: u64) {
        let [due] = self.buys.due.as_slice() else {
            return;
        };
        let [unit_id] = due.buy.unit_ids.as_slice() else {
            return;
        };
        // The card may have gone into one that starred up instead.
        let merged = |h: &Tracked| h.star != Some(1) && due.came_with(&h.came);
        if self.tracked.iter().any(merged) {
            return;
        }
        // Until both have had their time, another unit could still land or another card leave.
        // One that's off the board for a moment may still be the one.
        if let Some(tracked) = only(self.tracked.iter_mut().filter(|h| due.may_be(h)))
            && let since = t_ms.saturating_sub(due.buy.t_ms.max(tracked.came.t_ms))
            && (LANDS_MS..=2 * LANDS_MS).contains(&since)
            && tracked.gone_ms.is_none()
            && !tracked.came.may_have_moved
            && (tracked.came.alone || !tracked.came.over_a_gap())
            && tracked.sign.is_some()
            && !tracked.seen.named
        {
            tracked.bought = Some(unit_id.clone());
            self.buys.due.clear();
        }
    }
}

/// A shop slot as the match has it: whether a card is there, and whose.
pub(crate) fn card(slot: &ShopSlot) -> Card {
    if slot.name.is_none() && !slot.unread {
        return Card::Empty;
    }
    let name = slot.name.as_deref().unwrap_or_default();
    Card::Card {
        unit_ids: set::shop_names().units(name).to_vec(),
    }
}
