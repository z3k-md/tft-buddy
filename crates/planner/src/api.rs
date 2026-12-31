//! The Tauri commands and events the planner speaks, with their arguments. The names are
//! mirrored in `src/planner/contract/types.ts`.
//!
//! The planner's commands are in `src-tauri/src/planner/commands.rs`; the app's others (status,
//! settings, art, the game text, the chord, quit) are in `src-tauri/src`, and
//! `src-tauri/src/lib.rs` registers them all. They're declared with
//! `#[tauri::command(rename_all = "snake_case")]`, so the UI passes arguments in snake_case, as
//! these types spell them.
//!
//! | Command | Arguments | Returns |
//! |---|---|---|
//! | `planner_state` | none | [`crate::PlanState`] |
//! | `planner_edit` | [`crate::PlannerEditArgs`] | [`crate::EditOutcome`], or rejects with [`crate::EditError`] |
//! | `planner_catalog` | none | [`buddy_set::Catalog`] |
//! | `planner_close` | none | nothing: hides the panel and gives TFT the focus back |
//! | `planner_toggle` | none | nothing: opens the panel, or closes it when it's open |
//! | `planner_reset_spot` | none | nothing: puts the panel back over the board, forgetting where it was dragged |
//! | `planner_collab` | none | [`crate::CollabStatus`], or null when the set has no known Collab groups |
//! | `planner_collab_pick` | [`crate::CollabPickArgs`] | [`crate::CollabStatus`] after the change, or null |
//! | `planner_done_list` | none | `Vec<String>`: the unit ids ticked off this match, sorted |
//! | `planner_done` | [`crate::DoneArgs`] | the same list after the change |
//! | `planner_board` | none | [`crate::BoardSeen`] |
//! | `planner_snapshot` | none | [`crate::SnapshotOutcome`], or rejects with [`crate::EditError`] |
//!
//! | Event | Payload | When |
//! |---|---|---|
//! | `planner://state` | [`crate::PlanState`] | after any change: edits, and `dirty` or `error` changing |
//! | `planner://marks` | [`crate::ShopMarks`] | when they change, now and then while they don't, and on a watchdog clear |
//! | `planner://collab` | [`crate::CollabStatus`] | when what the game has shown of its Collab group, or the player's pick, changes, and when a new game starts |
//! | `planner://done` | `Vec<String>` | when the champions ticked off change, a new match's empty list included |
//! | `planner://board` | [`crate::BoardSeen`] | when the board Snapshot would copy gains or loses a unit, and when it's forgotten as its match is over |
//! | `planner://strip` | [`crate::PlanStrip`] | when the plan strip changes or hides, and now and then while it shows |
//! | `planner://opened` | nothing | to the panel each time it opens, so it focuses and selects its search box |
//! | `planner://snapshot` | nothing | to the panel when the board chord opens it, so it takes a snapshot |

pub mod events {
    pub const STATE: &str = "planner://state";
    pub const MARKS: &str = "planner://marks";
    pub const COLLAB: &str = "planner://collab";
    pub const DONE: &str = "planner://done";
    pub const BOARD: &str = "planner://board";
    pub const STRIP: &str = "planner://strip";
    pub const OPENED: &str = "planner://opened";
    pub const CLOSED: &str = "planner://closed";
    pub const SNAPSHOT: &str = "planner://snapshot";
}
