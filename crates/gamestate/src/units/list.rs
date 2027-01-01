//! What the trait list says: who the units on the board are that neither the shop nor their pictures
//! named, by who fits its counts beside the rest ([`lineup`]).

use buddy_set::is_dummy;

use super::naming::is_summon;
use super::{Fitted, Tracked, Units};
use crate::lineup::{self, Answer, Lineup, Member};
use crate::sight::Sight;
use crate::state::{BoardRead, Spot, TraitsRead};

/// How sure the trait list must be of a name: more so when only [`MANY_EMBLEMS`] or more explain it
/// (an augment gives three).
const SURE: f64 = 0.95;
const SURE_WITH_MANY: f64 = 0.99;
const MANY_EMBLEMS: u8 = 2;
/// How much before the board a change to the list may be seen and still be the same one's.
const EARLY_MS: u64 = 500;
/// After this long, a list that hasn't changed with the board is right as it is: the unit put down
/// brought nothing new, or one unit was read as two.
const DRAG_MS: u64 = 8_000;
/// The least time between two looks at the list for the same board.
const EVERY_MS: u64 = 500;

/// The trait list beside a board.
#[derive(Debug, Clone, Copy)]
pub struct Beside<'a> {
    pub list: &'a TraitsRead,
    /// Since when it has said so, Unix ms.
    pub changed_ms: u64,
}

/// Who stands on the board, not the bench, and when the list was last theirs.
#[derive(Debug, Clone, Default, PartialEq)]
pub(super) struct Fielded {
    /// Their numbers, in order, and since when it's been them, Unix ms.
    ids: Vec<u32>,
    since_ms: u64,
    /// Who stood there when the list last counted that board, and when that list was new.
    agreed: Option<(Vec<u32>, u64)>,
    /// When the list was last looked at, Unix ms.
    looked_ms: u64,
}

impl Fielded {
    fn stand(&mut self, mut ids: Vec<u32>, t_ms: u64) {
        ids.sort_unstable();
        if ids != self.ids {
            (self.ids, self.since_ms, self.looked_ms) = (ids, t_ms, 0);
        }
    }

    /// Whether a list that has been as it is since `changed_ms` counts them: it's as it was when a
    /// unit was last put down.
    fn are_counted(&mut self, changed_ms: u64, t_ms: u64) -> bool {
        let agreed = Some((self.ids.clone(), changed_ms));
        let counted = changed_ms + EARLY_MS >= self.since_ms
            || t_ms.saturating_sub(self.since_ms) >= DRAG_MS
            || self.agreed == agreed;
        if counted {
            self.agreed = agreed;
        }
        counted
    }

    /// Whether it's time to look at the list again. If so, it counts as looked at.
    fn is_due(&mut self, t_ms: u64) -> bool {
        let due = t_ms.saturating_sub(self.looked_ms) >= EVERY_MS;
        if due {
            self.looked_ms = t_ms;
        }
        due
    }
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
        let on_board =
            |h: &&mut Tracked| h.at.is_some() && matches!(h.stands_on(), Spot::Hex { .. });
        let mut there: Vec<&mut Tracked> = self.tracked.iter_mut().filter(on_board).collect();
        let ids = there.iter().map(|h| h.id).collect();
        self.fielded.stand(ids, t_ms);
        let (Some(beside), Some(level)) = (beside, level) else {
            return false;
        };
        let champions = there.iter().filter(|h| h.may_be_a_champion()).count();
        if board.covered || champions < level as usize {
            return false;
        }
        let unnamed = there.iter().any(|h| h.own_name().is_none());
        if !self.fielded.are_counted(beside.changed_ms, t_ms) {
            // The board may look the same by the time the list has changed.
            return unnamed;
        }
        if !unnamed {
            return false;
        }
        if !self.fielded.is_due(t_ms) {
            return there.iter().any(|h| h.fit_is_new());
        }
        let _span = buddy_perf::span("fit");
        let Some((lineup, kept)) = solve(&there, beside.list) else {
            return false;
        };
        let mut waits = false;
        for (tracked, answer) in there.iter_mut().zip(lineup.answers) {
            if tracked.fit(answer, kept, t_ms) {
                waits |= tracked.fit_is_new();
                tracked.tell_name(board);
            }
        }
        waits
    }
}

/// Who the units on the board are by the trait list beside them, and whether that goes with what
/// earlier lists said of them: that may have been wrong, or of another unit, and is left out when
/// nothing fits it. A guess that isn't sure is none.
fn solve(there: &[&mut Tracked], list: &TraitsRead) -> Option<(Lineup, bool)> {
    let near: Vec<Vec<(&str, f32)>> = there
        .iter()
        .map(|tracked| {
            let mean = tracked.seen.mean();
            let near = Sight::shared().champions(&mean);
            near.filter(|(id, _)| !(tracked.behind && is_summon(id)))
                .collect()
        })
        .collect();
    let with = |earlier: bool| {
        let members = there.iter().zip(&near).map(|(h, near)| Member {
            star: h.star,
            name: if earlier { h.name() } else { h.own_name() },
            near,
            candidates: h.candidates.as_deref().filter(|_| earlier),
        });
        lineup::solve(list, &members.collect::<Vec<_>>())
    };
    let kept = with(true).map(|lineup| (lineup, true));
    let (mut lineup, kept) = kept.or_else(|| Some((with(false)?, false)))?;
    let sure = if lineup.emblems >= MANY_EMBLEMS {
        SURE_WITH_MANY
    } else {
        SURE
    };
    for answer in &mut lineup.answers {
        answer.guess.take_if(|g| g.sure < sure);
    }
    Some((lineup, kept))
}

impl Tracked {
    fn may_be_a_champion(&self) -> bool {
        !(self.pictured()).is_some_and(|id| is_summon(id) || is_dummy(id))
    }

    /// Takes what a look at the trait list made of it. `kept` is whether that look took what earlier
    /// lists said for true. Says whether it took a name.
    fn fit(&mut self, answer: Answer, kept: bool, t_ms: u64) -> bool {
        if kept && self.name().is_some() {
            return false;
        }
        if !kept && self.own_name().is_none() {
            self.fitted = None;
        }
        self.candidates = Some(answer.candidates).filter(|c| !c.is_empty());
        let Some(name) = answer.guess.map(|g| g.unit_id) else {
            return false;
        };
        if self.fitted.as_ref().is_none_or(|f| f.unit_id != name) {
            self.fitted = Some(Fitted {
                unit_id: name.to_owned(),
                since_ms: t_ms,
            });
        }
        true
    }
}
