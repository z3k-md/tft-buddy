//! The commands the windows call on the planner.

use std::sync::Arc;

use buddy_planner::{
    BoardSeen, CollabPickArgs, CollabStatus, DoneArgs, EditError, EditErrorCode, EditOutcome, Hex,
    PlanState, PlannerEditArgs, SnapshotOutcome,
};
use buddy_set::Catalog;
use tauri::{AppHandle, State};

use super::Planner;
use crate::windows::panel;

#[tauri::command(rename_all = "snake_case")]
pub fn planner_state(planner: State<'_, Arc<Planner>>) -> PlanState {
    planner.state()
}

/// Rejects with an [`EditError`]; nothing changed then.
// Async, so the write to plans.json (a few ms) never runs on the main thread.
#[tauri::command(rename_all = "snake_case")]
pub async fn planner_edit(
    planner: State<'_, Arc<Planner>>,
    args: PlannerEditArgs,
) -> Result<EditOutcome, EditError> {
    planner.edit(args)
}

/// This game's Collab group as far as the game has shown it; `None` when the set has no known groups.
#[tauri::command(rename_all = "snake_case")]
pub fn planner_collab(planner: State<'_, Arc<Planner>>) -> Option<CollabStatus> {
    planner.collab()
}

/// The status after the pick.
#[tauri::command(rename_all = "snake_case")]
pub fn planner_collab_pick(
    planner: State<'_, Arc<Planner>>,
    args: CollabPickArgs,
) -> Option<CollabStatus> {
    planner.pick_collab(args)
}

/// The unit ids ticked off this match, sorted: the shop has stopped marking them.
#[tauri::command(rename_all = "snake_case")]
pub fn planner_done_list(planner: State<'_, Arc<Planner>>) -> Vec<String> {
    planner.done()
}

/// Ticks a champion off, or takes the tick back; the same list after it.
#[tauri::command(rename_all = "snake_case")]
pub fn planner_done(planner: State<'_, Arc<Planner>>, args: DoneArgs) -> Vec<String> {
    planner.set_done(args)
}

/// The board Snapshot would copy.
#[tauri::command(rename_all = "snake_case")]
pub fn planner_board(planner: State<'_, Arc<Planner>>) -> BoardSeen {
    planner.board()
}

/// Copies the board over the active plan, or into a new one when that's saved. Rejects with an
/// [`EditError`].
// Waits on a thread of its own, as the board may take a moment to stand still.
#[tauri::command(rename_all = "snake_case")]
pub async fn planner_snapshot(
    planner: State<'_, Arc<Planner>>,
) -> Result<SnapshotOutcome, EditError> {
    let planner = planner.inner().clone();
    tauri::async_runtime::spawn_blocking(move || planner.snapshot())
        .await
        .unwrap_or_else(|e| Err(EditError::new(EditErrorCode::NoKnownUnits, e.to_string())))
}

#[tauri::command(rename_all = "snake_case")]
pub fn planner_catalog(planner: State<'_, Arc<Planner>>) -> Catalog {
    (**planner.catalog()).clone()
}

/// Where each of these teams would stand as a new board, by its place in the list.
#[tauri::command(rename_all = "snake_case")]
pub async fn planner_arrange(
    planner: State<'_, Arc<Planner>>,
    teams: Vec<Vec<String>>,
) -> Result<Vec<Vec<Option<Hex>>>, String> {
    let _span = buddy_perf::span("planner.arrange");
    Ok(teams
        .into_iter()
        .map(|team| planner.arrange(team))
        .collect())
}

/// Hides the panel and gives TFT the focus back.
#[tauri::command(rename_all = "snake_case")]
pub fn planner_close(app: AppHandle) {
    panel::close_and_refocus(&app);
}

/// The floating button was clicked: open the panel, or close it.
#[tauri::command(rename_all = "snake_case")]
pub fn planner_toggle(app: AppHandle) {
    panel::toggle(&app);
}

/// A double-click on the panel's header: forget where it was dragged and put it back over the
/// board.
#[tauri::command(rename_all = "snake_case")]
pub fn planner_reset_spot(app: AppHandle) {
    panel::reset_spot(&app);
}
