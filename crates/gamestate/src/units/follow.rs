//! Following: which unit of a board just read is which of those tracked ([`Units::follow`]).
//!
//! Each unit read is matched to one tracked since the read before, in passes, the surest first
//! ([`Pairing`]). One whose health bar hasn't moved is who it was, whatever its picture shows by now:
//! light, a panel or another unit may be over it. For the rest the picture says who it is: a name goes
//! with its unit's picture, never with its spot. A unit whose picture isn't the one tracked there is
//! another unit, with no name until it earns one. A unit gone from the board is remembered for a
//! moment ([`GONE_MS`]), and then its name goes with it.
//!
//! While one is held over another, the picture under either bar is mostly of the one held, or of the
//! other. A picture that may be of the other isn't counted as a look at the one held. Where each is
//! then said to stand is up to [`super::places`].
//!
//! Units light up as they land, star up or get an item, and others stand in front of them, so looks at
//! no one in particular don't take a unit's name, nor count as looks at it. A picture of nothing (a
//! tooltip over the unit, or its bar still up as it leaves for a fight) says nothing against it, but
//! only for a moment ([`MAX_GAP_MS`]).

use super::{
    ALIKE, Came, Looks, MAX_GAP_MS, Number, Tracked, TrackedAt, Units, has_one_more, only, shown,
    stars_agree, stars_agree_or_rose,
};
use crate::layout::Px;
use crate::pipelines::board::bars::WIDTH;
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
/// A look leaves a champion open while it's no further from them than this beyond the nearest.
const ABOUT_AS_NEAR: f32 = 0.2;

/// How far the bar of a unit that stands may seem to move, and with another held over it, when the two
/// are hard to tell apart. This and the rest of the distances here are in reference units.
///
/// A bar that has come to rest doesn't move by a pixel: none did in 7,000 pairs of recorded boards. The
/// one allowed in a window 1440 tall is the last of a landing, which a smaller window takes for a move.
const STILL: f32 = 1.0;
const STILL_BENEATH: f32 = 5.8;
/// A bar further than this from another's place is another's.
const ELSEWHERE: f32 = 3.0;
/// The furthest that a bar still hides much of one under it, across and down.
const HIDES: (f32, f32) = (75.0, 11.0);
/// Boards no further apart than this show a hand's every move, ms.
const CLOSE_MS: u64 = 400;
/// The furthest a hand carries a unit between two boards [`CLOSE_MS`] apart.
const CARRIED: f32 = 400.0;
/// Looks that all say someone else, one after the other, give a unit that hasn't moved another name
/// once there are as many as gave it the one it has: at least the first of these, and never more than
/// the second. Each is a second's worth.
const OUTWEIGH: (f32, f32) = (1.0, 3.0);
/// A name that this many looks gave is well earned: one that's nearer to another champion is no look
/// at the unit, but at what's over it.
const WELL_EARNED: f32 = 3.0;

/// The units of a board being matched to those tracked.
struct Pairing<'h, 'b> {
    tracked: &'h Vec<Tracked>,
    units: &'b [BoardUnit],
    t_ms: u64,
    /// The board before it was only a moment ago.
    lately: bool,
    /// It was so short ago that a hand can't have done much.
    close: bool,
    /// A unit that comes may be one bought.
    landing: bool,
    /// Whom each unit read is.
    who: Vec<Option<(TrackedAt, By)>>,
    /// The one of those tracked that was in the hand.
    in_hand: Option<TrackedAt>,
    /// Those tracked that none read is yet.
    free: Vec<TrackedAt>,
}

/// What a unit read was known by.
#[derive(Clone, Copy, PartialEq)]
enum By {
    /// Its bar hasn't moved, and no other is over its spot.
    Standing,
    /// Its bar hasn't moved, but another is over the same spot, and its picture may be of that one.
    Beneath,
    /// Its bar is the only one that has moved, and it was in the hand.
    Carried,
    /// It hangs over another whose own bar it hides.
    Lifted,
    /// Its picture.
    Picture,
    /// No one else could be it, though it doesn't look like it.
    TheRest,
}

/// What a look at a unit shows of it.
enum Shows<'b> {
    It(&'b Look),
    /// Something unlike it: it lit up or half hidden, or someone else.
    Odd(&'b Look),
    /// Nothing, or maybe the one it's held over.
    Nothing,
}

impl<'b> Pairing<'_, 'b> {
    /// Those whose bar hasn't moved, whatever their pictures show: a unit doesn't become another where
    /// it stands, and a look at someone else is one at what's over it. Only looks that go on for as long
    /// as the name took to earn say it's another after all ([`Tracked::outweighed`]). After a gap a single
    /// one does. Not one that another was just put down on: that one's bar may be at the same place. So
    /// is that of another put in a slot of the bench: in one just emptied, or while a buy may land, the
    /// look must leave the name open.
    fn standing(&mut self) {
        for (u, unit) in self.units.iter().enumerate() {
            let is_it = |&h: &TrackedAt| {
                let tracked = &self.tracked[h];
                let its_own = tracked.home.is_none_or(|home| home == tracked.spot);
                let refilled = matches!(unit.spot, Spot::Bench(_))
                    && (tracked.gone_ms.is_some() || self.landing)
                    && tracked.name().is_some_and(|name| !could_be(unit, name));
                tracked.spot == unit.spot
                    && its_own
                    && !refilled
                    && stars_agree_or_rose(tracked.star, unit.star)
                    && bar_off(tracked.bar, unit.bar) <= STILL
                    && if self.lately {
                        !tracked.outweighed(unit, self.t_ms)
                    } else {
                        tracked.gone_ms.is_none() && tracked.name().is_some() && !tracked.isnt(unit)
                    }
            };
            let there = self.free.iter().copied().filter(is_it);
            if let Some(h) = there.min_by_key(|&h| self.tracked[h].gone_ms.is_some()) {
                let by = if self.is_alone(u) {
                    By::Standing
                } else {
                    By::Beneath
                };
                self.take(u, h, by);
            }
        }
    }

    /// Those that stand still with another over them, whoever their pictures show.
    fn beneath(&mut self) {
        for (u, unit) in self.units.iter().enumerate() {
            if self.who[u].is_some() || !self.lately || self.is_alone(u) {
                continue;
            }
            let stood = self.free.iter().copied().find(|&h| {
                let tracked = &self.tracked[h];
                let same = tracked.spot == unit.spot && stars_agree(tracked.star, unit.star);
                same && tracked.gone_ms.is_none()
                    && tracked.name().is_some()
                    && bar_off(tracked.bar, unit.bar) <= STILL_BENEATH
            });
            if let Some(h) = stood {
                self.take(u, h, By::Beneath);
            }
        }
    }

    /// Whether no other bar is over the spot of unit `u`.
    fn is_alone(&self, u: usize) -> bool {
        let spot = self.units[u].spot;
        self.units.iter().filter(|other| other.spot == spot).count() == 1
    }

    /// The one in the hand, when a single bar has moved: there's only one hand. What it looks like in
    /// mid-air says little.
    fn carried(&mut self) {
        let on_board = |h: &TrackedAt| self.tracked[*h].gone_ms.is_none() && self.free.contains(h);
        let (true, Some(u), Some(h)) = (
            self.close,
            only((0..self.units.len()).filter(|&u| self.who[u].is_none())),
            self.in_hand.filter(on_board),
        ) else {
            return;
        };
        let (tracked, unit) = (&self.tracked[h], &self.units[u]);
        let near = bar_off(tracked.bar, unit.bar) <= CARRIED;
        if near && stars_agree(tracked.star, unit.star) {
            self.take(u, h, By::Carried);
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
            let fielded = matches!(unit.spot, Spot::Hex { .. });
            if self.who[u].is_some() || !self.is_alone(u) || !fielded || unit.star.is_none() {
                continue;
            }
            let hidden = self.free.iter().copied().find(|&h| {
                let tracked = &self.tracked[h];
                let stood = tracked.spot == unit.spot
                    && tracked.gone_ms.is_none()
                    && self.in_hand != Some(h);
                stood && tracked.name().is_some() && hides(unit.bar, tracked.bar)
            });
            let Some(hidden) = hidden else { continue };
            let left = |h: &TrackedAt| {
                *h != hidden && self.tracked[*h].star == unit.star && self.has_left(*h)
            };
            let Some(h) = only(self.free.iter().copied().filter(left)) else {
                continue;
            };
            let named = shown(unit).and_then(Look::champion);
            let name = self.tracked[h].name();
            if named.is_none() || name.is_none() || named == name {
                self.take(u, h, By::Lifted);
            }
        }
    }

    /// Whether the one tracked at `h` was on the last board and isn't where it was.
    fn has_left(&self, h: TrackedAt) -> bool {
        let tracked = &self.tracked[h];
        tracked.gone_ms.is_none()
            && (self.in_hand == Some(h) || !self.units.iter().any(|u| u.spot == tracked.spot))
    }

    /// Those that stand where they stood, looking the same.
    fn stayed(&mut self) {
        let lately = self.lately;
        let still = if lately { STILL_ALIKE } else { ALIKE };
        self.pair(By::Picture, |tracked, unit| {
            let stays = tracked.spot == unit.spot && stars_agree(tracked.star, unit.star);
            let likeness = match (&tracked.sign, shown(unit)) {
                (Some(sign), Some(look)) => Some(sign.likeness(&look.sign)).filter(|l| *l >= still),
                // Nothing to tell them apart by: the same one, unless there was time to swap them.
                _ => lately.then_some(0.0),
            };
            likeness.filter(|_| stays && tracked.gone_ms.is_none())
        });
    }

    /// Those that look the same, wherever they went.
    fn moved(&mut self) {
        self.pair(By::Picture, |tracked, unit| {
            let (sign, look) = (tracked.sign.as_ref()?, shown(unit)?);
            let likeness = sign.likeness(&look.sign);
            (stars_agree(tracked.star, unit.star) && likeness >= ALIKE).then_some(likeness)
        });
    }

    /// Those held over one that stands still, looking like no one that left: each is the one that did,
    /// when no other of its stars came or went.
    fn over(&mut self) {
        for u in 0..self.units.len() {
            let star = self.units[u].star;
            if star.is_none() || self.who[u].is_some() || self.beneath_it(u).is_none() {
                continue;
            }
            let came = (0..self.units.len())
                .filter(|&c| self.who[c].is_none() && stars_agree(self.units[c].star, star));
            let left = self.free.iter().copied();
            let left = only(left.filter(|&h| stars_agree(self.tracked[h].star, star)));
            if let (Some(_), Some(h)) = (only(came), left) {
                self.take(u, h, By::TheRest);
            }
        }
    }

    /// The one tracked that stands still under unit `u`, if `u` is over one.
    fn beneath_it(&self, u: usize) -> Option<&Tracked> {
        let beneath = |u: usize| match self.who[u] {
            Some((h, By::Beneath)) => Some(&self.tracked[h]),
            _ => None,
        };
        let shares = |&other: &usize| self.units[other].spot == self.units[u].spot;
        let mut under = (0..self.units.len()).filter(shares).filter_map(beneath);
        under.next().filter(|_| beneath(u).is_none())
    }

    /// Those that look like no one where they stood. One lit up, half hidden or caught mid-move is
    /// the one that stood there until its looks say it's someone else, and so is one with a star
    /// more: copies merge where one of them stood. A fight moves no one on the board, but the bench
    /// may change behind it, and as a buy lands: there the look must leave the name open.
    fn stayed_looking_odd(&mut self) {
        let (unchanged, t_ms) = (self.lately && !self.landing, self.t_ms);
        self.pair(By::TheRest, |tracked, unit| {
            let stays = tracked.spot == unit.spot && stars_agree_or_rose(tracked.star, unit.star);
            let known = unchanged
                || matches!(unit.spot, Spot::Hex { .. })
                || tracked.name().is_some_and(|name| could_be(unit, name));
            (stays && known && tracked.gone_ms.is_none() && tracked.may_look_odd(shown(unit), t_ms))
                .then_some(0.0)
        });
    }

    /// The one put down looking like no one, and the one that left its spot, when no other of their
    /// stars came or went: units don't come from nowhere, but for one bought.
    fn moved_looking_odd(&mut self) {
        if !self.lately {
            return;
        }
        let first = if self.landing { 2 } else { 1 };
        for star in first..=3 {
            let came = (0..self.units.len())
                .filter(|&u| self.who[u].is_none() && self.units[u].star == Some(star));
            let left = self.free.iter().copied();
            let left = left.filter(|&h| self.tracked[h].star == Some(star));
            let (Some(u), Some(h)) = (only(came), only(left)) else {
                continue;
            };
            let (tracked, unit) = (&self.tracked[h], &self.units[u]);
            if tracked.may_look_odd(shown(unit), self.t_ms)
                && tracked.name().is_some_and(|name| could_be(unit, name))
            {
                self.take(u, h, By::TheRest);
            }
        }
    }

    /// Pairs units read with units tracked, both not yet paired, the most alike first.
    fn pair(&mut self, by: By, likeness: impl Fn(&Tracked, &BoardUnit) -> Option<f32>) {
        let mut pairs: Vec<(f32, usize, TrackedAt)> = Vec::new();
        for (u, unit) in self.units.iter().enumerate() {
            if self.who[u].is_some() {
                continue;
            }
            for &h in &self.free {
                let tracked = &self.tracked[h];
                if !tracked.isnt(unit) {
                    pairs.extend(likeness(tracked, unit).map(|l| (l, u, h)));
                }
            }
        }
        pairs.sort_by(|a, b| b.0.total_cmp(&a.0));
        for (_, u, h) in pairs {
            if self.who[u].is_none() && self.free.contains(&h) {
                self.take(u, h, by);
            }
        }
    }

    /// Unit `u` read is the one tracked at `h`.
    fn take(&mut self, u: usize, h: TrackedAt, by: By) {
        self.who[u] = Some((h, by));
        self.free.retain(|&f| f != h);
    }

    /// What the look at unit `u` shows of the one `u` is.
    fn look_at(&self, u: usize) -> Shows<'b> {
        let unit = &self.units[u];
        let Some(look) = shown(unit) else {
            return Shows::Nothing;
        };
        let the_others = self.may_show_the_other(u, look);
        let Some((h, by)) = self.who[u] else {
            return if the_others {
                Shows::Nothing
            } else {
                Shows::It(look)
            };
        };
        let tracked = &self.tracked[h];
        let alike = match by {
            By::Picture => true,
            By::TheRest => false,
            _ => tracked.looks_like(unit),
        };
        if the_others && !(alike && tracked.sign.is_some()) {
            return Shows::Nothing;
        }
        let odd = match by {
            By::Standing => tracked.is_odd(look, alike),
            _ => !alike,
        };
        if odd {
            Shows::Odd(look)
        } else {
            Shows::It(look)
        }
    }

    /// Whether the picture of unit `u` may be of the one it's held over: unless it names someone else.
    fn may_show_the_other(&self, u: usize, look: &Look) -> bool {
        let named = look.champion();
        self.beneath_it(u)
            .is_some_and(|other| named.is_none() || named == other.name())
    }

    /// Whether a unit that came may be one that left, put down looking different.
    fn may_have_moved(&self, unit: &BoardUnit) -> bool {
        self.free.iter().map(|&h| &self.tracked[h]).any(|h| {
            let signs = h.sign.as_ref().zip(shown(unit));
            stars_agree(h.star, unit.star)
                && signs.is_none_or(|(s, l)| s.likeness(&l.sign) >= MAYBE_ALIKE)
        })
    }
}

impl Units {
    /// Matches a board's units to those tracked, and tracks the new ones too. Returns who each is, in the
    /// board's order, and the one held over another whose bar it hides.
    pub(super) fn follow(&mut self, board: &BoardRead) -> (Vec<TrackedAt>, Option<TrackedAt>) {
        let t_ms = board.t_ms;
        self.tracked
            .retain(|h| h.gone_ms.is_none_or(|t| t_ms.saturating_sub(t) < GONE_MS));
        let pairing = self.pair_up(board);
        let looks: Vec<_> = (0..board.units.len()).map(|u| pairing.look_at(u)).collect();
        let mut new = self.newcomers(&pairing).into_iter();
        let Pairing { who, free, .. } = pairing;
        self.met += new.len() as u32;

        for h in free {
            // Under a panel it may well be there still.
            let gone = self.tracked[h].gone_ms.get_or_insert(t_ms);
            if board.covered {
                *gone = t_ms;
            }
        }
        let lifted = who.iter().flatten().find(|(_, by)| *by == By::Lifted);
        let lifted = lifted.map(|(h, _)| *h);
        let mut followed = Vec::with_capacity(who.len());
        for ((unit, known), look) in board.units.iter().zip(who).zip(looks) {
            let h = known.map_or(TrackedAt(self.tracked.len()), |(h, _)| h);
            if known.is_none() {
                self.tracked.extend(new.next());
            }
            let tracked = &mut self.tracked[h];
            if matches!(known, Some((_, By::Beneath))) {
                tracked.is_there(t_ms);
            } else {
                tracked.stands(unit, look, t_ms, self.board_ms);
            }
            followed.push(h);
        }
        (followed, lifted)
    }

    fn pair_up<'b>(&self, board: &'b BoardRead) -> Pairing<'_, 'b> {
        let t_ms = board.t_ms;
        let mut pairing = Pairing {
            tracked: &self.tracked,
            units: &board.units,
            t_ms,
            lately: self.read_within(MAX_GAP_MS, t_ms),
            close: self.read_within(CLOSE_MS, t_ms),
            landing: self.buys.may_land(t_ms),
            who: vec![None; board.units.len()],
            in_hand: self.in_hand(),
            free: self.all_tracked().collect(),
        };
        pairing.standing();
        pairing.beneath();
        pairing.carried();
        pairing.over_a_hidden_one();
        pairing.stayed();
        pairing.moved();
        pairing.over();
        pairing.stayed_looking_odd();
        pairing.moved_looking_odd();
        pairing
    }

    /// The units that none tracked is, in the board's order.
    fn newcomers(&self, pairing: &Pairing) -> Vec<Tracked> {
        let units = pairing.units.iter().zip(&pairing.who);
        let came: Vec<&BoardUnit> = units
            .filter(|(_, who)| who.is_none())
            .map(|(unit, _)| unit)
            .collect();
        let new = came
            .iter()
            .zip((self.met + 1..).map(Number))
            .map(|(unit, id)| Tracked {
                id,
                at: None,
                spot: unit.spot,
                home: None,
                bar: unit.bar,
                body: unit.body,
                moved_ms: pairing.t_ms,
                covered: false,
                star: unit.star,
                size: unit.size,
                sign: None,
                bought: self.starred_up(unit, &pairing.free),
                seen: Looks::new(!pairing.lately),
                odd: Looks::default(),
                behind: false,
                fitted: None,
                candidates: None,
                came: Came {
                    t_ms: pairing.t_ms,
                    before_ms: self.board_ms,
                    alone: came.len() == 1,
                    may_have_moved: pairing.may_have_moved(unit),
                },
                there_ms: pairing.t_ms,
                gone_ms: None,
                logged: false,
            });
        new.collect()
    }
}

impl Tracked {
    /// It's this unit of a board.
    fn stands(&mut self, unit: &BoardUnit, look: Shows, t_ms: u64, before_ms: Option<u64>) {
        if bar_off(self.bar, unit.bar) > STILL {
            self.moved_ms = t_ms;
        } else if self.home == Some(self.spot) {
            // Where the bench's slots are may only just have been learned.
            self.home = Some(unit.spot);
        }
        (self.spot, self.size) = (unit.spot, unit.size);
        (self.bar, self.body) = (unit.bar, unit.body);
        if has_one_more(self.star, unit.star) {
            self.came = Came {
                t_ms,
                before_ms,
                ..self.came
            };
        }
        self.star = unit.star.or(self.star);
        self.is_there(t_ms);
        match look {
            Shows::Odd(look) => self.odd.add(look, t_ms),
            Shows::It(look) => {
                self.sign = Some(look.sign.clone());
                self.seen.add(look, t_ms);
                self.odd = Looks::default();
            }
            Shows::Nothing => {}
        }
    }

    /// It's on the board read at `t_ms`, whether or not it can be seen.
    pub(super) fn is_there(&mut self, t_ms: u64) {
        (self.gone_ms, self.there_ms) = (None, t_ms);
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
        let like = Sight::shared().nearest_champion(look);
        let another = |name| like.is_some_and(|(id, _)| id != name);
        self.name().is_some_and(another) && (!alike || self.seen.count >= WELL_EARNED)
    }

    /// Whether the looks that weren't like it, this one with them, outweigh those that gave its name.
    fn outweighed(&self, unit: &BoardUnit, t_ms: u64) -> bool {
        let Some(look) = shown(unit) else {
            return false;
        };
        let odd = self.odd.with(look, t_ms);
        odd.name().is_some_and(|id| self.name() != Some(id))
            && odd.count >= self.seen.count.clamp(OUTWEIGH.0, OUTWEIGH.1)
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
            && look
                .is_none_or(|look| same(look.champion()) && same(self.odd.with(look, t_ms).name()))
    }
}

/// How far a bar is from where it was, reference units.
fn bar_off(was: Px, is: Px) -> f32 {
    let moved = was.x.abs_diff(is.x).max(was.y.abs_diff(is.y));
    moved as f32 * WIDTH / is.w as f32
}

/// Whether a bar lies over the place of another and hides much of it.
pub(super) fn hides(over: Px, under: Px) -> bool {
    let reference = |px: u32| px as f32 * WIDTH / over.w as f32;
    bar_off(under, over) > ELSEWHERE
        && reference(over.x.abs_diff(under.x)) <= HIDES.0
        && reference(over.y.abs_diff(under.y)) <= HIDES.1
}

/// Whether a look at the unit leaves `name` open: it names no one else, and is about as near to that
/// one as to any.
fn could_be(unit: &BoardUnit, name: &str) -> bool {
    let Some(look) = shown(unit) else { return true };
    if let Some(named) = look.champion() {
        return named == name;
    }
    let sight = Sight::shared();
    let best = sight.nearest_champion(look).map_or(0.0, |(_, near)| near);
    sight
        .champions(&look.cosines())
        .any(|(id, near)| id == name && near >= best - ABOUT_AS_NEAR)
}
