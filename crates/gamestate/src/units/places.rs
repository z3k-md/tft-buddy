//! Where each unit is said to stand ([`Units::settle_places`], [`Units::told`]).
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
use super::{Held, MAX_GAP_MS, Units};
use crate::state::{BoardRead, BoardUnit, Spot};

/// How long after one is let go its bar may hide that of the one it changes places with, ms.
const PARTING_MS: u64 = 400;

impl Units {
    /// Works out who is in the hand, and where the rest are put down. `who` is which of those held each
    /// unit of the board is, and `lifted` whether it's seen to be over another.
    pub(super) fn settle_places(&mut self, board: &BoardRead, who: &[usize], lifted: &[bool]) {
        let t_ms = board.t_ms;
        let lately = self
            .board_ms
            .is_some_and(|b| t_ms.saturating_sub(b) <= MAX_GAP_MS);
        if !lately {
            for held in &mut self.held {
                (held.told, held.in_hand) = (None, false);
            }
        }
        let had = self.held.iter().position(|h| h.in_hand);
        let has = if board.dragging {
            let outlined = board.in_hand.and_then(|u| who.get(u).copied());
            self.whose_hand(had, lately, t_ms, who, lifted).or(outlined)
        } else {
            None
        };
        for (h, held) in self.held.iter_mut().enumerate() {
            held.in_hand = has == Some(h);
        }
        self.cover(board, who);
        // Of two bars over one spot the lower is that of the one that stands there, unless either may
        // be the one in the hand.
        let either = |h: usize| board.dragging && has.is_none() && self.held[h].told.is_none();
        let down = who.iter().copied().filter(|&h| Some(h) != has);
        let mut down: Vec<usize> = down
            .filter(|&h| !(either(h) && self.shares_its_spot(h, who)))
            .collect();
        down.sort_by_key(|&h| Reverse(self.held[h].bar.y));
        for h in down {
            let held = &self.held[h];
            let let_go = had == Some(h);
            if held.moved_ms == t_ms || held.told.is_none() || let_go {
                self.put_down(h, who);
            }
        }
    }

    /// Which of those held is in the hand, `had` being the one that last was: the only one whose bar
    /// has moved, or else the one it was, or the one over another that was there before. `None` while
    /// that isn't sure: of two never seen apart, neither has moved yet.
    fn whose_hand(
        &self,
        had: Option<usize>,
        lately: bool,
        t_ms: u64,
        who: &[usize],
        lifted: &[bool],
    ) -> Option<usize> {
        let over = who.iter().zip(lifted).find(|(_, lifted)| **lifted);
        if let Some((&h, _)) = over {
            return Some(h);
        }
        let moved = |h: &usize| {
            let held = &self.held[*h];
            lately && held.moved_ms == t_ms && (held.told.is_some() || held.since_ms < t_ms)
        };
        let moving: Vec<usize> = who.iter().copied().filter(moved).collect();
        if let [h] = moving[..] {
            return Some(h);
        }
        if moving.is_empty() && had.is_some() {
            return had;
        }
        let stands = |h: usize| self.held[h].told == Some(self.held[h].spot);
        let over = who.iter().copied();
        let mut over = over.filter(|&h| !stands(h) && self.shares_its_spot(h, who));
        over.next().filter(|_| over.next().is_none())
    }

    /// Whether the bar of another is over the same spot as that of the one held at `h`.
    fn shares_its_spot(&self, h: usize, who: &[usize]) -> bool {
        let same = |&o: &usize| o != h && self.held[o].spot == self.held[h].spot;
        who.iter().any(same)
    }

    /// The one held at `h` stands where its bar is. One that stood there has changed places with it.
    fn put_down(&mut self, h: usize, who: &[usize]) {
        let (spot, from) = (self.held[h].spot, self.held[h].told);
        if from == Some(spot) {
            return;
        }
        let there = (0..self.held.len()).find(|&o| o != h && self.held[o].told == Some(spot));
        if let Some(o) = there {
            let other = &self.held[o];
            let stays = other.in_hand || other.covered || (who.contains(&o) && other.spot == spot);
            if stays && from.is_none() {
                return;
            }
            self.held[o].told = from.filter(|_| stays);
        }
        self.held[h].told = Some(spot);
    }

    /// Marks those whose bar isn't seen because that of one in the hand, or just let go, lies over it.
    fn cover(&mut self, board: &BoardRead, who: &[usize]) {
        let t_ms = board.t_ms;
        let lately_up = |held: &Held| {
            held.in_hand || held.told.is_some() && t_ms.saturating_sub(held.moved_ms) <= PARTING_MS
        };
        let over: Vec<_> = who
            .iter()
            .filter(|h| lately_up(&self.held[**h]))
            .map(|&h| self.held[h].bar)
            .collect();
        for (h, held) in self.held.iter_mut().enumerate() {
            let stood = held.gone_ms.is_none_or(|t| t == t_ms) && !held.in_hand;
            held.covered = stood
                && !who.contains(&h)
                && held.told.is_some()
                && over.iter().any(|&bar| hides(bar, held.bar));
            if held.covered {
                (held.gone_ms, held.there_ms) = (None, t_ms);
            }
        }
    }

    /// The units of a board as they stand, one to a spot: those of `board` in its order, then those out
    /// of sight. Notes each one's place among them.
    pub(super) fn told(&mut self, board: &BoardRead, who: &[usize]) -> Vec<BoardUnit> {
        for held in &mut self.held {
            held.at = None;
        }
        let seen = who.iter().copied().zip(board.units.iter().map(Some));
        let unseen = (0..self.held.len())
            .filter(|h| !who.contains(h))
            .filter(|&h| self.held[h].covered || self.held[h].in_hand);
        let all: Vec<(usize, Option<&BoardUnit>)> = seen.chain(unseen.map(|h| (h, None))).collect();
        let mut told = Vec::with_capacity(all.len());
        for (h, unit) in all {
            let held = &mut self.held[h];
            let Some(spot) = held.told else {
                continue;
            };
            held.at = Some(told.len());
            told.push(BoardUnit {
                place: spot.place(),
                spot,
                star: unit.and_then(|u| u.star).or(held.star),
                unit_id: None,
                look: unit.and_then(|u| u.look.clone()),
                bar: held.bar,
                body: held.body,
            });
        }
        told
    }
}

impl Held {
    /// Where it stands, as far as the game is concerned.
    pub(super) fn stands_on(&self) -> Spot {
        self.told.unwrap_or(self.spot)
    }
}
