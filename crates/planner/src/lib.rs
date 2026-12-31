//! The team planner (docs/planner.md): the contract that crosses between the planner core,
//! the Vue planner, the overlay and the shop reader, and the core itself.
//!
//! - [`catalog`]: units, traits and items, built from a set pack ([`Catalog::from_setpack`]);
//! - [`plan`]: plans, the hex board and the state the UI renders;
//! - [`edit`]: every change the UI can ask for, and why one is refused;
//! - [`store`]: [`PlanStore`], the reducer over edits, undo, auto-placement and `plans.json`;
//! - [`shop`]: what the shop reader sees, which planned champions it marks ([`Wanted`]), the
//!   marks drawn over it, and [`ShopMatcher`];
//! - [`shop_names`]: the units a shop card's name stands for;
//! - [`this_match`]: what's known of the match being played, and when the next one starts;
//! - [`star_up`]: which card was bought and which champion that starred up, for the game-state
//!   reader's units and dev builds' star log only;
//! - [`strip`]: the plan strip, which of the lit plans' champions the player has;
//! - [`team_code`]: the game's Team Planner codes, in and out;
//! - [`api`]: the Tauri commands and events, and the events' names.
//!
//! Every contract type is mirrored by hand in `src/planner/contract/types.ts`, and the JSON
//! fixtures in `tests/fixtures/` are parsed by both sides, so a change here that isn't made there
//! fails a test. The JSON is snake_case; enums with data are internally tagged with `kind`; plain
//! enums are snake_case strings. `Option` fields are always present and `null` when empty.
//!
//! **Only Rust writes plan state.** The UI sends a [`PlanEdit`] with the revision it last saw
//! and renders the [`PlanState`] it gets back (and every `planner://state` event). Search and
//! trait tallies run in TS over the [`Catalog`]; they never change a plan.
//!
//! Portable: no Tauri, no Windows. Builds and tests on Linux.

pub mod api;
mod arrange;
mod board;
pub mod catalog;
pub mod collab;
pub mod edit;
mod names;
pub mod plan;
pub mod shop;
pub mod shop_names;
pub mod snapshot;
pub mod star_up;
pub mod store;
pub mod strip;
pub mod tabs;
pub mod team_code;
pub mod this_match;

pub use arrange::{Team, arrange};
pub use catalog::{
    CLASSES, Catalog, CatalogItem, CatalogSummon, CatalogTrait, CatalogUnit, DUMMIES, ItemKind,
    LOBBY_DEPENDENT, ORIGINS, Role, SUMMONS, TOWER, TraitKind, is_dummy,
};
pub use collab::{CollabGroups, CollabPickArgs, CollabStatus};
pub use edit::{
    AddCompReport, EditError, EditErrorCode, EditOutcome, EditReport, PlanEdit, PlannerEditArgs,
};
pub use plan::{
    BACK_FILL, BOARD_COLS, BOARD_ROWS, FRONT_FILL, Hex, MAX_COPIES, MAX_NAME_CHARS, PLAN_SCHEMA,
    Plan, PlanSource, PlanState, PlanSummary, PlanSummon, PlanUnit,
};
pub use shop::{
    DoneArgs, FRESH_MS, HOLD_MS, MARK_TTL_MS, MIN_CONFIDENCE, MarkHold, NormRect, SHOP_SLOTS,
    ShopFrame, ShopMark, ShopMarks, ShopMatcher, ShopSlot, SlotKind, Wanted, match_shop,
};
pub use shop_names::ShopNames;
pub use snapshot::{
    BoardNow, BoardSeen, Copied, FieldedUnit, HeldChampion, LastBoard, Listed, SnapshotOutcome,
    ToCopy, emblems,
};
pub use star_up::{Buy, StarUp, StarWatch, Stars};
pub use store::{PLANS_FILE, PLANS_FORMAT, PendingWrite, PlanStore, PlansFile, UNDO_DEPTH};
pub use strip::{HeldUnit, Holding, PlanStrip, StripRow, StripUnit};
pub use tabs::{FlagColor, MAX_LIT, MAX_TABS, Tab};
pub use team_code::{CODE_SLOTS, ExportRefusal, ImportReport, TeamCodeExport};
pub use this_match::{LastGame, Match, Said};
