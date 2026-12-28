//! Every change the UI can ask of the plans, and why one is refused.
//!
//! The UI calls `planner_edit` with a [`PlannerEditArgs`]: the [`PlanEdit`] and the
//! [`crate::PlanState::revision`] it last rendered. Rust applies the edit and returns an
//! [`EditOutcome`] with the new state (also broadcast as `planner://state`), or refuses it with
//! an [`EditError`] and changes nothing. Each edit is atomic: applied whole or not at all.
//!
//! # Undo
//!
//! The edits that change the active plan's board (`add`, `remove`, `place`, `swap`,
//! `place_summon`, `adjust_bonus`, `clear`) and a snapshot of the player's board
//! ([`crate::PlanStore::snapshot`]) can be undone, newest first, [`crate::UNDO_DEPTH`] deep; undo
//! restores the units, summons and +1 traits, not the name. The history belongs to the active plan
//! and is dropped when another plan becomes active (`new`, `save_as` of a saved plan, `load`,
//! `import`, `add_comp`, `delete` of the active plan, or a match ending,
//! [`crate::PlanStore::start_empty`]); the followed plan's waits while the player looks at a
//! snapshot. `rename` and `delete` of another plan can't
//! be undone and leave the history alone. Undo is itself an edit and bumps the revision. An
//! undoable edit that changes nothing (`clear` on an empty plan, a unit placed on its own hex) is
//! applied and bumps the revision but leaves no undo step. The history isn't saved: it starts
//! empty when the app starts.

use serde::{Deserialize, Serialize};

use crate::plan::{Hex, PlanState};
use crate::team_code::ImportReport;

/// The arguments of `planner_edit`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlannerEditArgs {
    pub expected_revision: u64,
    pub edit: PlanEdit,
}

/// A change to the plans. `index` is a position in the active plan's `units`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum PlanEdit {
    /// Adds a unit at the end of the active plan. With a hex, which must be on the board, the unit
    /// goes there, and a unit already standing on it steps aside to where auto-placement puts it
    /// (off the board only when the board is full). Refused when the plan already holds
    /// [`crate::MAX_COPIES`] of the unit. Without a hex, Rust places it: front-liners
    /// on rows 0 then 1 in [`crate::FRONT_FILL`] order, the rest on rows 3 then 2 in
    /// [`crate::BACK_FILL`] order, at the first free hex. A full side spills into the
    /// other side's rows; the unit is off the board only when the board is full. Who counts
    /// as a front-liner is [`crate::CatalogUnit::front_liner`]: tanks, melee fighters and
    /// assassins, and melee units of other or unknown roles.
    Add { unit_id: String, hex: Option<Hex> },
    /// Removes the unit at `index`; later units move up one.
    Remove { index: usize },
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
    /// Removes every unit and +1 trait from the active plan.
    Clear,
    /// Reverts the newest undoable edit (see the module docs).
    Undo,
    /// Makes a new empty plan, at the end of the list, and makes it active. Named, it's saved
    /// ([`crate::Plan::saved`]); without a name it's "New board", and isn't.
    New { name: Option<String> },
    /// Saves the active plan as `name`. One that is already saved stays as it is: a copy of it,
    /// board and +1 traits, goes at the end of the list and becomes active.
    SaveAs { name: String },
    /// Makes this plan active and the followed one, or, when it's the snapshot
    /// ([`crate::BOARD_PLAN`]), only active. As with every edit that leaves a plan, the one left
    /// goes from the list if it has no champions.
    Load { plan_id: String },
    /// Makes the active plan the followed one: the shop marks and the plan strip go by it. A
    /// snapshot becomes a "New board", so the next one can't take its place.
    Follow,
    /// Renames any plan, which saves it, even under the name it had.
    Rename { plan_id: String, name: String },
    /// Deletes any plan. When it was active, the plan now at its place in the list (or the one
    /// before it, if it was last) becomes active; deleting the only plan leaves a new empty one.
    Delete { plan_id: String },
    /// Makes a new plan from a team code (docs/team-codes.md), at the end of the list, and makes it
    /// active: the code's known units in slot order, each once, auto-placed. `code` is the pasted
    /// text, in which Rust finds the code ("Team code: 02…TFTSet19" works). Without a name, it's
    /// "Imported": Rust has no local clock, so a UI that wants the time in the name passes it. It
    /// isn't saved until the player names it. The outcome's [`EditReport::Import`] lists what was skipped.
    Import { code: String, name: Option<String> },
    /// Makes a new plan from a list of champions (a comp from the stats pack), at the end of the
    /// list, and makes it active: the known units in order, each at most [`crate::MAX_COPIES`]
    /// times, auto-placed as [`PlanEdit::Add`] places them. Ids the catalog lacks are skipped and
    /// listed in [`EditReport::AddComp`]; refused when none is known. Without a name, it's
    /// "Comp". It isn't saved until the player names it. `bonus_traits` are the traits of its emblems, as
    /// [`crate::Plan::bonus_traits`]; one with no emblem is dropped.
    AddComp {
        name: Option<String>,
        unit_ids: Vec<String>,
        #[serde(default)]
        bonus_traits: Vec<String>,
    },
}

/// What `planner_edit` returns when it applies an edit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EditOutcome {
    /// The state after the edit; the same as the `planner://state` event it also sends.
    pub state: PlanState,
    /// What the edit has to tell the user beyond the new state. `None` for most edits.
    pub report: Option<EditReport>,
}

/// News about an applied edit, for the UI that asked for it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum EditReport {
    /// Always sent for an applied [`PlanEdit::Import`].
    Import(ImportReport),
    /// Always sent for an applied [`PlanEdit::AddComp`].
    AddComp(AddCompReport),
}

/// What [`PlanEdit::AddComp`] put in the new plan.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AddCompReport {
    /// The units the new plan got, in order: at least one.
    pub added: Vec<String>,
    /// Ids the catalog lacks, or copies past the cap: skipped.
    pub skipped: Vec<String>,
}

/// Why `planner_edit` refused an edit. Nothing changed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EditErrorCode {
    /// `expected_revision` isn't the current revision: re-render from the latest state and
    /// let the user try again.
    StaleRevision,
    /// The unit id isn't in the catalog.
    UnknownUnit,
    /// `adjust_bonus`: the trait isn't in the catalog, or no emblem grants it.
    UnknownTrait,
    /// No plan has this id.
    UnknownPlan,
    /// An `index` is out of range, or `swap` got the same index twice.
    BadIndex,
    /// The hex is off the board.
    BadHex,
    /// Another unit stands on the hex.
    Occupied,
    /// The plan already holds [`crate::MAX_COPIES`] of that champion.
    TooManyCopies,
    /// `undo` with nothing to undo.
    NothingToUndo,
    /// A name that is empty after trimming, or longer than [`crate::MAX_NAME_CHARS`].
    BadName,
    /// `import`: no team code in the pasted text.
    NotACode,
    /// `import`: a code for another set, or an old-format (`01`) code. Planner ids are reused
    /// across sets, so it can't load. The message names the set.
    OtherSet,
    /// `import` or `add_comp`: no unit in it is in the catalog. A snapshot: no champion on the
    /// board could be told, or no board has been seen this match.
    NoKnownUnits,
}
