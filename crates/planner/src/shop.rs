//! What the shop reader sees ([`ShopFrame`]) and the marks drawn over it ([`ShopMarks`]).
//!
//! # Frame order: epoch and seq
//!
//! `epoch` names one unbroken run of the capture: same capture session, same client size. The
//! host starts a new, higher epoch whenever either changes (a new window or rate restarts the
//! capture; a resize changes the frames' size), and `seq` restarts at 0 in each epoch and goes
//! up by one per frame read. Frames are ordered by `(epoch, seq)`. The matcher keeps the newest
//! `(epoch, seq)` it accepted and drops any frame that isn't newer: it emits nothing for it, and
//! the marks already shown stay. So a late frame of an old epoch, or of an old size, is never
//! drawn, while the first frame after a resize (seq 0 of a higher epoch) is.
//!
//! # When a card is marked
//!
//! For each accepted frame the matcher emits a [`ShopMarks`] that replaces the previous one
//! whole. Slot `i` gets a mark when all of these hold:
//!
//! 1. the frame is `visible`;
//! 2. the frame is fresh: `now_ms <= t_ms + FRESH_MS`;
//! 3. the slot isn't `changed`;
//! 4. the slot is `resolved` or `ambiguous`, with `confidence >= MIN_CONFIDENCE`;
//! 5. at least one of its `candidate_ids` is a champion a lit plan ([`crate::tabs`])
//!    still wants ([`Wanted`]: every champion in them, less those the player ticked off this match).
//!
//! The mark is `ambiguous` when the slot is `ambiguous` and not every candidate is in the plan
//! (an "Akali" card with only one Akali planned: the UI adds a "?"). Every card that passes is
//! marked, so two Jinx cards get two marks. A frame that is hidden, stale or blank still emits
//! a `ShopMarks`, with no marks, which clears the overlay.
//!
//! # Expiry
//!
//! The matcher sets `expires_ms = t_ms + MARK_TTL_MS`, and the overlay stops drawing a
//! `ShopMarks` once its clock passes `expires_ms`, even if nothing replaces it. The host also
//! limits expiry to [`HOLD_MS`] after the earliest held mark's last good read. A Rust watchdog
//! clears the marks and tick boxes if the feed stalls.
//!
//! # Holding marks steady
//!
//! The rules above judge one read. Reads shake: the cursor over a card makes it `changed`, an
//! OCR pass misses a name, a slow read arrives stale. Drawn raw, a mark blinks with every one.
//! So the host passes each frame's marks through a [`MarkHold`]. A moving card whose name
//! resolves to a planned unit gets its mark on the first fresh read. An unchanged card can
//! keep a mark through a missed name, but a change drops the old mark before OCR, even on
//! a partial reroll. A short blip in the visibility check lasts at most [`HIDDEN_MS`].

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::plan::Plan;
use crate::tabs::FlagColor;

/// Cards in the shop.
pub const SHOP_SLOTS: usize = 5;
/// How old a frame may be, from capture to matching, and still mark cards.
pub const FRESH_MS: u64 = 250;
/// How long after its frame's capture a mark may be drawn.
pub const MARK_TTL_MS: u64 = 250;
/// The read confidence a card needs to be marked.
pub const MIN_CONFIDENCE: f32 = 0.8;
/// How long [`MarkHold`] keeps a card's mark through reads that neither confirm nor contradict
/// it, from the capture of its last good read.
pub const HOLD_MS: u64 = 600;
/// How long the shop must read as hidden before its marks drop: a single hidden read can be a blip
/// in the visibility check.
const HIDDEN_MS: u64 = 50;

/// A rectangle as fractions of the game window's client area: `x` and `y` are the top-left
/// corner, `0 <= x`, `0 <= y`, `x + w <= 1`, `y + h <= 1`, `w > 0`, `h > 0`. It doesn't depend
/// on DPI or window size; the overlay, which covers the client area, scales it to pixels.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, TS)]
pub struct NormRect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

/// What the reader made of one shop card.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SlotKind {
    /// No card: bought, or the shop is empty. No candidates.
    Empty,
    /// A card, but its name didn't read as exactly one roster name (blurred, covered, a fuzzy
    /// match the reader won't trust). No candidates; never marked.
    Unknown,
    /// One unit: exactly one candidate.
    Resolved,
    /// A name several units share ("Akali"): two or more candidates, all with that
    /// `base_name`, in catalog order.
    Ambiguous,
}

/// One shop card, left to right.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ShopSlot {
    pub kind: SlotKind,
    /// Catalog unit ids, distinct; how many depends on `kind`.
    pub candidate_ids: Vec<String>,
    /// 0-1: how sure the reader is of `kind` and `candidate_ids`.
    pub confidence: f32,
    /// The card's pixels differ from the previous frame's (a reroll, a buy, an animation). The
    /// matcher leaves moving cards to the hold, which drops the previous mark before it
    /// considers a fresh name.
    pub changed: bool,
    /// The whole card, from the layout (not from the read), so it is set for every kind.
    pub rect: NormRect,
    /// The OCR text of the card's trait lines, top to bottom: `None` until the reader has read
    /// them for the card now shown (it does on a still shop). Only [`crate::collab`] reads them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub traits: Option<Vec<String>>,
    /// Two independent reads of the card's name agree (the shop reader's row and its read of the
    /// card alone). One read of a still card is cached, so it counts as one however many frames
    /// carry it: only a confirmed name counts as evidence of what this match holds
    /// ([`crate::collab`]). Marks don't wait for it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub confirmed: bool,
}

impl ShopSlot {
    /// The card reads as a champion, surely enough to mark.
    pub fn named(&self) -> bool {
        matches!(self.kind, SlotKind::Resolved | SlotKind::Ambiguous)
            && self.confidence >= MIN_CONFIDENCE
    }
}

/// One read of the shop.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ShopFrame {
    /// See the module docs.
    pub epoch: u64,
    /// See the module docs.
    pub seq: u64,
    /// When the frame was captured, Unix ms.
    pub t_ms: u64,
    /// The shop row is on screen, checked from geometry, not text: false on carousel, augment
    /// and item choices, while scouting or loading. When false the slots carry no meaning
    /// (all `unknown`) and nothing is marked.
    pub visible: bool,
    /// Left to right.
    pub slots: [ShopSlot; SHOP_SLOTS],
}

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

/// `planner_done`'s arguments: the player ticks a champion off (they have the stars they want, so
/// its marks stop for the rest of the match), or takes the tick back.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct DoneArgs {
    /// A [`buddy_set::CatalogUnit`] id.
    pub unit_id: String,
    pub done: bool,
}

/// The marks to draw now, emitted as `planner://marks`. Each one replaces the previous one
/// whole; see the module docs for the rules.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct ShopMarks {
    /// Don't draw these marks after this time, Unix ms: the frame's `t_ms + MARK_TTL_MS`.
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
/// match ([`Wanted::without`]). A plan has no star levels, so a champion stays marked until then
/// however many copies the player holds. Built per shop frame; [`ShopMatcher`] and [`MarkHold`]
/// take it in place of the plan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Wanted {
    pub plan_revision: u64,
    /// By unit id, the flags its marks fly ([`ShopMark::flags`]).
    ids: BTreeMap<String, Vec<FlagColor>>,
}

impl Wanted {
    /// Every champion in the plan.
    pub fn all(plan: &Plan, plan_revision: u64) -> Wanted {
        let ids = plan.units.iter().map(|u| (u.unit_id.clone(), Vec::new()));
        Wanted {
            plan_revision,
            ids: ids.collect(),
        }
    }

    /// Every champion in the lit plans ([`crate::PlanStore::lit`]).
    pub fn lit(plans: &[(&Plan, FlagColor)], plan_revision: u64) -> Wanted {
        if let [(plan, _)] = plans {
            return Wanted::all(plan, plan_revision);
        }
        let mut ids: BTreeMap<String, Vec<FlagColor>> = BTreeMap::new();
        for (plan, color) in plans {
            for unit in &plan.units {
                let flags = ids.entry(unit.unit_id.clone()).or_default();
                if !flags.contains(color) {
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
}

/// The marks for one frame against the lit plans, by the rules in the [module docs](self).
/// Pure: it doesn't check frame order; [`ShopMatcher`] does.
pub fn match_shop(wanted: &Wanted, frame: &ShopFrame, now_ms: u64) -> ShopMarks {
    let marks = if live(frame, now_ms) {
        frame
            .slots
            .iter()
            .enumerate()
            .filter(|(_, s)| !s.changed)
            .filter_map(|(i, s)| slot_mark(wanted, i, s))
            .collect()
    } else {
        Vec::new()
    };
    ShopMarks {
        expires_ms: frame.t_ms.saturating_add(MARK_TTL_MS),
        marks,
    }
}

/// The frame may mark cards: the shop is open and the read is fresh.
fn live(frame: &ShopFrame, now_ms: u64) -> bool {
    frame.visible && now_ms <= frame.t_ms.saturating_add(FRESH_MS)
}

/// Slot `i`'s mark when its read names a planned unit with enough confidence, whether or not
/// the card is still moving.
fn slot_mark(wanted: &Wanted, i: usize, s: &ShopSlot) -> Option<ShopMark> {
    if !s.named() {
        return None;
    }
    let planned: Vec<_> = s
        .candidate_ids
        .iter()
        .filter_map(|id| wanted.ids.get_key_value(id))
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
        index: i as u8,
        rect: s.rect,
        ambiguous: s.kind == SlotKind::Ambiguous && planned.len() < s.candidate_ids.len(),
        unit_id: (planned.len() == 1).then(|| (*first).clone()),
        flags,
    })
}

/// Turns the shop reader's frames into marks, in order: one per shop thread.
#[derive(Debug, Clone, Default)]
pub struct ShopMatcher {
    /// The newest `(epoch, seq)` accepted.
    last: Option<(u64, u64)>,
}

impl ShopMatcher {
    pub fn new() -> ShopMatcher {
        ShopMatcher::default()
    }

    /// The marks for a frame, to emit as `planner://marks`; `None` when the frame isn't newer
    /// than the last one accepted (see the [module docs](self)), and the marks shown stay.
    /// A hidden, stale or blank frame gives marks with none in them, which clear the overlay.
    pub fn accept(&mut self, wanted: &Wanted, frame: &ShopFrame, now_ms: u64) -> Option<ShopMarks> {
        let key = (frame.epoch, frame.seq);
        if self.last.is_some_and(|last| key <= last) {
            return None;
        }
        self.last = Some(key);
        Some(match_shop(wanted, frame, now_ms))
    }
}

/// Keeps marks steady across shaky reads: see [Holding marks steady](self#holding-marks-steady).
/// One per shop thread, after the [`ShopMatcher`].
#[derive(Debug, Clone, Default)]
pub struct MarkHold {
    /// Per slot: the mark, and its last good read's `t_ms`.
    held: [Option<(ShopMark, u64)>; SHOP_SLOTS],
    /// What the held marks were matched against: another plan or plan revision drops them.
    wanted: Option<Wanted>,
    /// First hidden frame in this run of hidden reads.
    hidden_since: Option<u64>,
}

impl MarkHold {
    pub fn new() -> MarkHold {
        MarkHold::default()
    }

    /// Drop just the changed slots before OCR. Send nothing if none had a mark.
    pub fn invalidate(&mut self, changed: [bool; SHOP_SLOTS], t_ms: u64) -> Option<ShopMarks> {
        let mut removed = false;
        for (held, moved) in self.held.iter_mut().zip(changed) {
            if moved {
                removed |= held.take().is_some();
            }
        }
        removed.then(|| self.snapshot(t_ms))
    }

    /// The marks to draw for `frame`, given the marks its own read supports
    /// (`fresh`, from [`ShopMatcher::accept`]).
    pub fn apply(
        &mut self,
        wanted: &Wanted,
        frame: &ShopFrame,
        fresh: ShopMarks,
        now_ms: u64,
    ) -> ShopMarks {
        if self.wanted.as_ref() != Some(wanted) {
            self.clear();
            self.wanted = Some(wanted.clone());
        }
        let closed = if frame.visible {
            self.hidden_since = None;
            false
        } else {
            let since = *self.hidden_since.get_or_insert(frame.t_ms);
            frame.t_ms.saturating_sub(since) >= HIDDEN_MS
        };
        let live = live(frame, now_ms);
        let planned = |id: &String| wanted.contains(id);
        for (i, slot) in frame.slots.iter().enumerate() {
            let held = &mut self.held[i];
            if slot.changed || closed {
                *held = None;
            }
            // A moving card whose name already reads as a planned unit is marked now: the first
            // read after a reroll, or the card under the cursor.
            let read = fresh
                .marks
                .iter()
                .find(|m| usize::from(m.index) == i)
                .cloned()
                .or_else(|| {
                    (live && slot.changed)
                        .then(|| slot_mark(wanted, i, slot))
                        .flatten()
                });
            if let Some(m) = read {
                *held = Some((m, frame.t_ms));
                continue;
            }
            let settled = frame.visible && !slot.changed;
            let contradicted = settled
                && (slot.kind == SlotKind::Empty
                    || slot.named() && !slot.candidate_ids.iter().any(planned));
            let expired = held
                .as_ref()
                .is_some_and(|(_, at)| frame.t_ms.saturating_sub(*at) > HOLD_MS);
            if contradicted || expired {
                *held = None;
            }
        }
        self.snapshot(frame.t_ms)
    }

    fn snapshot(&self, t_ms: u64) -> ShopMarks {
        let expires_ms = self
            .held
            .iter()
            .flatten()
            .map(|(_, at)| at.saturating_add(HOLD_MS))
            .fold(t_ms.saturating_add(MARK_TTL_MS), u64::min);
        ShopMarks {
            marks: self.held.iter().flatten().map(|(m, _)| m.clone()).collect(),
            expires_ms,
        }
    }

    /// Drops every held mark: the marks were turned off or cleared.
    pub fn clear(&mut self) {
        self.held = Default::default();
        self.hidden_since = None;
    }
}
