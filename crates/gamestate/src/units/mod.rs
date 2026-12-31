//! Which champion each of the player's units is, followed through a match.
//!
//! A board read says where units stand, not which is which: [`follow`] matches each to one held from
//! the board before. A name goes with its unit, wherever it goes. A unit that hasn't moved stays who
//! it is, whatever is over it, and one in the player's hand is where it was until it's put down
//! ([`places`]).
//!
//! Three things name a unit, and none is taken on trust ([`naming`]):
//!
//! - **the shop** ([`buys`]): a card that leaves it is a buy, and the unit that lands is that
//!   champion; what a buy stars up is too.
//! - **the unit's picture** ([`crate::sight`]), for the units nobody saw bought (a carousel's, an
//!   orb's, a match joined halfway) and to check the rest. One look can be wrong, so all of a
//!   unit's looks are weighed together ([`looks`]): one names it only when it's very sure.
//! - **the trait list** ([`list`]), for the units on the board that neither named: who fits its counts
//!   beside the rest. It counts the board as it was when a unit was last put down, so it says nothing
//!   while one is being dragged.
//!
//! A unit whose names by the shop and by its picture differ has none until they agree, or until
//! the trait list says which is right.

mod buys;
mod follow;
mod list;
mod looks;
mod naming;
mod places;

use std::time::Duration;

use buddy_set::{TOWER, is_dummy};

use crate::layout::Px;
use crate::sight::{Look, Says, Sight, Sign};
use crate::state::{BoardRead, BoardUnit, Spot};
use buys::Buys;
pub(crate) use buys::card;
use list::Fielded;
use looks::Looks;

pub use list::Beside;

/// A longer time than this between two boards is a gap (a fight, a carousel): units come from
/// elsewhere too while the board is out of sight.
const MAX_GAP_MS: u64 = 5_000;
/// How alike two pictures of one unit are at least: moved, or after a while.
const ALIKE: f32 = 0.7;
/// How far the bar of a unit that stands may seem to move, reference units.
const STILL_PX: f32 = 1.0;

/// The player's units as followed so far.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Units {
    held: Vec<Held>,
    /// How many were met so far: each has its number.
    met: u32,
    /// When the last board was read, Unix ms.
    board_ms: Option<u64>,
    buys: Buys,
    fielded: Fielded,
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
    /// How near its looks were on average to each champion sight knows, by unit id, as a
    /// cosine: the ones it knows too thinly to name too. Empty until a look shows the unit.
    pub near: Vec<(&'static str, f32)>,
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
    home: Option<Spot>,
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
    /// What its pictures say.
    seen: Looks,
    /// What the looks say that weren't like it, since the last one that was.
    odd: Looks,
    /// Whether its pictures say a summon that another unit looks more like. There's only one, and it's
    /// big enough to fill the picture of a unit behind it.
    behind: bool,
    fitted: Option<Fitted>,
    /// Who the lists so far leave it could be, once one said.
    left: Option<Vec<&'static str>>,
    came: Came,
    /// Whether it was the only new unit on the board it was first seen on.
    alone: bool,
    /// Whether it may be one that was off the board then, put down looking different.
    moved: bool,
    /// When it was last on the board, whether or not a look showed it, Unix ms.
    there_ms: u64,
    /// When it was first missed, if it's off the board, Unix ms.
    gone_ms: Option<u64>,
    /// How many looks have shown it, and whether its first name is in the performance log.
    looked: u32,
    logged: bool,
}

/// Who the trait list says a unit is, and since when, Unix ms.
#[derive(Debug, Clone, PartialEq)]
struct Fitted {
    unit_id: String,
    since_ms: u64,
}

/// When a unit was first seen, or last starred up, and the board before that, Unix ms.
#[derive(Debug, Clone, PartialEq)]
struct Came {
    t_ms: u64,
    before_ms: Option<u64>,
}

impl Came {
    /// Whether that was while the board was out of sight.
    fn over_a_gap(&self) -> bool {
        self.before_ms
            .is_none_or(|b| self.t_ms.saturating_sub(b) > MAX_GAP_MS)
    }
}

/// A look that shows a unit at all.
fn shown(unit: &BoardUnit) -> Option<&Look> {
    unit.look.as_ref().filter(|l| l.says != Says::Nothing)
}

fn stars_agree(a: Option<u8>, b: Option<u8>) -> bool {
    a.is_none() || b.is_none() || a == b
}

/// Whether a unit may have these stars now: the ones it had, or one more.
fn stars_agree_or_rose(was: Option<u8>, is: Option<u8>) -> bool {
    stars_agree(was, is) || has_one_more(was, is)
}

fn has_one_more(from: Option<u8>, to: Option<u8>) -> bool {
    from.zip(to).is_some_and(|(from, to)| from + 1 == to)
}

/// The one thing there, when there's just one.
fn only<T>(mut all: impl Iterator<Item = T>) -> Option<T> {
    let one = all.next()?;
    all.next().is_none().then_some(one)
}

impl Units {
    /// Takes a planning board and names its units. Says whether another read of the same board could
    /// name more of them: a look or two more, or time enough for a buy to be told apart.
    pub fn board(&mut self, board: &mut BoardRead) -> bool {
        let (who, lifted) = self.follow(board);
        self.settle_places(board, &who, lifted);
        board.units = self.as_they_stand(board, &who);
        board.in_hand = self.held.iter().find(|h| h.in_hand).and_then(|h| h.at);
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
        self.held.iter().any(Held::unsettled) || self.buys.any_due()
    }

    /// Whether the last board was read no more than this long before `t_ms`.
    fn read_within(&self, ms: u64, t_ms: u64) -> bool {
        self.board_ms.is_some_and(|b| t_ms.saturating_sub(b) <= ms)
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
            let took = Duration::from_millis(t_ms.saturating_sub(held.came.t_ms));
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
            fitted: h.fitted.as_ref().map(|f| f.unit_id.clone()),
            near: Sight::shared().champions(&h.seen.mean()).collect(),
        })
    }
}

#[cfg(test)]
mod tests;
