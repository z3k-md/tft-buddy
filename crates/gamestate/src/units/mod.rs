//! Which champion each of the player's units is, followed through a match.
//!
//! A board read says where units stand, not which is which: [`follow`] matches each to one held from
//! the board before. A name goes with its unit, wherever it goes. A unit that hasn't moved stays who
//! it is, whatever is over it, and one in the player's hand is where it was until it's put down
//! ([`places`]).
//!
//! Three things name a unit, and none is taken on trust ([`naming`]):
//!
//! - **the shop**: a card that leaves it is a buy, and the unit that lands is that champion;
//!   what a buy stars up is too. The planner's [`StarWatch`] works both out.
//! - **the unit's picture** ([`crate::sight`]), for the units nobody saw bought (a carousel's, an
//!   orb's, a match joined halfway) and to check the rest. One look can be wrong, so all of a
//!   unit's looks are weighed together ([`Seen`]): one names it only when it's very sure.
//! - **the trait list** ([`crate::lineup`]), for the units on the board that neither named: who fits
//!   its counts beside the rest ([`Units::fit`]). It counts the board as it was when a unit was last
//!   put down, so it says nothing while one is being dragged.
//!
//! A unit whose names by the shop and by its picture differ has none until they agree, or until
//! the trait list says which is right.

mod follow;
mod naming;
mod places;

use std::time::Duration;

use buddy_planner::{Buy, SHOP_SLOTS, ShopFrame, StarWatch, TOWER, is_dummy};

use crate::layout::Px;
use crate::sight::{ENOUGH, Look, Says, Sight, Sign};
use crate::state::{BoardRead, BoardUnit, ShopSlot, Spot, TraitsRead};
use naming::FIT_MS;
pub(crate) use naming::card;

/// How long after a card was gone its unit may first be seen: the shop and the board are read
/// apart.
const LANDS_MS: u64 = 1_500;
/// A longer time than this between two boards is a gap (a fight, a carousel): units come from
/// elsewhere too while the board is out of sight.
const MAX_GAP_MS: u64 = 5_000;
/// How alike two pictures of one unit are at least: moved, or after a while.
const ALIKE: f32 = 0.7;
/// How far the bar of a unit that stands may seem to move, reference units.
const STILL_PX: f32 = 1.0;
/// Looks closer together than this count for less, as they show the same thing: each by the time since
/// the one before. So however often a unit is looked at, a second of it counts the same.
const APART_MS: f32 = 1_000.0;
/// Looks remembered: past this, the older count for half.
const MOST_LOOKS: f32 = 60.0;

/// The player's units as followed so far.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Units {
    held: Vec<Held>,
    watch: StarWatch,
    /// Buys no unit has answered for yet.
    buys: Vec<Due>,
    /// When the last board was read, Unix ms.
    board_ms: Option<u64>,
    /// Units met so far: each held has its number.
    met: u32,
    /// Who stood on the board, not the bench, on the last one, and since when, Unix ms.
    fielded: (Vec<u32>, u64),
    /// Who stood there when the list last counted that board, and when that list was new.
    agreed: Option<(Vec<u32>, u64)>,
    /// When the list was last looked at, Unix ms.
    fit_ms: u64,
}

/// The trait list beside a board.
#[derive(Debug, Clone, Copy)]
pub struct Beside<'a> {
    pub list: &'a TraitsRead,
    /// Since when it has said so, Unix ms.
    pub changed_ms: u64,
}

/// A unit of the last board, and what each way of naming it says so far: more than its name does
/// while the ways differ or none is sure.
#[derive(Debug, Clone, PartialEq)]
pub struct Followed {
    pub spot: Spot,
    pub star: Option<u8>,
    /// Its name, as [`BoardUnit::unit_id`] has it.
    pub name: Option<String>,
    /// Who the shop says it is.
    pub bought: Option<String>,
    /// Who the trait list says it is.
    pub fitted: Option<String>,
    /// How near its looks were on average to each champion sight was taught, by unit id, as a
    /// cosine: the ones it knows too thinly to name too, but none it was never taught. Empty until
    /// a look shows the unit.
    pub near: Vec<(&'static str, f32)>,
}

/// A buy whose unit is still to come.
#[derive(Debug, Clone, PartialEq)]
struct Due {
    buy: Buy,
    /// When the board was first read after it, Unix ms.
    board_ms: Option<u64>,
}

/// One unit.
#[derive(Debug, Clone, PartialEq)]
struct Held {
    id: u32,
    /// Its place in the last board's units, if it's one of them.
    at: Option<usize>,
    /// The spot its health bar was over.
    spot: Spot,
    /// The spot it was last put down on, unless another has been put down there since.
    told: Option<Spot>,
    /// Where its health bar and its model were.
    bar: Px,
    body: Px,
    /// When its bar last moved, Unix ms.
    moved_ms: u64,
    /// Whether the player is dragging it.
    in_hand: bool,
    /// Whether its bar is out of sight under that of the one in the hand.
    covered: bool,
    star: Option<u8>,
    /// What it looked like when last seen; `None` until a look shows it.
    sign: Option<Sign>,
    /// Who the shop says it is.
    bought: Option<String>,
    /// Who its pictures say it is.
    seen: Seen,
    /// What the looks say that weren't like it, since the last one that was.
    odd: Seen,
    /// Whether that's a summon another unit looks more like. There's only one, and it's big enough
    /// to fill the picture of a unit behind it.
    behind: bool,
    /// Who the trait list says it is, and since when, Unix ms.
    fitted: Option<(String, u64)>,
    /// Who the lists so far leave it could be, once one said.
    left: Option<Vec<&'static str>>,
    /// When it was first seen, and the board before that, Unix ms.
    since_ms: u64,
    before_ms: Option<u64>,
    /// When it was last on the board, whether or not a look showed it, Unix ms.
    there_ms: u64,
    /// Whether it was the only new unit on the board it was first seen on.
    alone: bool,
    /// Whether it may be one that was off the board then, put down looking different.
    moved: bool,
    /// When it was first missed, if it's off the board, Unix ms.
    gone_ms: Option<u64>,
    /// How many looks have shown it, and whether its first name is in the performance log.
    looked: u32,
    logged: bool,
}

/// What the looks at one unit have said, the ones that couldn't name it too.
#[derive(Debug, Clone, Default, PartialEq)]
struct Seen {
    /// How many there were, each counted by how long after the one before it came.
    looks: f32,
    /// How near they were to each direction sight knows, added up.
    near: Vec<f32>,
    /// When the last one was, Unix ms.
    last_ms: Option<u64>,
    /// Whether it was first seen after a gap: it stood there all along, not landing or in the hand,
    /// so one look is as good as many.
    settled_in: bool,
    /// Who they say it is.
    name: Option<String>,
    /// Whether any of them named someone by itself.
    named: bool,
    /// Whether another look or two could name it.
    unsettled: bool,
}

impl Seen {
    fn add(&mut self, look: &Look, t_ms: u64) {
        let near = &look.near;
        self.named |= look.champion().is_some();
        let since = self
            .last_ms
            .map_or(APART_MS, |last| t_ms.saturating_sub(last) as f32);
        let counts = (since / APART_MS).min(1.0);
        self.last_ms = Some(t_ms);
        self.near.resize(near.len(), 0.0);
        for (sum, near) in self.near.iter_mut().zip(near) {
            *sum += f32::from(*near) / 127.0 * counts;
        }
        self.looks += counts;
        if self.looks > MOST_LOOKS {
            self.looks /= 2.0;
            self.near.iter_mut().for_each(|sum| *sum /= 2.0);
        }
        let mean = self.mean();
        let sight = Sight::shared();
        let looks = if self.settled_in { ENOUGH } else { self.looks };
        self.name = sight.settle(&mean, looks).map(str::to_owned);
        self.unsettled = sight.unsettled(&mean, looks);
    }

    /// How near they were to each direction, on average.
    fn mean(&self) -> Vec<f32> {
        self.near.iter().map(|sum| sum / self.looks).collect()
    }

    /// Who they say it is, all together. A lookalike it was never taught is like a champion now and
    /// then, but not look after look.
    fn name(&self) -> Option<&str> {
        self.name.as_deref()
    }
}

impl Held {
    /// Who its pictures say it is, if it can be.
    fn pictured(&self) -> Option<&str> {
        self.seen.name().filter(|_| !self.behind)
    }

    /// Its name by the shop and its pictures, unless they differ.
    fn own_name(&self) -> Option<&str> {
        match (self.bought.as_deref(), self.pictured()) {
            (Some(bought), Some(seen)) => (bought == seen).then_some(bought),
            (bought, seen) => bought.or(seen),
        }
    }

    /// Its name, if it has earned one.
    fn name(&self) -> Option<&str> {
        self.own_name().or_else(|| {
            let fitted = self.may_fit()?;
            (self.fitted_for()? >= FIT_MS || self.fitted_from_the_start()).then_some(fitted)
        })
    }

    /// Who the trait list says it is, unless the shop and its pictures both say otherwise: of two
    /// names that differ, one must be it.
    fn may_fit(&self) -> Option<&str> {
        let (fitted, _) = self.fitted.as_ref()?;
        let either = [self.bought.as_deref(), self.pictured()];
        (either == [None, None] || either.contains(&Some(fitted))).then_some(fitted)
    }

    /// How long the list has said so.
    fn fitted_for(&self) -> Option<u64> {
        Some(self.there_ms.saturating_sub(self.fitted.as_ref()?.1))
    }

    /// Whether the list said so as the board came back into sight: both had long settled by then.
    fn fitted_from_the_start(&self) -> bool {
        let fitted = self.fitted.as_ref();
        fitted.is_some_and(|(_, at)| self.over_a_gap() && *at <= self.since_ms + FIT_MS)
    }

    /// Whether the list names it, but not for long enough to count.
    fn fit_is_new(&self) -> bool {
        self.gone_ms.is_none() && self.name().is_none() && self.may_fit().is_some()
    }

    /// Whether another look or two could settle its name, or say that it's another unit.
    fn unsettled(&self) -> bool {
        let another = self.odd.name().is_some_and(|id| Some(id) != self.name());
        self.gone_ms.is_none() && (self.seen.unsettled || self.odd.unsettled || another)
    }

    /// Whether it came while the board was out of sight.
    fn over_a_gap(&self) -> bool {
        self.before_ms
            .is_none_or(|b| self.since_ms.saturating_sub(b) > MAX_GAP_MS)
    }

    fn look(&mut self, look: &Look, t_ms: u64) {
        self.looked += 1;
        self.sign = Some(look.sign.clone());
        self.seen.add(look, t_ms);
        self.odd = Seen::default();
    }
}

/// A look that shows a unit at all.
fn shown(unit: &BoardUnit) -> Option<&Look> {
    unit.look.as_ref().filter(|l| l.says != Says::Nothing)
}

fn stars_agree(a: Option<u8>, b: Option<u8>) -> bool {
    a.is_none() || b.is_none() || a == b
}

fn has_one_more(from: Option<u8>, to: Option<u8>) -> bool {
    from.zip(to).is_some_and(|(from, to)| from + 1 == to)
}

impl Units {
    /// Takes the shop as read from a cut captured at `t_ms`, left to right.
    pub fn shop(&mut self, slots: &[ShopSlot], t_ms: u64) {
        let Ok(slots) = <&[ShopSlot; SHOP_SLOTS]>::try_from(slots) else {
            return;
        };
        let bought = self.watch.shop(&ShopFrame {
            epoch: 0,
            seq: 0,
            t_ms,
            visible: true,
            slots: slots.each_ref().map(card),
        });
        let due = |buy| Due {
            buy,
            board_ms: None,
        };
        self.buys.extend(bought.into_iter().map(due));
    }

    /// Takes a planning board and names its units. Says whether another read of the same board could
    /// name more of them: a look or two more, or time enough for a buy to be told apart.
    pub fn board(&mut self, board: &mut BoardRead) -> bool {
        let (who, lifted) = self.follow(board);
        self.settle_places(board, &who, &lifted);
        board.units = self.told(board, &who);
        let in_hand = self.held.iter().find(|h| h.in_hand);
        board.in_hand = in_hand.and_then(|h| h.at);
        self.tell_summons_apart();
        self.land(board);
        self.board_ms = Some(board.t_ms);

        for held in &self.held {
            let Some(unit) = held.at.and_then(|at| board.units.get_mut(at)) else {
                continue;
            };
            // The Tower's dummy is the plain one, only larger.
            let giant = unit.look.as_ref().is_some_and(|l| l.giant);
            let name = held.name();
            let name = name.map(|id| if giant && is_dummy(id) { TOWER } else { id });
            unit.unit_id = name.map(str::to_owned);
        }
        self.held.iter().any(Held::unsettled) || !self.buys.is_empty()
    }

    /// Logs the units named since it was last called: how long after they came, and after how many
    /// looks. `t_ms` is when the board that did it was captured.
    pub(crate) fn log_names(&mut self, t_ms: u64) {
        for (how, took, looks) in self.newly_named(t_ms) {
            buddy_perf::took("unit.to_name", how, took);
            let looks = match looks {
                0 => "0",
                1 => "1",
                2 => "2",
                3 => "3",
                4..=9 => "4 to 9",
                _ => "10 or more",
            };
            buddy_perf::count("unit.looks_to_name", looks);
        }
    }

    /// Each unit once, as it has a name: what gave it, how long that took, and how many looks.
    fn newly_named(&mut self, t_ms: u64) -> Vec<(&'static str, Duration, u32)> {
        let mut new = Vec::new();
        for held in self.held.iter_mut().filter(|h| !h.logged) {
            let how = match held.name() {
                None => continue,
                id if id == held.pictured() => "looks",
                id if id == held.bought.as_deref() => "shop",
                Some(_) => "list",
            };
            held.logged = true;
            let took = Duration::from_millis(t_ms.saturating_sub(held.since_ms));
            new.push((how, took, held.looked));
        }
        new
    }

    /// The units of the last board, in no order.
    pub fn followed(&self) -> impl Iterator<Item = Followed> {
        let there = self.held.iter().filter(|h| h.at.is_some());
        there.map(|h| Followed {
            spot: h.stands_on(),
            star: h.star,
            name: h.name().map(str::to_owned),
            bought: h.bought.clone(),
            fitted: h.fitted.as_ref().map(|(id, _)| id.clone()),
            near: Sight::shared().champions(&h.seen.mean()).collect(),
        })
    }
}

#[cfg(test)]
mod tests;
