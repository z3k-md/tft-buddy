//! What the reader made of the shop, a frame at a time ([`ShopFrame`]).

use buddy_match::{SHOP_SLOTS, ShopSlot};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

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

/// One read of a slot of the shop.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SlotRead {
    /// A card's units are distinct, share its name and are in catalog order. It has none when its
    /// name didn't read as exactly one of the roster's (blurred, covered, a fuzzy match the reader
    /// won't trust): such a card is never marked.
    pub slot: ShopSlot,
    /// The card's pixels differ from the previous frame's: a reroll, a buy, an animation, the cursor.
    pub changed: bool,
    /// The whole card, from the layout (not from the read), so an empty slot has one too.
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

/// One read of the shop.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ShopFrame {
    /// One unbroken run of the capture at one client size. A restart or a resize starts a higher one.
    pub epoch: u64,
    /// Counts the frames read in the epoch, from 0. Frames are ordered by `(epoch, seq)`.
    pub seq: u64,
    /// When the frame was captured, Unix ms.
    pub t_ms: u64,
    /// The shop row is on screen, checked from geometry, not text: false on carousel, augment
    /// and item choices, while scouting or loading. When false the slots carry no meaning
    /// (all cards not known) and nothing is marked.
    pub visible: bool,
    /// Left to right.
    pub slots: [SlotRead; SHOP_SLOTS],
}
