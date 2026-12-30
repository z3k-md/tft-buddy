//! Following: which unit of a board just read is which of those held ([`Units::follow`]).
//!
//! A board read says where units stand, not which is which. So each unit read is matched to one held
//! from the read before, in passes, the surest first ([`Pairing`]): on the same spot with the same
//! stars and the same picture, or else, for one that was moved, the most alike picture anywhere. A
//! name goes with its unit's picture, never with its spot: a unit whose picture isn't the one held
//! there is another unit, with no name until it earns one. A unit gone from the board is remembered
//! for a moment ([`GONE_MS`]), as one being dragged is off every spot, and then its name goes with
//! it.
//!
//! While one is held over another, the picture under either bar is mostly of the one held, or of the
//! other. The other is known by its bar, which stays where it was, and the one held by having left its
//! own spot, when no other of its stars came or went. A picture that may be of the other isn't counted
//! as a look at the one held.
//!
//! The exception is a picture of no one in particular. Units light up as they land, star up or get
//! an item, and others stand in front of them, so a named unit keeps its name through such looks
//! while it stays on its spot, until they add up to another champion. They aren't counted as looks
//! at it either. One put down elsewhere looking so is the one that left, when no other of its stars
//! came or went meanwhile.
//!
//! Only a picture of nothing (a tooltip over the unit, or its bar still up as it leaves for a
//! fight) says nothing against the one held, and that only for a moment ([`MAX_GAP_MS`]).

use super::{ALIKE, Held, LANDS_MS, MAX_GAP_MS, Seen, Units, has_one_more, shown, stars_agree};
use crate::layout::Px;
use crate::sight::{Look, Sight};
use crate::state::{BoardRead, BoardUnit, Spot};

/// How long a unit off the board is remembered: a drag can take a while.
pub(super) const GONE_MS: u64 = 3_000;
/// How alike ([`ALIKE`]) two pictures are at least of one that hasn't moved since the board before.
/// It changes as it moves about and as things pass over it, but another unit put there is hardly ever
/// half as alike.
const STILL_ALIKE: f32 = 0.5;
/// As alike as this and one may still be the other, for all the picture says.
const MAYBE_ALIKE: f32 = 0.3;
/// How far the bar of a unit that stands still may seem to move, as a share of its width.
const BAR_STAYS: f32 = 0.05;
/// A look leaves a champion open while it's no further from them than this beyond the nearest.
const ABOUT_AS_NEAR: f32 = 0.2;

/// The units of a board being matched to those held.
struct Pairing<'a> {
    held: &'a [Held],
    units: &'a [BoardUnit],
    t_ms: u64,
    /// The board before it was only a moment ago.
    lately: bool,
    /// Whom each unit read is, by its place among those held.
    who: Vec<Option<usize>>,
    /// Those held that none read is yet.
    free: Vec<usize>,
}

impl Pairing<'_> {
    /// Those that stand still with another over them, whoever their pictures show.
    fn beneath(&mut self) {
        for (u, unit) in self.units.iter().enumerate() {
            let shared = self.units.iter().filter(|other| other.spot == unit.spot);
            if !self.lately || shared.count() < 2 {
                continue;
            }
            let stood = self.free.iter().copied().find(|&h| {
                let held = &self.held[h];
                let same = held.spot == unit.spot && stars_agree(held.star, unit.star);
                same && held.gone_ms.is_none()
                    && held.name().is_some()
                    && bar_stayed(held.bar, unit.bar)
            });
            if let Some(h) = stood {
                self.take(u, h);
            }
        }
    }

    /// Those that stand where they stood, looking the same.
    fn stayed(&mut self) {
        let lately = self.lately;
        let still = if lately { STILL_ALIKE } else { ALIKE };
        self.pair(|held, unit| {
            let stays = held.spot == unit.spot && stars_agree(held.star, unit.star);
            let likeness = match (&held.sign, shown(unit)) {
                (Some(sign), Some(look)) => Some(sign.likeness(&look.sign)).filter(|l| *l >= still),
                // Nothing to tell them apart by: the same one, unless there was time to swap them.
                _ => lately.then_some(0.0),
            };
            likeness.filter(|_| stays && held.gone_ms.is_none())
        });
    }

    /// Those held over one that stands still (`beneath`, by unit read), looking like no one that left:
    /// each is the one that did, when no other of its stars came or went.
    fn over(&mut self, beneath: &[bool]) {
        for u in 0..self.units.len() {
            let star = self.units[u].star;
            if star.is_none() || self.who[u].is_some() || self.beneath_it(u, beneath).is_none() {
                continue;
            }
            let came = (0..self.units.len())
                .filter(|&c| self.who[c].is_none() && stars_agree(self.units[c].star, star));
            let left = self.free.iter().copied();
            let mut left = left.filter(|&h| stars_agree(self.held[h].star, star));
            if let (1, Some(h), None) = (came.count(), left.next(), left.next()) {
                self.take(u, h);
            }
        }
    }

    /// The one held that stands still under unit `u`, if `u` is over one.
    fn beneath_it(&self, u: usize, beneath: &[bool]) -> Option<&Held> {
        let spot = self.units[u].spot;
        let under = (0..self.units.len()).find(|&b| beneath[b] && self.units[b].spot == spot);
        let under = under.filter(|_| !beneath[u])?;
        self.who[under].map(|h| &self.held[h])
    }

    /// Whether the picture of unit `u` may be of the one it's held over: unless it's like its own from
    /// before (`alike`), or names someone else.
    fn may_show_the_other(&self, u: usize, beneath: &[bool], alike: bool) -> bool {
        let Some(other) = self.beneath_it(u, beneath) else {
            return false;
        };
        let had_one = self.who[u].is_some_and(|h| self.held[h].sign.is_some());
        let named = shown(&self.units[u]).and_then(Look::champion);
        !(alike && had_one) && (named.is_none() || named == other.name())
    }

    /// Those that look the same, wherever they went.
    fn moved(&mut self) {
        self.pair(|held, unit| {
            let (sign, look) = (held.sign.as_ref()?, shown(unit)?);
            let likeness = sign.likeness(&look.sign);
            (stars_agree(held.star, unit.star) && likeness >= ALIKE).then_some(likeness)
        });
    }

    /// Those that look like no one where they stood. One lit up, half hidden or caught mid-move is
    /// the one that stood there until its looks say it's someone else, and so is one with a star
    /// more: copies merge where one of them stood. A fight moves no one on the board, but the bench
    /// may change behind it: there the look must leave the name open.
    fn stayed_looking_odd(&mut self) {
        let (lately, t_ms) = (self.lately, self.t_ms);
        self.pair(|held, unit| {
            let stars = stars_agree(held.star, unit.star) || has_one_more(held.star, unit.star);
            let stays = held.spot == unit.spot && stars;
            let known = lately
                || matches!(unit.spot, Spot::Hex { .. })
                || held.name().is_some_and(|name| could_be(unit, name));
            (stays && known && held.gone_ms.is_none() && held.may_look_odd(shown(unit), t_ms))
                .then_some(0.0)
        });
    }

    /// The one put down looking like no one, and the one that left its spot, when no other of their
    /// stars came or went: units don't come from nowhere. While a buy's unit is due (`landing`), one
    /// that comes may be that.
    fn moved_looking_odd(&mut self, landing: bool) {
        let first = if landing { 2 } else { 1 };
        for star in first..=3 {
            let mut came = (0..self.units.len())
                .filter(|&u| self.who[u].is_none() && self.units[u].star == Some(star));
            let mut left = self
                .free
                .iter()
                .filter(|&&h| self.held[h].star == Some(star));
            let (Some(u), None, Some(&h), None) =
                (came.next(), came.next(), left.next(), left.next())
            else {
                continue;
            };
            let (held, unit) = (&self.held[h], &self.units[u]);
            if held.may_look_odd(shown(unit), self.t_ms)
                && held.name().is_some_and(|name| could_be(unit, name))
            {
                self.take(u, h);
            }
        }
    }

    /// Pairs units read with units held, both not yet paired, the most alike first.
    fn pair(&mut self, likeness: impl Fn(&Held, &BoardUnit) -> Option<f32>) {
        let mut pairs: Vec<(f32, usize, usize)> = Vec::new();
        for (u, unit) in self.units.iter().enumerate() {
            if self.who[u].is_some() {
                continue;
            }
            for &h in &self.free {
                let held = &self.held[h];
                if !held.isnt(unit) {
                    pairs.extend(likeness(held, unit).map(|l| (l, u, h)));
                }
            }
        }
        pairs.sort_by(|a, b| b.0.total_cmp(&a.0));
        for (_, u, h) in pairs {
            if self.who[u].is_none() && self.free.contains(&h) {
                self.take(u, h);
            }
        }
    }

    /// Unit `u` read is the one held at `h`.
    fn take(&mut self, u: usize, h: usize) {
        self.who[u] = Some(h);
        self.free.retain(|&f| f != h);
    }

    /// Whether a unit that came may be one that left, put down looking different.
    fn may_have_moved(&self, unit: &BoardUnit) -> bool {
        self.free.iter().map(|&h| &self.held[h]).any(|h| {
            let signs = h.sign.as_ref().zip(shown(unit));
            stars_agree(h.star, unit.star)
                && signs.is_none_or(|(s, l)| s.likeness(&l.sign) >= MAYBE_ALIKE)
        })
    }
}

impl Units {
    /// Matches a board's units to those held, and holds the new ones too. Returns the place among
    /// those held of each, in the board's order.
    pub(super) fn follow(&mut self, board: &BoardRead) -> Vec<usize> {
        let (t_ms, units) = (board.t_ms, &board.units);
        self.held
            .retain(|h| h.gone_ms.is_none_or(|t| t_ms.saturating_sub(t) < GONE_MS));
        let mut pairing = Pairing {
            held: &self.held,
            units,
            t_ms,
            lately: self
                .board_ms
                .is_some_and(|b| t_ms.saturating_sub(b) <= MAX_GAP_MS),
            who: vec![None; units.len()],
            free: (0..self.held.len()).collect(),
        };
        pairing.beneath();
        let beneath: Vec<bool> = pairing.who.iter().map(Option::is_some).collect();
        pairing.stayed();
        pairing.moved();
        let alike: Vec<bool> = pairing.who.iter().map(Option::is_some).collect();
        pairing.over(&beneath);
        let hidden: Vec<bool> = (0..units.len())
            .map(|u| pairing.may_show_the_other(u, &beneath, alike[u]))
            .collect();
        pairing.stayed_looking_odd();
        if pairing.lately {
            pairing.moved_looking_odd(self.buys.iter().any(|d| t_ms <= d.buy.t_ms + LANDS_MS));
        }

        let came = |u: usize| pairing.who[u].is_none();
        let alone = (0..units.len()).filter(|&u| came(u)).count() == 1;
        let new: Vec<Held> = (0..units.len())
            .filter(|&u| came(u))
            .zip(self.met + 1..)
            .map(|(at, id)| Held {
                id,
                at,
                spot: units[at].spot,
                bar: units[at].bar,
                star: units[at].star,
                sign: None,
                bought: self.starred_up(&units[at], &pairing.free),
                seen: Seen {
                    settled_in: !pairing.lately,
                    ..Seen::default()
                },
                odd: Seen::default(),
                behind: false,
                fitted: None,
                left: None,
                since_ms: t_ms,
                before_ms: self.board_ms,
                there_ms: t_ms,
                alone,
                moved: pairing.may_have_moved(&units[at]),
                gone_ms: None,
                looked: 0,
                logged: false,
            })
            .collect();
        let Pairing { who, free, .. } = pairing;
        self.met += new.len() as u32;
        let mut places = self.held.len()..;
        self.held.extend(new);

        for h in free {
            // Under a panel it may well be there still.
            let gone = self.held[h].gone_ms.get_or_insert(t_ms);
            if board.covered {
                *gone = t_ms;
            }
        }
        let who = who.into_iter().zip(alike).enumerate();
        who.filter_map(|(u, (who, alike))| {
            let h = who.or_else(|| places.next())?;
            if beneath[u] {
                (self.held[h].at, self.held[h].there_ms) = (u, t_ms);
                return Some(h);
            }
            let odd = who.is_some() && !alike;
            let look = shown(&units[u]).filter(|_| !hidden[u]);
            self.held[h].stands(u, &units[u], look, odd, t_ms, self.board_ms);
            Some(h)
        })
        .collect()
    }
}

impl Held {
    /// It's the unit `at` this place on a board. `odd`: the look at it isn't like it.
    fn stands(
        &mut self,
        at: usize,
        unit: &BoardUnit,
        look: Option<&Look>,
        odd: bool,
        t_ms: u64,
        before_ms: Option<u64>,
    ) {
        self.at = at;
        (self.spot, self.bar) = (unit.spot, unit.bar);
        if has_one_more(self.star, unit.star) {
            (self.since_ms, self.before_ms) = (t_ms, before_ms);
        }
        self.star = unit.star.or(self.star);
        self.gone_ms = None;
        self.there_ms = t_ms;
        match look {
            Some(look) if odd => self.odd.add(look, t_ms),
            Some(look) => self.look(look, t_ms),
            None => {}
        }
    }

    /// Whether a look names someone other than its pictures so far do. However alike two units look
    /// as one is dropped on the other, the many looks at the first mustn't outvote the second's.
    fn isnt(&self, unit: &BoardUnit) -> bool {
        let named = shown(unit).and_then(Look::champion);
        named.zip(self.pictured()).is_some_and(|(a, b)| a != b)
    }

    /// Whether a look that isn't like it may still be one at it: it has a name, and neither that
    /// look nor the ones like it just before give another.
    fn may_look_odd(&self, look: Option<&Look>, t_ms: u64) -> bool {
        let same = |id: Option<&str>| id.is_none() || id == self.name();
        self.name().is_some()
            && look.is_none_or(|look| {
                let mut odd = self.odd.clone();
                odd.add(look, t_ms);
                same(look.champion()) && same(odd.name())
            })
    }
}

fn bar_stayed(was: Px, is: Px) -> bool {
    let moved = was.x.abs_diff(is.x).max(was.y.abs_diff(is.y));
    moved as f32 <= BAR_STAYS * is.w as f32
}

/// Whether a look at the unit leaves `name` open: it names no one else, and is about as near to that
/// one as to any.
fn could_be(unit: &BoardUnit, name: &str) -> bool {
    let Some(look) = shown(unit) else { return true };
    if let Some(named) = look.champion() {
        return named == name;
    }
    let near: Vec<f32> = look.near.iter().map(|&n| f32::from(n) / 127.0).collect();
    let mut like: Vec<(&str, f32)> = Sight::shared().champions(&near).collect();
    like.sort_by(|a, b| b.1.total_cmp(&a.1));
    let best = like.first().map_or(0.0, |l| l.1);
    like.iter()
        .any(|&(id, n)| id == name && n >= best - ABOUT_AS_NEAR)
}
