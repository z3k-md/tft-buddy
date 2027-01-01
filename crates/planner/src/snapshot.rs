//! Snapshot: the board the player has in the game, taking over the active plan
//! ([`crate::PlanStore::snapshot`]). Which board that is, is in [`crate::last_board`], and its emblems
//! in [`mod@crate::emblems`].

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::holding::HeldChampion;
use crate::plan::PlanState;

/// What [`crate::PlanStore::snapshot`] made of a board's units.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Copied {
    /// Champions put in the plan.
    pub added: usize,
    /// Units left out because they couldn't be told.
    pub unread: usize,
    /// Copies left out past [`crate::MAX_COPIES`].
    pub extra: usize,
}

/// The board Snapshot would copy: `planner_board`, and the `planner://board` event.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct BoardSeen {
    /// Units on it, summons and ones that couldn't be told included; 0 when no board has been
    /// seen this match.
    pub units: usize,
}

/// What `planner_snapshot` returns.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct SnapshotOutcome {
    /// The state after it; the same as the `planner://state` event it also sends.
    pub state: PlanState,
    /// Champions put in the plan: at least one.
    pub added: usize,
    /// Units on the board left out of the plan because they couldn't be told.
    pub unread: usize,
    /// Copies left out past [`crate::MAX_COPIES`].
    pub extra: usize,
    /// The round the board is from ("3-2"), when known.
    pub round: Option<String>,
    /// The board was still changing when it was copied.
    pub changing: bool,
    /// The emblems on the board could be told: the plan has them.
    pub emblems_read: bool,
    /// Every champion the player has, on the board or the bench, by id.
    pub held: Vec<HeldChampion>,
}
