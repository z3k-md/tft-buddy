//! The team planner (docs/planner.md): the contract that crosses between the planner core,
//! the Vue planner, the overlay and the shop reader, and the core itself.
//!
//! - [`plan`]: plans, the hex board and the state the UI renders;
//! - [`edit`]: every change the UI can ask for, and why one is refused;
//! - [`store`]: [`PlanStore`], the plans and the only place they change;
//! - [`tabs`]: the open plans, and which are lit;
//! - [`arrange`](fn@arrange): where a whole team stands;
//! - [`disk`]: what `plans.json` holds, and [`Disk`], which keeps it;
//! - [`shop`]: what the shop reader sees;
//! - [`marks`]: which planned champions the shop marks, and the marks drawn over it;
//! - [`this_match`]: what's known of the match being played, and when the next one starts;
//! - [`collab`]: which champions have the Collab trait in it;
//! - [`holding`]: the champions the player has;
//! - [`strip`]: the plan strip, the lit plans' champions beside them;
//! - [`snapshot`]: the player's board copied into a plan, [`last_board`]: which one that is, and
//!   [`emblems`](mod@emblems): what's on it;
//! - [`team_code`]: the game's Team Planner codes, in and out.
//!
//! The types that reach the UI derive `TS`, and src/contract.ts is written from them
//! (src-tauri/src/contract.rs).
//!
//! **Only Rust writes plan state.** The UI sends a [`PlanEdit`] with the revision it last saw
//! and renders the [`PlanState`] it gets back (and every `planner://state` event). Search and
//! trait tallies run in TS over the [`buddy_set::Catalog`]; they never change a plan.
//!
//! Portable: no Tauri, no Windows, and only [`disk`] touches a file.

mod arrange;
mod board;
pub mod collab;
pub mod disk;
pub mod edit;
pub mod emblems;
mod hexes;
pub mod holding;
pub mod last_board;
pub mod marks;
pub mod plan;
mod repair;
pub mod shop;
mod shop_away;
pub mod snapshot;
pub mod store;
pub mod strip;
pub mod tabs;
pub mod team_code;
#[cfg(test)]
mod testing;
pub mod this_match;

pub use arrange::{Team, arrange};
pub use collab::{CollabPickArgs, CollabStatus};
pub use disk::{Disk, PLANS_FILE, PLANS_FORMAT, PlansFile};
pub use edit::{
    AddCompReport, EditError, EditErrorCode, EditOutcome, EditReport, PlanEdit, PlannerEditArgs,
    PreparedEdit, ReadyEdit,
};
pub use emblems::emblems;
pub use holding::{HeldChampion, Holding};
pub use last_board::{FieldedUnit, LastBoard, ToCopy};
pub use marks::{FRESH_MS, HOLD_MS, MARK_TTL_MS, ShopMark, ShopMarker, ShopMarks, Wanted};
pub use plan::{
    BACK_FILL, BOARD_COLS, BOARD_ROWS, FRONT_FILL, Hex, MAX_COPIES, MAX_NAME_CHARS, PLAN_SCHEMA,
    Plan, PlanSource, PlanState, PlanSummary, PlanSummon, PlanUnit,
};
pub use shop::{NormRect, ShopFrame, ShopSlot, SlotKind};
pub use snapshot::{BoardSeen, Copied, SnapshotOutcome};
pub use store::{PlanStore, UNDO_DEPTH};
pub use strip::{PlanStrip, StripRow, StripUnit};
pub use tabs::{FlagColor, Lit, MAX_LIT, MAX_TABS, Tab};
pub use team_code::{CODE_SLOTS, ExportRefusal, ImportReport, TeamCodeExport};
pub use this_match::{Change, DoneArgs, LastGame, Match, Said};
