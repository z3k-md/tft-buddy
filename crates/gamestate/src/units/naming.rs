//! Naming: who each unit is, of what the shop, its pictures and the trait list say.

use std::sync::LazyLock;

use buddy_set::{TOWER, is_dummy};

use super::{Tracked, Units};
use crate::set;
use crate::sight::{Sight, USUAL_SIZE};
use crate::state::BoardRead;

/// For how long the trait list must say a name before it counts.
const FIT_MS: u64 = 1_000;

/// Units a trait puts on the board, one of each at most, by unit id.
static SUMMONS: LazyLock<Vec<&str>> = LazyLock::new(|| {
    let summons = &set::catalog().summons;
    summons.iter().map(|s| s.id.as_str()).collect()
});

pub(super) fn is_summon(id: &str) -> bool {
    SUMMONS.contains(&id)
}

impl Tracked {
    /// Who its pictures say it is, if it can be.
    pub(super) fn pictured(&self) -> Option<&str> {
        self.seen.name().filter(|_| !self.behind)
    }

    /// Its name by the shop and its pictures, unless they differ.
    pub(super) fn own_name(&self) -> Option<&str> {
        match (self.bought.as_deref(), self.pictured()) {
            (Some(bought), Some(seen)) => (bought == seen).then_some(bought),
            (bought, seen) => bought.or(seen),
        }
    }

    /// Its name, if it has earned one.
    pub(super) fn name(&self) -> Option<&str> {
        self.own_name()
            .or_else(|| self.may_fit().filter(|_| self.fit_counts()))
    }

    /// The name it's told by. The Tower's dummy is the plain one, only larger.
    pub(super) fn told_name(&self) -> Option<String> {
        let name = self.name()?;
        let is_the_towers = is_dummy(name) && self.size > USUAL_SIZE;
        Some(if is_the_towers { TOWER } else { name }.to_owned())
    }

    /// Names it on the board it was followed to.
    pub(super) fn tell_name(&self, board: &mut BoardRead) {
        if let Some(unit) = self.at.and_then(|at| board.units.get_mut(at)) {
            unit.unit_id = self.told_name();
        }
    }

    /// Who the trait list says it is, unless the shop and its pictures both say otherwise: of two
    /// names that differ, one must be it.
    fn may_fit(&self) -> Option<&str> {
        let fitted = &*self.fitted.as_ref()?.unit_id;
        let either = [self.bought.as_deref(), self.pictured()];
        (either == [None, None] || either.contains(&Some(fitted))).then_some(fitted)
    }

    /// Whether the list has said so for long enough, or did as the board came back into sight: both
    /// had long settled by then.
    fn fit_counts(&self) -> bool {
        self.fitted.as_ref().is_some_and(|fitted| {
            self.there_ms.saturating_sub(fitted.since_ms) >= FIT_MS
                || self.came.over_a_gap() && fitted.since_ms <= self.came.t_ms + FIT_MS
        })
    }

    /// Whether the list names it, but not for long enough to count.
    pub(super) fn fit_is_new(&self) -> bool {
        self.gone_ms.is_none() && self.name().is_none() && self.may_fit().is_some()
    }

    /// Whether another look or two could settle its name, or say that it's another unit.
    pub(super) fn unsettled(&self) -> bool {
        let another = self.odd.name().is_some_and(|id| Some(id) != self.name());
        self.gone_ms.is_none() && (self.seen.unsettled || self.odd.unsettled || another)
    }
}

impl Units {
    /// Of the units that look like the same summon, leaves only the likest its name.
    pub(super) fn tell_summons_apart(&mut self) {
        for tracked in &mut self.tracked {
            tracked.behind = false;
        }
        for &summon in &*SUMMONS {
            let is_like = |h: &&mut Tracked| h.gone_ms.is_none() && h.seen.name() == Some(summon);
            let mut like: Vec<&mut Tracked> = self.tracked.iter_mut().filter(is_like).collect();
            like.sort_by(|a, b| nearness(b, summon).total_cmp(&nearness(a, summon)));
            for tracked in like.into_iter().skip(1) {
                tracked.behind = true;
            }
        }
    }
}

/// How near a unit's looks are to a champion.
fn nearness(tracked: &Tracked, id: &str) -> f32 {
    let mean = tracked.seen.mean();
    let mut all = Sight::shared().champions(&mean);
    all.find(|(other, _)| *other == id)
        .map_or(0.0, |(_, near)| near)
}
