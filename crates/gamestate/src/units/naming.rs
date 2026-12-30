//! Naming: who each unit held is, by the shop's buys, by its pictures and by the trait list.

use std::sync::LazyLock;

use buddy_planner::{Buy, NormRect, ShopNames, ShopSlot as Card, StarUp, is_dummy};

use super::{ALIKE, Beside, Due, Held, LANDS_MS, MAX_GAP_MS, Units, has_one_more, shown};
use crate::lineup::{self, Lineup, Member};
use crate::set;
use crate::sight::Sight;
use crate::state::{BoardRead, BoardUnit, ShopSlot, Spot, TraitsRead};

/// How long before a card was last seen: it may still be drawn as its unit lands.
const EARLY_MS: u64 = 300;
/// How long a buy waits for its unit once the board is in sight. Longer than any unit it could
/// be is weighed for, so that a buy forgotten never leaves its unit to another.
const WAITS_MS: u64 = 4 * LANDS_MS;

/// How sure the trait list must be of a name: more so when only [`MANY_EMBLEMS`] or more explain it
/// (an augment gives three). And for how long before the name counts.
const SURE_FIT: f64 = 0.95;
const SURE_FIT_MANY: f64 = 0.99;
const MANY_EMBLEMS: u8 = 2;
pub(super) const FIT_MS: u64 = 1_000;
/// How much before the board a change to the list may be seen and still be the same one's.
const LIST_EARLY_MS: u64 = 500;
/// After this long, a list that hasn't changed with the board is right as it is: the unit put down
/// brought nothing new, or one unit was read as two.
const DRAG_MS: u64 = 8_000;
/// The least time between two looks at the list for the same board.
const FIT_EVERY_MS: u64 = 500;

/// The names of the catalog in use: a card of a champion it hasn't got names no one.
static NAMES: LazyLock<ShopNames> = LazyLock::new(|| ShopNames::new(set::catalog()));
/// Units a trait puts on the board, one of each at most, by unit id.
static SUMMONS: LazyLock<Vec<String>> = LazyLock::new(|| {
    let summons = &set::catalog().summons;
    summons.iter().map(|s| s.id.clone()).collect()
});

fn is_summon(id: &str) -> bool {
    SUMMONS.iter().any(|s| s == id)
}

impl Held {
    /// Takes what a look at the trait list made of it: who it is, when that's sure, and who it
    /// could be. `kept` is whether that look took what earlier lists said for true. Says whether
    /// it took a name.
    fn fit(&mut self, sure: Option<&str>, left: Vec<&'static str>, kept: bool, t_ms: u64) -> bool {
        if kept && self.name().is_some() {
            return false;
        }
        if !kept && self.own_name().is_none() {
            self.fitted = None;
        }
        self.left = Some(left).filter(|l| !l.is_empty());
        let Some(name) = sure else { return false };
        if self.fitted.as_ref().is_none_or(|(id, _)| id != name) {
            self.fitted = Some((name.to_owned(), t_ms));
        }
        true
    }

    /// Whether it can be what a buy brought, by when it came: around the buy or, for one made with
    /// the board out of sight, on the first board after it.
    fn may_be(&self, buy: &Buy, board_ms: Option<u64>) -> bool {
        self.bought.is_none() && self.star == Some(1) && self.came_with(buy, board_ms)
    }

    fn came_with(&self, buy: &Buy, board_ms: Option<u64>) -> bool {
        let around =
            (buy.seen_ms.saturating_sub(EARLY_MS)..=buy.t_ms + LANDS_MS).contains(&self.since_ms);
        let after =
            Some(self.since_ms) == board_ms && self.before_ms.is_some_and(|b| b <= buy.t_ms);
        self.before_ms.is_some() && (after || around && !self.over_a_gap())
    }
}

/// Who the units on the board are by the trait list beside them, and whether that holds with what
/// earlier lists said of them: that may have been wrong, or of another unit, and is left out when
/// nothing fits it.
fn solve(there: &[&mut Held], list: &TraitsRead) -> Option<(Lineup, bool)> {
    let sight = Sight::shared();
    let means: Vec<Vec<f32>> = there.iter().map(|h| h.seen.mean()).collect();
    let near: Vec<Vec<(&str, f32)>> = means
        .iter()
        .zip(there)
        .map(|(mean, held)| {
            let near = sight.champions(mean);
            near.filter(|(id, _)| !(held.behind && is_summon(id)))
                .collect()
        })
        .collect();
    let with = |all: bool| {
        let members = there.iter().zip(&near).map(|(h, near)| Member {
            star: h.star,
            name: if all { h.name() } else { h.own_name() },
            near,
            left: h.left.as_deref().filter(|_| all),
        });
        lineup::solve(list, &members.collect::<Vec<_>>())
    };
    let kept = with(true).map(|lineup| (lineup, true));
    kept.or_else(|| Some((with(false)?, false)))
}

impl Units {
    /// Names units of the board just read by the trait list beside it. `level` is how many the player
    /// may field: with fewer on the board, one may be out of sight. Says whether another board could
    /// name more of them.
    pub fn fit(
        &mut self,
        board: &mut BoardRead,
        beside: Option<Beside>,
        level: Option<u32>,
    ) -> bool {
        let t_ms = board.t_ms;
        let on_board = |h: &&mut Held| h.at.is_some() && matches!(h.stands_on(), Spot::Hex { .. });
        let mut there: Vec<&mut Held> = self.held.iter_mut().filter(on_board).collect();
        let mut ids: Vec<u32> = there.iter().map(|h| h.id).collect();
        ids.sort_unstable();
        if ids != self.fielded.0 {
            self.fielded = (ids, t_ms);
            self.fit_ms = 0;
        }
        let (Some(beside), Some(level)) = (beside, level) else {
            return false;
        };
        let agreed = Some((self.fielded.0.clone(), beside.changed_ms));
        let caught_up = beside.changed_ms + LIST_EARLY_MS >= self.fielded.1
            || t_ms.saturating_sub(self.fielded.1) >= DRAG_MS
            || self.agreed == agreed;
        let no_champion = |id: &str| is_summon(id) || is_dummy(id);
        let champions = there
            .iter()
            .filter(|h| !h.pictured().is_some_and(no_champion));
        if board.covered || champions.count() < level as usize {
            return false;
        }
        let unnamed = there.iter().any(|h| h.own_name().is_none());
        if !caught_up {
            // The board may look the same by the time the list has changed.
            return unnamed;
        }
        self.agreed = agreed;
        if !unnamed {
            return false;
        }
        if t_ms.saturating_sub(self.fit_ms) < FIT_EVERY_MS {
            return there.iter().any(|h| h.fit_is_new());
        }
        self.fit_ms = t_ms;
        let _span = buddy_perf::span("fit");
        let Some((lineup, kept)) = solve(&there, beside.list) else {
            return false;
        };
        let sure = if lineup.emblems >= MANY_EMBLEMS {
            SURE_FIT_MANY
        } else {
            SURE_FIT
        };
        let mut waits = false;
        for ((held, guess), left) in there.iter_mut().zip(lineup.guesses).zip(lineup.left) {
            let guess = guess.filter(|g| g.sure >= sure);
            if !held.fit(guess.map(|g| g.unit_id), left, kept, t_ms) {
                continue;
            }
            waits |= held.fit_is_new();
            if let Some(unit) = held.at.and_then(|at| board.units.get_mut(at)) {
                unit.unit_id = held.name().map(str::to_owned);
            }
        }
        waits
    }

    /// Of the units that look like the same summon, leaves only the likest its name.
    pub(super) fn tell_summons_apart(&mut self) {
        let sight = Sight::shared();
        for held in &mut self.held {
            held.behind = false;
        }
        for summon in &*SUMMONS {
            let mut like: Vec<(f32, &mut Held)> = self
                .held
                .iter_mut()
                .filter(|h| h.gone_ms.is_none() && h.seen.name() == Some(summon))
                .map(|h| {
                    let mean = h.seen.mean();
                    let near = sight.champions(&mean).find(|(id, _)| id == summon);
                    (near.map_or(0.0, |(_, near)| near), h)
                })
                .collect();
            like.sort_by(|a, b| b.0.total_cmp(&a.0));
            for (_, held) in like.into_iter().skip(1) {
                held.behind = true;
            }
        }
    }

    /// Who the shop said a starred-up unit's copies were: units a star lower that look like it
    /// and have just left the board. `None` when no one said, or they were said to differ.
    pub(super) fn starred_up(&self, unit: &BoardUnit, left: &[usize]) -> Option<String> {
        let look = shown(unit)?;
        let mut copies = left
            .iter()
            .map(|&i| &self.held[i])
            .filter(|h| has_one_more(h.star, unit.star))
            .filter(|h| {
                let sign = h.sign.as_ref();
                sign.is_some_and(|s| s.likeness(&look.sign) >= ALIKE)
            })
            .filter_map(|h| h.bought.as_ref());
        let name = copies.next()?;
        copies.all(|other| other == name).then(|| name.clone())
    }

    /// Gives the units that have just come the names of the cards bought.
    pub(super) fn land(&mut self, board: &BoardRead) {
        let t_ms = board.t_ms;
        for due in &mut self.buys {
            if due.buy.t_ms <= t_ms {
                due.board_ms.get_or_insert(t_ms);
            }
        }
        // What the buys starred up, once the star counts settle.
        let starred_up = board.stars().and_then(|s| self.watch.board(s, t_ms));
        if let Some(StarUp::Sure { unit_id, star, .. }) = starred_up {
            self.merge(unit_id, star, t_ms);
        }
        self.buys.retain(|Due { buy, board_ms }| {
            let waited = |from: u64| t_ms.saturating_sub(from.max(buy.t_ms)) <= WAITS_MS;
            board_ms.is_none_or(waited)
        });
        // Those seen for who they are answer for their own buys, and one unit and one buy left
        // over belong together.
        self.pair_buys_seen();
        self.pair_the_last_buy(t_ms);
    }

    /// A buy of this champion merged into a unit that has this many stars now: no unit that comes
    /// is it.
    fn merge(&mut self, unit_id: String, star: u8, t_ms: u64) {
        self.buys.retain(|d| !d.buy.unit_ids.contains(&unit_id));
        let mut new = self.held.iter_mut().filter(|h| {
            h.star == Some(star)
                && h.gone_ms.is_none()
                && !h.over_a_gap()
                && t_ms.saturating_sub(h.since_ms) <= MAX_GAP_MS
        });
        if let (Some(held), None) = (new.next(), new.next()) {
            held.bought = Some(unit_id);
        }
    }

    /// Pairs each buy with a unit that came with it and is seen to be its champion.
    fn pair_buys_seen(&mut self) {
        let held = &mut self.held;
        self.buys.retain(|Due { buy, board_ms }| {
            let own = held.iter_mut().find(|h| {
                let seen = h.pictured();
                h.gone_ms.is_none()
                    && h.may_be(buy, *board_ms)
                    && buy.unit_ids.iter().any(|id| Some(&**id) == seen)
            });
            let Some(own) = own else { return true };
            own.bought = own.pictured().map(str::to_owned);
            false
        });
    }

    /// Pairs the only buy left with the only unit that can be its.
    fn pair_the_last_buy(&mut self, t_ms: u64) {
        let [Due { buy, board_ms }] = self.buys.as_slice() else {
            return;
        };
        let [unit_id] = buy.unit_ids.as_slice() else {
            return;
        };
        let held = &mut self.held;
        // The card may have gone into one that starred up instead.
        let merged = held
            .iter()
            .any(|h| h.star != Some(1) && h.came_with(buy, *board_ms));
        let mut new = held.iter_mut().filter(|h| h.may_be(buy, *board_ms));
        // Until both have had their time, another unit could still land or another card leave.
        // One that's off the board for a moment may still be the one.
        if let (Some(held), None) = (new.next(), new.next())
            && let since = t_ms.saturating_sub(buy.t_ms.max(held.since_ms))
            && (LANDS_MS..=2 * LANDS_MS).contains(&since)
            && held.gone_ms.is_none()
            && !held.moved
            && (held.alone || !held.over_a_gap())
            && held.sign.is_some()
            && !held.seen.named
            && !merged
        {
            held.bought = Some(unit_id.clone());
            self.buys.clear();
        }
    }
}

/// A shop slot as the planner's shop frame has it: whether a card is there, and whose.
pub(crate) fn card(slot: &ShopSlot) -> Card {
    let name = slot.name.as_deref().unwrap_or_default();
    let card_there = slot.name.is_some() || slot.unread;
    let (kind, candidate_ids, confidence) = NAMES.classify(name, card_there);
    Card {
        kind,
        candidate_ids,
        confidence,
        changed: slot.changed,
        rect: NormRect {
            x: 0.0,
            y: 0.0,
            w: 0.0,
            h: 0.0,
        },
        traits: None,
        confirmed: false,
    }
}
