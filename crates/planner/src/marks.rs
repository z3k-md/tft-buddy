//! The marks drawn over the shop's cards: which champions want one ([`Wanted`]), and the marks for
//! each read ([`ShopMarker`]).

use std::collections::{BTreeMap, BTreeSet};

use buddy_match::SHOP_SLOTS;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::plan::Plan;
use crate::shop::{NormRect, ShopFrame, ShopSlot, SlotKind};
use crate::tabs::FlagColor;

/// How old a frame may be, from capture to marking, and still mark cards.
pub const FRESH_MS: u64 = 250;
/// How long after its frame's capture a mark may be drawn.
pub const MARK_TTL_MS: u64 = 250;
/// How long a card keeps its mark through reads that neither confirm nor contradict it, from the
/// capture of its last good read.
pub const HOLD_MS: u64 = 600;
/// How long the shop must read as hidden before its marks drop: a single hidden read can be a blip
/// in the visibility check.
const HIDDEN_MS: u64 = 50;

/// A frame drawn around a shop card.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct ShopMark {
    /// The slot, 0-4 from the left.
    pub index: u8,
    /// The slot's `rect`. The overlay draws the frame so name, cost and portrait stay
    /// uncovered.
    pub rect: NormRect,
    /// Only some of the card's candidates are planned: draw a "?".
    pub ambiguous: bool,
    /// The one champion this card is marked for, which its tick box ticks off; `None` when it
    /// could be either of two (an "Akali" card with both planned), so it gets no box.
    pub unit_id: Option<String>,
    /// With two plans lit, the flag of each that wants the card, in tab order. Empty while one is.
    pub flags: Vec<FlagColor>,
}

/// The marks to draw now, emitted as `planner://marks`. Each one replaces the previous one whole.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct ShopMarks {
    /// Don't draw these marks after this time, Unix ms, even if nothing replaces them.
    pub expires_ms: u64,
    /// At most one per slot, by `index` ascending. Empty clears the overlay.
    pub marks: Vec<ShopMark>,
}

impl ShopMarks {
    /// No marks, expiring at `now_ms`: the clear when the marks turn off or the feed stalls.
    pub fn none(now_ms: u64) -> ShopMarks {
        ShopMarks {
            expires_ms: now_ms,
            marks: Vec::new(),
        }
    }
}

/// The champions whose shop cards are marked, for one plan revision: every champion in the lit
/// plans, as the game's own planner highlights its picks, less those the player ticked off this
/// match. A plan has no star levels, so a champion stays marked until then however many copies the
/// player holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Wanted {
    plan_revision: u64,
    /// By unit id, the flags its marks fly ([`ShopMark::flags`]).
    ids: BTreeMap<String, Vec<FlagColor>>,
}

impl Wanted {
    /// Every champion in the lit plans ([`crate::PlanStore::lit`]).
    pub fn lit(plans: &[(&Plan, FlagColor)], plan_revision: u64) -> Wanted {
        let flagged = plans.len() > 1;
        let mut ids: BTreeMap<String, Vec<FlagColor>> = BTreeMap::new();
        for (plan, color) in plans {
            for unit in &plan.units {
                let flags = ids.entry(unit.unit_id.clone()).or_default();
                if flagged && !flags.contains(color) {
                    flags.push(*color);
                }
            }
        }
        Wanted { plan_revision, ids }
    }

    /// Less the champions the player is done with this match.
    pub fn without(mut self, done: &BTreeSet<String>) -> Wanted {
        self.ids.retain(|id, _| !done.contains(id));
        self
    }

    /// The shop marks this champion's cards.
    pub fn contains(&self, unit_id: &str) -> bool {
        self.ids.contains_key(unit_id)
    }

    /// The mark for slot `index`, when its read names a champion wanted.
    fn mark(&self, index: usize, slot: &ShopSlot) -> Option<ShopMark> {
        if !slot.named() {
            return None;
        }
        let candidates = slot.candidate_ids.iter();
        let planned: Vec<_> = candidates
            .filter_map(|id| self.ids.get_key_value(id))
            .collect();
        let (first, _) = planned.first()?;
        // Both Akalis of a card, one in each plan: it flies both flags.
        let mut flags: Vec<FlagColor> = Vec::new();
        for color in planned.iter().flat_map(|(_, flags)| *flags) {
            if !flags.contains(color) {
                flags.push(*color);
            }
        }
        Some(ShopMark {
            index: index as u8,
            rect: slot.rect,
            ambiguous: planned.len() < slot.candidate_ids.len(),
            unit_id: (planned.len() == 1).then(|| (*first).clone()),
            flags,
        })
    }
}

/// Turns the shop reader's frames into the marks to draw. One per shop thread.
///
/// Every card whose name reads as a champion wanted is marked, in a fresh frame of an open shop.
/// Reads shake, though: the cursor crosses a card, a name is missed, a slow read arrives stale.
/// Drawn raw, a mark would blink with each, so a card keeps its mark for [`HOLD_MS`] until a read
/// contradicts it. A card that changed may be another one, and keeps nothing.
#[derive(Debug, Clone, Default)]
pub struct ShopMarker {
    /// The `(epoch, seq)` of the newest frame marked.
    newest: Option<(u64, u64)>,
    held: [Option<Held>; SHOP_SLOTS],
    /// What the held marks were made for: anything else drops them.
    wanted: Option<Wanted>,
    /// When the first of the hidden frames in a row was captured, Unix ms.
    hidden_since: Option<u64>,
}

#[derive(Debug, Clone)]
struct Held {
    mark: ShopMark,
    /// When its last good read was captured, Unix ms.
    read_ms: u64,
}

impl ShopMarker {
    /// The marks to draw once `frame` was read. `None` when it isn't newer than the last one, such as
    /// a late frame from before a resize: the marks shown stay.
    pub fn read(&mut self, wanted: &Wanted, frame: &ShopFrame, now_ms: u64) -> Option<ShopMarks> {
        let key = (frame.epoch, frame.seq);
        if self.newest.is_some_and(|newest| key <= newest) {
            return None;
        }
        self.newest = Some(key);
        if self.wanted.as_ref() != Some(wanted) {
            self.clear();
            self.wanted = Some(wanted.clone());
        }
        let closed = self.closed(frame);
        let live = frame.visible && now_ms <= frame.t_ms.saturating_add(FRESH_MS);
        for (i, (held, slot)) in self.held.iter_mut().zip(&frame.slots).enumerate() {
            if let Some(mark) = live.then(|| wanted.mark(i, slot)).flatten() {
                let read_ms = frame.t_ms;
                *held = Some(Held { mark, read_ms });
                continue;
            }
            // A stale read marks nothing, but still says what the card is.
            let another = slot.kind == SlotKind::Empty
                || slot.named() && !slot.candidate_ids.iter().any(|id| wanted.contains(id));
            let gone = closed || slot.changed || frame.visible && another;
            held.take_if(|h| gone || frame.t_ms.saturating_sub(h.read_ms) > HOLD_MS);
        }
        Some(self.held_at(frame.t_ms))
    }

    /// Drops the marks of cards that changed, before their new names are read. `None` when none of
    /// them had one.
    pub fn cards_changed(&mut self, changed: [bool; SHOP_SLOTS], t_ms: u64) -> Option<ShopMarks> {
        let mut dropped = false;
        for (held, changed) in self.held.iter_mut().zip(changed) {
            dropped |= held.take_if(|_| changed).is_some();
        }
        dropped.then(|| self.held_at(t_ms))
    }

    /// Drops every mark: they were turned off, or reads stopped coming.
    pub fn clear(&mut self) {
        self.held = Default::default();
        self.hidden_since = None;
    }

    /// The shop has been off screen for longer than a blip.
    fn closed(&mut self, frame: &ShopFrame) -> bool {
        if frame.visible {
            self.hidden_since = None;
            return false;
        }
        let since = *self.hidden_since.get_or_insert(frame.t_ms);
        frame.t_ms.saturating_sub(since) >= HIDDEN_MS
    }

    /// The marks held, for a frame captured at `t_ms`. They expire together, with the first.
    fn held_at(&self, t_ms: u64) -> ShopMarks {
        let held = self.held.iter().flatten();
        let ends = held.clone().map(|h| h.read_ms.saturating_add(HOLD_MS));
        ShopMarks {
            expires_ms: ends.fold(t_ms.saturating_add(MARK_TTL_MS), u64::min),
            marks: held.map(|h| h.mark.clone()).collect(),
        }
    }
}
