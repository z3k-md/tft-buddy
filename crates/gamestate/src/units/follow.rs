//! Following: which unit of a board just read is which of those held ([`Units::follow`]).
//!
//! A board read says where units stand, not which is which. So each unit read is matched to one held
//! from the read before, in passes, the surest first ([`Pairing`]). One whose health bar hasn't moved is
//! who it was, whatever its picture shows by now: light, a panel or another unit may be over it. Only
//! looks at someone else that go on for as long as the name took to earn say it's another. For the
//! rest the picture says who it is: the most alike one, on the same spot or anywhere. A name goes with
//! its unit's picture, never with its spot: a unit whose picture isn't the one held there is another
//! unit, with no name until it earns one. A unit gone from the board is remembered for a moment
//! ([`GONE_MS`]), and then its name goes with it.
//!
//! While one is held over another, the picture under either bar is mostly of the one held, or of the
//! other. The one held is known by its bar too, the only one that moves, or else by having left its
//! own spot, when no other of its stars came or went. A picture that may be of the other isn't counted
//! as a look at the one held. Where each is then said to stand is up to [`super::places`].
//!
//! Units light up as they land, star up or get an item, and others stand in front of them, so a named
//! unit whose bar did move a little also keeps its name through looks at no one in particular while
//! it stays on its spot, until they add up to another champion. They aren't counted as looks at it
//! either. One put down elsewhere looking so is the one that left, when no other of its stars came or
//! went meanwhile.
//!
//! Only a picture of nothing (a tooltip over the unit, or its bar still up as it leaves for a
//! fight) says nothing against the one held, and that only for a moment ([`MAX_GAP_MS`]).

use super::{
    ALIKE, Held, LANDS_MS, MAX_GAP_MS, STILL_PX, Seen, Units, has_one_more, shown, stars_agree,
};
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

/// The width of a health bar, reference units.
const BAR_WIDTH: f32 = 116.0;
/// A bar further than this from another's place is another's.
const ELSEWHERE_PX: f32 = 3.0;
/// The furthest that a bar still hides much of one under it, across and down.
const HIDES_PX: (f32, f32) = (75.0, 11.0);
/// Boards no further apart than this show a hand's every move, ms.
const CLOSE_MS: u64 = 400;
/// The furthest a hand carries a unit between two boards [`CLOSE_MS`] apart.
const CARRIED_PX: f32 = 400.0;
/// Looks that all say someone else, one after the other, give a unit that hasn't moved another name
/// once there are as many as gave it the one it has: at least the first of these, and never more than
/// the second. Each is a second's worth.
const OUTWEIGH: (f32, f32) = (1.0, 3.0);
/// A name that this many looks gave is well earned: one that's nearer to another champion is no look
/// at the unit, but at what's over it.
const WELL_EARNED: f32 = 3.0;

/// The units of a board being matched to those held.
struct Pairing<'a> {
    held: &'a [Held],
    units: &'a [BoardUnit],
    t_ms: u64,
    /// The board before it was only a moment ago.
    lately: bool,
    /// It was so short ago that a hand can't have done much.
    close: bool,
    /// Whom each unit read is, by its place among those held.
    who: Vec<Option<usize>>,
    /// Whether each hangs over another whose own bar it hides.
    lifted: Vec<bool>,
    /// Those held that none read is yet.
    free: Vec<usize>,
}

impl Pairing<'_> {
    /// Those whose bar hasn't moved, whatever their pictures show: a unit doesn't become another where
    /// it stands, and a look at someone else is one at what's over it. Only looks that go on for as long
    /// as the name took to earn say it's another after all ([`Held::outweighed`]). After a gap a single
    /// one does. Not one that another was just put down on: that one's bar may be at the same place.
    fn standing(&mut self) {
        for (u, unit) in self.units.iter().enumerate() {
            let is_it = |&h: &usize| {
                let held = &self.held[h];
                let stars = stars_agree(held.star, unit.star) || has_one_more(held.star, unit.star);
                let still = bar_off(held.bar, unit.bar).is_some_and(|off| off <= STILL_PX);
                let its_own = held.told.is_none_or(|told| told == held.spot);
                held.spot == unit.spot
                    && its_own
                    && stars
                    && still
                    && if self.lately {
                        !held.outweighed(unit, self.t_ms)
                    } else {
                        held.gone_ms.is_none() && held.name().is_some() && !held.isnt(unit)
                    }
            };
            let there = self.free.iter().copied().filter(is_it);
            if let Some(h) = there.min_by_key(|&h| self.held[h].gone_ms.is_some()) {
                self.take(u, h);
            }
        }
    }

    /// Whether the one held at `h` was on the last board and isn't where it was.
    fn has_left(&self, h: usize) -> bool {
        let held = &self.held[h];
        held.gone_ms.is_none() && (held.in_hand || !self.units.iter().any(|u| u.spot == held.spot))
    }

    /// The one in the hand, when a single bar has moved: there's only one hand. What it looks like in
    /// mid-air says little.
    fn carried(&mut self) {
        let mut moved = (0..self.units.len()).filter(|&u| self.who[u].is_none());
        let mut carried = self
            .free
            .iter()
            .copied()
            .filter(|&h| self.held[h].in_hand && self.held[h].gone_ms.is_none());
        let (true, Some(u), None, Some(h), None) = (
            self.close,
            moved.next(),
            moved.next(),
            carried.next(),
            carried.next(),
        ) else {
            return;
        };
        let (held, unit) = (&self.held[h], &self.units[u]);
        let near = bar_off(held.bar, unit.bar).is_some_and(|off| off <= CARRIED_PX);
        if near && stars_agree(held.star, unit.star) {
            self.take(u, h);
        }
    }

    /// The one held over another so that only its own bar is seen, a little off the other's place: the
    /// only one of its stars that has left its spot. Not on the bench, where one that's sold or starred
    /// up leaves its spot too, nor when the look names someone else.
    fn over_a_hidden_one(&mut self) {
        if !self.lately {
            return;
        }
        for (u, unit) in self.units.iter().enumerate() {
            let alone = self.units.iter().filter(|o| o.spot == unit.spot).count() == 1;
            let fielded = matches!(unit.spot, Spot::Hex { .. });
            if self.who[u].is_some() || !alone || !fielded || unit.star.is_none() {
                continue;
            }
            let hidden = self.free.iter().copied().find(|&h| {
                let held = &self.held[h];
                let stood = held.spot == unit.spot && held.gone_ms.is_none() && !held.in_hand;
                stood && held.name().is_some() && hides(unit.bar, held.bar)
            });
            let Some(hidden) = hidden else { continue };
            let left = self.free.iter().copied();
            let mut left =
                left.filter(|&h| h != hidden && self.held[h].star == unit.star && self.has_left(h));
            if let (Some(h), None) = (left.next(), left.next()) {
                let named = shown(unit).and_then(Look::champion);
                let name = self.held[h].name();
                if named.is_none() || name.is_none() || named == name {
                    self.lifted[u] = true;
                    self.take(u, h);
                }
            }
        }
    }

    /// Those that stand still with another over them, whoever their pictures show.
    fn beneath(&mut self) {
        for (u, unit) in self.units.iter().enumerate() {
            let shared = self.units.iter().filter(|other| other.spot == unit.spot);
            if self.who[u].is_some() || !self.lately || shared.count() < 2 {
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
    /// those held of each, in the board's order, and whether it's held over another whose bar it hides.
    pub(super) fn follow(&mut self, board: &BoardRead) -> (Vec<usize>, Vec<bool>) {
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
            close: self
                .board_ms
                .is_some_and(|b| t_ms.saturating_sub(b) <= CLOSE_MS),
            who: vec![None; units.len()],
            lifted: vec![false; units.len()],
            free: (0..self.held.len()).collect(),
        };
        pairing.standing();
        // Of two bars over one spot, the picture under either may be of the other.
        let alone = |unit: &BoardUnit| units.iter().filter(|o| o.spot == unit.spot).count() == 1;
        let standing: Vec<bool> = (0..units.len())
            .map(|u| pairing.who[u].is_some() && alone(&units[u]))
            .collect();
        pairing.beneath();
        let beneath: Vec<bool> = (0..units.len())
            .map(|u| pairing.who[u].is_some() && !standing[u])
            .collect();
        pairing.carried();
        pairing.over_a_hidden_one();
        let by_place: Vec<bool> = pairing.who.iter().map(Option::is_some).collect();
        pairing.stayed();
        pairing.moved();
        let alike: Vec<bool> = (0..units.len())
            .map(|u| {
                pairing.who[u].is_some_and(|h| !by_place[u] || self.held[h].looks_like(&units[u]))
            })
            .collect();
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
                at: Some(at),
                spot: units[at].spot,
                told: None,
                bar: units[at].bar,
                body: units[at].body,
                moved_ms: t_ms,
                in_hand: false,
                covered: false,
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
        let Pairing {
            who, free, lifted, ..
        } = pairing;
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
        let who = who.filter_map(|(u, (who, alike))| {
            let h = who.or_else(|| places.next())?;
            if beneath[u] {
                self.held[h].there_ms = t_ms;
                return Some(h);
            }
            let look = shown(&units[u]).filter(|_| !hidden[u]);
            let odd = match look.filter(|_| standing[u]) {
                Some(look) => self.held[h].is_odd(look, alike),
                None => who.is_some() && !alike,
            };
            self.held[h].stands(&units[u], look, odd, t_ms, self.board_ms);
            Some(h)
        });
        (who.collect(), lifted)
    }
}

impl Held {
    /// It's this unit of a board. `odd`: the look at it isn't like it.
    fn stands(
        &mut self,
        unit: &BoardUnit,
        look: Option<&Look>,
        odd: bool,
        t_ms: u64,
        before_ms: Option<u64>,
    ) {
        if bar_off(self.bar, unit.bar).is_some_and(|off| off > STILL_PX) {
            self.moved_ms = t_ms;
        } else if self.told == Some(self.spot) {
            // Where the bench's slots are may only just have been learned.
            self.told = Some(unit.spot);
        }
        (self.spot, self.bar, self.body) = (unit.spot, unit.bar, unit.body);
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

    /// Whether the look at a unit is one at it: like it, and naming no one else.
    fn looks_like(&self, unit: &BoardUnit) -> bool {
        let signs = self.sign.as_ref().zip(shown(unit));
        signs.is_none_or(|(sign, look)| sign.likeness(&look.sign) >= STILL_ALIKE)
            && !self.isnt(unit)
    }

    /// Whether a look at one that hasn't moved is one at something over it: nearest to someone else
    /// than its name, and unlike it or against a name well earned.
    fn is_odd(&self, look: &Look, alike: bool) -> bool {
        let like = Sight::shared()
            .champions(&near(look))
            .max_by(|a, b| a.1.total_cmp(&b.1));
        let another = |name| like.is_some_and(|(id, _)| id != name);
        self.name().is_some_and(another) && (!alike || self.seen.looks >= WELL_EARNED)
    }

    /// Whether the looks that weren't like it, this one with them, outweigh those that gave its name.
    fn outweighed(&self, unit: &BoardUnit, t_ms: u64) -> bool {
        let Some(look) = shown(unit) else {
            return false;
        };
        let mut odd = self.odd.clone();
        odd.add(look, t_ms);
        odd.name().is_some_and(|id| self.name() != Some(id))
            && odd.looks >= self.seen.looks.clamp(OUTWEIGH.0, OUTWEIGH.1)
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

/// How far a bar is from where it was, reference units. `None` for units made up without one.
pub(super) fn bar_off(was: Px, is: Px) -> Option<f32> {
    let moved = was.x.abs_diff(is.x).max(was.y.abs_diff(is.y));
    (was.w > 0 && is.w > 0).then_some(moved as f32 * BAR_WIDTH / is.w as f32)
}

/// Whether a bar lies over the place of another and hides much of it.
pub(super) fn hides(over: Px, under: Px) -> bool {
    let reference = |px: u32| px as f32 * BAR_WIDTH / over.w as f32;
    bar_off(under, over).is_some_and(|off| off > ELSEWHERE_PX)
        && reference(over.x.abs_diff(under.x)) <= HIDES_PX.0
        && reference(over.y.abs_diff(under.y)) <= HIDES_PX.1
}

/// How near a look is to each direction sight knows.
fn near(look: &Look) -> Vec<f32> {
    look.near.iter().map(|&n| f32::from(n) / 127.0).collect()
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
    let mut like: Vec<(&str, f32)> = Sight::shared().champions(&near(look)).collect();
    like.sort_by(|a, b| b.1.total_cmp(&a.1));
    let best = like.first().map_or(0.0, |l| l.1);
    like.iter()
        .any(|&(id, n)| id == name && n >= best - ABOUT_AS_NEAR)
}
