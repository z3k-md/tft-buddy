//! Every change the UI can ask of the plans, and why one is refused. An edit is applied whole or not
//! at all.
//!
//! # Undo
//!
//! The edits of the active plan's board (`add`, `remove`, `replace`, `place`, `swap`, `place_summon`,
//! `adjust_bonus`, `fill`, `clear`) and a snapshot ([`crate::PlanStore::snapshot`]) can be undone,
//! newest first, [`crate::UNDO_DEPTH`] deep. Undo restores the units, summons and +1 traits, and the
//! name a snapshot took from a plan that isn't saved. It is itself an edit. Each open plan has a
//! history of its own, which goes when its tab closes or the app does. An edit that changes nothing
//! (`clear` on an empty plan) is applied and bumps the revision, but leaves no undo step.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::arrange::Team;
use crate::plan::{Hex, PlanState};
use crate::team_code::ImportReport;

/// The arguments of `planner_edit`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct PlannerEditArgs {
    pub expected_revision: u64,
    pub edit: PlanEdit,
}

/// An edit the store has looked at ([`crate::PlanStore::prepare`]). If it places a whole team, who of
/// it holds items is still to be found, which takes too long for the store's lock.
#[derive(Debug)]
pub struct PreparedEdit {
    pub(crate) args: PlannerEditArgs,
    /// The whole team it places, if it does.
    pub(crate) team: Option<Team>,
}

impl PreparedEdit {
    /// `holders` gives the units of a team with a full build. It's asked only if there is a team.
    pub fn held_by(self, holders: impl FnOnce(&Team) -> Vec<String>) -> ReadyEdit {
        ReadyEdit {
            holders: self.team.as_ref().map(holders).unwrap_or_default(),
            args: self.args,
        }
    }
}

/// An edit for [`crate::PlanStore::edit`].
#[derive(Debug)]
pub struct ReadyEdit {
    pub(crate) args: PlannerEditArgs,
    pub(crate) holders: Vec<String>,
}

/// A change to the plans. `index` is a position in the active plan's `units`. A new plan goes at the
/// end of the list and becomes the active one; it isn't saved until the player names it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum PlanEdit {
    /// Adds a unit at the end of the active plan. On a hex a unit already stands on, that one steps
    /// aside to where auto-placement puts it. Refused when the plan already holds
    /// [`crate::MAX_COPIES`] of the unit.
    ///
    /// Without a hex it's auto-placed: front-liners ([`buddy_set::CatalogUnit::front_liner`]) on rows
    /// 0 then 1 in [`crate::FRONT_FILL`] order, the rest on rows 3 then 2 in [`crate::BACK_FILL`]
    /// order, at the first free hex. A full side spills into the other side's rows; the unit is off
    /// the board only when the board is full.
    Add { unit_id: String, hex: Option<Hex> },
    /// Removes the unit at `index`; later units move up one.
    Remove { index: usize },
    /// Puts another champion in for the unit at `index`: on its hex when both belong in the same
    /// rows, else where Rust places it. Refused as [`PlanEdit::Add`] is.
    Replace { index: usize, unit_id: String },
    /// Moves the unit at `index` to `hex`, which must be on the board and free of other
    /// units. To drop onto another unit, use [`PlanEdit::Swap`].
    Place { index: usize, hex: Hex },
    /// The units at `a` and `b` trade hexes (either may be off the board). `a != b`.
    Swap { a: usize, b: usize },
    /// Adds one emblem or removes one copy if present. The trait must have an emblem.
    AdjustBonus { trait_id: String, add: bool },
    /// Moves the summon at `index` in the active plan's `summons` to `hex`, which must be on
    /// the board and free of units and other summons.
    PlaceSummon { index: usize, hex: Hex },
    /// Puts these champions on the active plan's board in place of its own, picked and placed as
    /// [`PlanEdit::AddComp`] does. Its +1 traits stay. Refused when none is known.
    Fill { unit_ids: Vec<String> },
    /// Removes every unit and +1 trait from the active plan.
    Clear,
    /// Reverts the newest undoable edit ([`crate::edit`]).
    Undo,
    /// Makes a new empty plan. Named, it's saved at once; without a name it's "New board".
    New { name: Option<String> },
    /// Copies a plan's board into a new plan, called "… copy", to try things on.
    Duplicate { plan_id: String },
    /// Saves the active plan as `name`. One that is already saved stays as it is, and a new plan with
    /// its board is saved.
    SaveAs { name: String },
    /// Makes this plan active, in a tab. As with every edit that leaves a plan, the one left goes
    /// from the list if it's empty ([`crate::PlanSummary::empty`]) and isn't saved. `picked` for a comp
    /// chosen to play, where a click on a tab is only a look: [`crate::PlanStore::end_match`] keeps
    /// it for the next match.
    Load {
        plan_id: String,
        #[serde(default)]
        picked: bool,
    },
    /// Renames any plan, which saves it, even under the name it had.
    Rename { plan_id: String, name: String },
    /// Deletes any plan. When it was active, the next tab (or the one before it, if it was last)
    /// becomes active; without another tab, a new empty plan does.
    Delete { plan_id: String },
    /// Closes a plan's tab. A saved plan stays in the list unless it's empty; any other is deleted. The
    /// next tab takes over as with [`PlanEdit::Delete`].
    Close { plan_id: String },
    /// Has the shop mark an open plan, or stop ([`crate::tabs`]).
    Light { plan_id: String, on: bool },
    /// Has the shop mark this open plan and no other.
    LightOnly { plan_id: String },
    /// Makes a new plan from the team code (docs/team-codes.md) in some pasted text: its known units
    /// in slot order, placed as [`PlanEdit::AddComp`] does. Without a name, it's "Imported": Rust has
    /// no local clock, so a UI that wants the time in the name passes it.
    Import { code: String, name: Option<String> },
    /// Makes a new plan from a comp: its known units in order, each at most [`crate::MAX_COPIES`]
    /// times, standing where [`crate::arrange()`] puts them. Refused when none is known. Without a
    /// name, it's "Comp". `bonus_traits` are the traits of its emblems; one with no emblem is
    /// dropped. `browsed` for one the player is having a look at: it takes the tab of the last one
    /// opened so, if that's still [`crate::Tab::browsed`].
    AddComp {
        name: Option<String>,
        unit_ids: Vec<String>,
        #[serde(default)]
        bonus_traits: Vec<String>,
        #[serde(default)]
        browsed: bool,
    },
}

/// What `planner_edit` returns when it applies an edit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct EditOutcome {
    /// The state after the edit; the same as the `planner://state` event it also sends.
    pub state: PlanState,
    /// What the edit has to tell the user beyond the new state. `None` for most edits.
    pub report: Option<EditReport>,
}

/// News about an applied edit, for the UI that asked for it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum EditReport {
    /// Always sent for an applied [`PlanEdit::Import`].
    Import(ImportReport),
    /// Always sent for an applied [`PlanEdit::AddComp`].
    AddComp(AddCompReport),
}

/// What [`PlanEdit::AddComp`] put in the new plan.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct AddCompReport {
    /// The units the new plan got, in order: at least one.
    pub added: Vec<String>,
    /// Ids the catalog lacks, or copies past the cap: skipped.
    pub skipped: Vec<String>,
}

/// Why `planner_edit` refused an edit. Nothing changed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct EditError {
    pub code: EditErrorCode,
    /// One line for a log or a toast.
    pub message: String,
}

impl EditError {
    pub fn new(code: EditErrorCode, message: impl Into<String>) -> EditError {
        EditError {
            code,
            message: message.into(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum EditErrorCode {
    /// `expected_revision` isn't the current revision: re-render from the latest state and
    /// let the user try again.
    StaleRevision,
    /// The unit id isn't in the catalog.
    UnknownUnit,
    /// `adjust_bonus`: the trait isn't in the catalog, or no emblem grants it.
    UnknownTrait,
    /// No plan has this id, or `light` and `light_only`: none that's open.
    UnknownPlan,
    /// An `index` is out of range, or `swap` got the same index twice.
    BadIndex,
    /// The hex is off the board.
    BadHex,
    /// Another unit stands on the hex.
    Occupied,
    /// The plan already holds [`crate::MAX_COPIES`] of that champion.
    TooManyCopies,
    /// It would open a tab past [`crate::MAX_TABS`].
    TooManyTabs,
    /// `undo` with nothing to undo.
    NothingToUndo,
    /// A name that is empty after trimming, or longer than [`crate::MAX_NAME_CHARS`].
    BadName,
    /// `import`: no team code in the pasted text.
    NotACode,
    /// `import`: a code for another set, or an old-format (`01`) code. Planner ids are reused
    /// across sets, so it can't load. The message names the set.
    OtherSet,
    /// `import`, `add_comp` or `fill`: no unit in it is in the catalog. A snapshot: no champion on
    /// the board could be told, or no board has been seen this match.
    NoKnownUnits,
    /// `planner_snapshot`: the app itself failed at it. The log says where.
    Broke,
}
