//! Where each unit is said to stand ([`Units::settle_places`], [`Units::as_they_stand`]).
//!
//! A unit in the player's hand is still where it was picked up, for the game too, until it's let go.
//! So it's said to stand there however far it's carried, and one it's held over stays the one on its
//! spot. No spot ever has two.
//!
//! The board says whether there is one in the hand ([`BoardRead::dragging`]), and the health bars say
//! which: that of a unit that stands doesn't move by a pixel. Once it's let go it stands where it is,
//! and one that stood there stands where the other came from, though the game takes a moment to show
//! it there.

use std::cmp::Reverse;

use super::follow::hides;
use super::{MAX_GAP_MS, Tracked, TrackedAt, Units, only};
use crate::state::{BoardRead, BoardUnit, Spot};

/// How long after one is let go its bar may hide that of the one it changes places with, ms.
const PARTING_MS: u64 = 400;

impl Units {
    /// Works out who is in the hand, and where the rest are put down. `who` is which of those tracked each
    /// unit of the board is, and `lifted` the one that's seen to be over another, if one is.
    pub(super) fn settle_places(
        &mut self,
        board: &BoardRead,
        who: &[TrackedAt],
        lifted: Option<TrackedAt>,
    ) {
        let t_ms = board.t_ms;
        if !self.read_within(MAX_GAP_MS, t_ms) {
            self.tracked.iter_mut().for_each(|t| t.home = None);
            self.in_hand = None;
        }
        let had = self.in_hand();
        let has = if board.dragging {
            lifted
                .or_else(|| self.moved_by_hand(had, t_ms, who))
                .or_else(|| who.get(board.in_hand?).copied())
        } else {
            None
        };
        self.in_hand = has.map(|h| self.tracked[h].id);
        self.cover(board, who);
        // Of two bars over one spot the lower is that of the one that stands there, unless either may
        // be the one in the hand.
        let either =
            |h: TrackedAt| board.dragging && has.is_none() && self.tracked[h].home.is_none();
        let is_down =
            |&h: &TrackedAt| Some(h) != has && !(either(h) && self.shares_its_spot(h, who));
        let mut down: Vec<TrackedAt> = who.iter().copied().filter(is_down).collect();
        down.sort_by_key(|&h| Reverse(self.tracked[h].bar.y));
        for h in down {
            let tracked = &self.tracked[h];
            if tracked.moved_ms == t_ms || tracked.home.is_none() || had == Some(h) {
                self.put_down(h, who);
            }
        }
    }

    /// Which of those tracked is in the hand, `had` being the one that last was: the only one whose bar
    /// has moved, or else the one it was, or the one over another that was there before. `None` while
    /// that isn't sure: of two never seen apart, neither has moved yet.
    fn moved_by_hand(
        &self,
        had: Option<TrackedAt>,
        t_ms: u64,
        who: &[TrackedAt],
    ) -> Option<TrackedAt> {
        let lately = self.read_within(MAX_GAP_MS, t_ms);
        let moved = |h: &TrackedAt| {
            let tracked = &self.tracked[*h];
            lately
                && tracked.moved_ms == t_ms
                && (tracked.home.is_some() || tracked.came.t_ms < t_ms)
        };
        let moving: Vec<TrackedAt> = who.iter().copied().filter(moved).collect();
        if let [h] = moving[..] {
            return Some(h);
        }
        if moving.is_empty() && had.is_some() {
            return had;
        }
        let stands = |h: TrackedAt| self.tracked[h].home == Some(self.tracked[h].spot);
        let over = who.iter().copied();
        only(over.filter(|&h| !stands(h) && self.shares_its_spot(h, who)))
    }

    /// Whether the bar of another is over the same spot as that of the one tracked at `h`.
    fn shares_its_spot(&self, h: TrackedAt, who: &[TrackedAt]) -> bool {
        let same = |&o: &TrackedAt| o != h && self.tracked[o].spot == self.tracked[h].spot;
        who.iter().any(same)
    }

    /// The one tracked at `h` stands where its bar is. One that stood there has changed places with it.
    fn put_down(&mut self, h: TrackedAt, who: &[TrackedAt]) {
        let (spot, from) = (self.tracked[h].spot, self.tracked[h].home);
        if from == Some(spot) {
            return;
        }
        let mut all = self.all_tracked();
        let there = all.find(|&o| o != h && self.tracked[o].home == Some(spot));
        if let Some(o) = there {
            let other = &self.tracked[o];
            let stays = self.in_hand() == Some(o)
                || other.covered
                || (who.contains(&o) && other.spot == spot);
            if stays && from.is_none() {
                return;
            }
            self.tracked[o].home = from.filter(|_| stays);
        }
        self.tracked[h].home = Some(spot);
    }

    /// Marks those whose bar isn't seen because that of one in the hand, or just let go, lies over it.
    fn cover(&mut self, board: &BoardRead, who: &[TrackedAt]) {
        let (t_ms, in_hand) = (board.t_ms, self.in_hand());
        let lately_up = |h: TrackedAt| {
            let tracked = &self.tracked[h];
            in_hand == Some(h)
                || tracked.home.is_some() && t_ms.saturating_sub(tracked.moved_ms) <= PARTING_MS
        };
        let over: Vec<_> = who
            .iter()
            .filter(|&&h| lately_up(h))
            .map(|&h| self.tracked[h].bar)
            .collect();
        for h in self.all_tracked() {
            let tracked = &mut self.tracked[h];
            let stood = tracked.gone_ms.is_none_or(|t| t == t_ms) && in_hand != Some(h);
            tracked.covered = stood
                && !who.contains(&h)
                && tracked.home.is_some()
                && over.iter().any(|&bar| hides(bar, tracked.bar));
            if tracked.covered {
                tracked.is_there(t_ms);
            }
        }
    }

    /// The units of a board as they stand, one to a spot: those of `board` in its order, then those out
    /// of sight. Notes each one's place among them.
    pub(super) fn as_they_stand(&mut self, board: &BoardRead, who: &[TrackedAt]) -> Vec<BoardUnit> {
        let in_hand = self.in_hand();
        let mut standing = Vec::with_capacity(self.tracked.len());
        let seen = who.iter().copied().zip(board.units.iter().map(Some));
        let unseen = self.all_tracked().filter(|h| !who.contains(h));
        for (h, unit) in seen.chain(unseen.map(|h| (h, None))) {
            let tracked = &mut self.tracked[h];
            let there = unit.is_some() || tracked.covered || in_hand == Some(h);
            let Some(spot) = tracked.home.filter(|_| there) else {
                tracked.at = None;
                continue;
            };
            tracked.at = Some(standing.len());
            standing.push(BoardUnit {
                spot,
                star: unit.and_then(|u| u.star).or(tracked.star),
                unit_id: None,
                size: tracked.size,
                look: unit.and_then(|u| u.look.clone()),
                bar: tracked.bar,
                body: tracked.body,
            });
        }
        standing
    }
}

impl Tracked {
    /// Where it stands, as far as the game is concerned.
    pub(super) fn stands_on(&self) -> Spot {
        self.home.unwrap_or(self.spot)
    }
}
