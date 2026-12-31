//! How long the shop has been away ([`ShopAway`]): off the screen, not merely unread. One that is
//! bought out, or whose names don't read, is still there.

use crate::shop::{ShopFrame, ShopSlot};

/// The most one gap between reads adds to the time away: a longer one is the capture stopped (the
/// game minimized), not the shop hidden. Unless the shop was away on both sides of it: minimized
/// from the lobby or the load and back to it, the whole gap was away.
const MAX_READ_GAP_MS: u64 = 5_000;
/// A shorter glimpse of a shop without a champion may be the dark bottom of a lobby or loading
/// screen passing for it.
const STEADY_MS: u64 = 100;
/// How far a frame's shop may sit from the last real one and still count as it, as a share of
/// the client area: a pixel or two of read noise, not a different HUD offset.
const SPOT_TOLERANCE: f32 = 0.002;

/// Follows the shop from read to read, in captured time.
#[derive(Debug, Default)]
pub(crate) struct ShopAway {
    /// Since a read last showed the shop, ms; `None` before a match's first.
    away_ms: Option<u64>,
    /// The last read's capture time, Unix ms.
    last_read_ms: Option<u64>,
    /// The last read showed the shop.
    shown: bool,
    /// The cards' top-left corner when a champion was last read in the shop.
    spot: Option<(f32, f32)>,
    /// First consecutive sighting of the shop at `spot`.
    steady_since: Option<u64>,
}

impl ShopAway {
    /// The shop was on screen a moment ago, whether or not a read said so.
    pub fn just_shown() -> ShopAway {
        ShopAway {
            away_ms: Some(0),
            ..ShopAway::default()
        }
    }

    /// The last read showed the shop.
    pub fn shown(&self) -> bool {
        self.shown
    }

    /// Takes a read. Returns how long the shop has been away, ms: until this read, when it's back.
    pub fn read(&mut self, frame: &ShopFrame) -> u64 {
        let shown = self.shows_shop(frame);
        let was_shown = std::mem::replace(&mut self.shown, shown);
        let last = self.last_read_ms.replace(frame.t_ms).unwrap_or(frame.t_ms);
        let gap = match frame.t_ms.saturating_sub(last) {
            _ if shown && was_shown => 0,
            gap if shown || was_shown => gap.min(MAX_READ_GAP_MS),
            gap => gap,
        };
        let away = self.away_ms.map(|away| away + gap);
        self.away_ms = if shown { Some(0) } else { away };
        away.unwrap_or(0)
    }

    /// The match is over: the next shop is another's first, however long it takes to come.
    pub fn next_match(&mut self) {
        self.away_ms = None;
        self.shown = false;
    }

    /// The frame shows the shop: a read of a champion's card, or a few reads in a row of a shop
    /// where the last one with a champion was (bought out, or its names unread). The visibility
    /// check alone isn't enough: before the first shop (1-1) and in the lobby, the dark bottom of
    /// the screen can pass it now and then.
    fn shows_shop(&mut self, frame: &ShopFrame) -> bool {
        if !frame.visible {
            self.steady_since = None;
            return false;
        }
        let corner = corner(frame);
        if frame.slots.iter().any(ShopSlot::named) {
            self.spot = Some(corner);
            self.steady_since.get_or_insert(frame.t_ms);
            return true;
        }
        if !self.spot.is_some_and(|spot| near(spot, corner)) {
            self.steady_since = None;
            return false;
        }
        let since = *self.steady_since.get_or_insert(frame.t_ms);
        frame.t_ms.saturating_sub(since) >= STEADY_MS
    }
}

/// Two shops sit in the same place, within [`SPOT_TOLERANCE`].
fn near(a: (f32, f32), b: (f32, f32)) -> bool {
    (a.0 - b.0).abs() <= SPOT_TOLERANCE && (a.1 - b.1).abs() <= SPOT_TOLERANCE
}

/// The top-left corner of a frame's five cards.
fn corner(frame: &ShopFrame) -> (f32, f32) {
    let rects = frame.slots.iter().map(|s| s.rect);
    rects.fold((1.0, 1.0), |(x, y), r| (r.x.min(x), r.y.min(y)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shop::{NormRect, SlotKind};

    #[test]
    fn a_fast_glimpse_of_an_unread_shop_is_still_a_blip() {
        let read = |t_ms, visible, ids: &[&str]| ShopFrame {
            epoch: 1,
            seq: 0,
            t_ms,
            visible,
            slots: std::array::from_fn(|_| ShopSlot {
                kind: if ids.is_empty() {
                    SlotKind::Unknown
                } else {
                    SlotKind::Resolved
                },
                candidate_ids: ids.iter().map(|id| id.to_string()).collect(),
                changed: false,
                rect: NormRect {
                    x: 0.25,
                    y: 0.86,
                    w: 0.09,
                    h: 0.12,
                },
                traits: None,
                confirmed: false,
            }),
        };
        let mut shop = ShopAway::default();
        shop.read(&read(0, true, &["DA_Jinx19"]));
        assert!(shop.shown());
        shop.read(&read(50, false, &[]));
        assert!(!shop.shown());
        for t in [100, 117, 134, 199, 200] {
            shop.read(&read(t, true, &[]));
            assert_eq!(shop.shown(), t >= 200, "{t}");
        }
    }
}
