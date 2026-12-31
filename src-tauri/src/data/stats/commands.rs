//! The commands the windows call for the stats. The ones that ask the ranked boards run on those in
//! memory, with nothing sent, and are refused with text while there are none.

use std::sync::Arc;

use buddy_link::{
    Boards, Breakdown, Builds, EmblemSplit, Explored, Filter, Finish, Fit, Levels, Table, Term,
};
use tauri::State;

use super::Stats;
use super::overview::StatsOverview;

#[tauri::command(rename_all = "snake_case")]
pub fn stats_overview(stats: State<'_, Arc<Stats>>) -> StatsOverview {
    let _span = buddy_perf::span("stats.overview");
    stats.overview()
}

/// The builds for one unit, holding `holding` (completed item ids); `None` with no pack.
#[tauri::command(rename_all = "snake_case")]
pub fn stats_builds(
    stats: State<'_, Arc<Stats>>,
    unit_id: String,
    holding: Vec<String>,
) -> Option<Builds> {
    let _span = buddy_perf::span("stats.builds");
    stats.builds(&unit_id, &holding)
}

/// `ask` of the ranked boards. Tens of milliseconds over every board, and a few hundred the first
/// time some artifact is asked about: off the threads that keep the panel moving.
pub(super) async fn on_boards<R: Send + 'static>(
    stats: &Stats,
    span: &'static str,
    ask: impl FnOnce(&Boards) -> R + Send + 'static,
) -> Result<R, String> {
    let loaded = stats.boards()?;
    tauri::async_runtime::spawn_blocking(move || {
        let _span = buddy_perf::span(span);
        ask(&loaded.boards)
    })
    .await
    .map_err(|e| e.to_string())
}

/// The boards to end on with Sona, the best for the match's Collab group first; `unit_ids` is empty
/// while it isn't known.
#[tauri::command(rename_all = "snake_case")]
pub fn stats_finishes(stats: State<'_, Arc<Stats>>, unit_ids: Vec<String>) -> Vec<Finish> {
    stats.finishes(&unit_ids)
}

/// Everything about the past ranked boards with all the player typed, at the final levels picked
/// (`None` for all).
#[tauri::command(rename_all = "snake_case")]
pub async fn stats_explore(
    stats: State<'_, Arc<Stats>>,
    terms: Vec<Term>,
    levels: Option<Levels>,
) -> Result<Explored, String> {
    on_boards(&stats, "stats.explore", move |boards| {
        boards.explore(&terms, levels.unwrap_or_default())
    })
    .await?
    .map_err(|e| e.to_string())
}

/// Everything on the past ranked boards the player's filters leave, at the final levels picked, for
/// Explorer to list.
#[tauri::command(rename_all = "snake_case")]
pub async fn stats_table(
    stats: State<'_, Arc<Stats>>,
    filters: Vec<Filter>,
    levels: Option<Levels>,
) -> Result<Table, String> {
    on_boards(&stats, "stats.table", move |boards| {
        boards.table(&filters, levels.unwrap_or_default())
    })
    .await?
    .map_err(|e| e.to_string())
}

/// What a champion would change on the board in the planner, by the past ranked boards that ended at
/// `levels`.
#[tauri::command(rename_all = "snake_case")]
pub async fn stats_fit(
    stats: State<'_, Arc<Stats>>,
    team: Vec<String>,
    unit_id: String,
    levels: Option<Levels>,
) -> Result<Fit, String> {
    on_boards(&stats, "stats.fit", move |boards| {
        boards.fit(&team, &unit_id, levels.unwrap_or_default())
    })
    .await
}

/// How the board in the planner placed in past ranked games, the best items on it and what would change
/// it; `None` when hardly anyone plays it.
#[tauri::command(rename_all = "snake_case")]
pub async fn stats_breakdown(
    stats: State<'_, Arc<Stats>>,
    unit_ids: Vec<String>,
    bonus_traits: Vec<String>,
) -> Result<Option<Breakdown>, String> {
    on_boards(&stats, "stats.breakdown", move |boards| {
        boards.breakdown(&unit_ids, &bonus_traits)
    })
    .await
}

/// Every comp's numbers with an emblem on the board, and without.
#[tauri::command(rename_all = "snake_case")]
pub async fn stats_emblem_split(stats: State<'_, Arc<Stats>>) -> Result<Vec<EmblemSplit>, String> {
    on_boards(&stats, "stats.emblem_split", Boards::emblem_split).await
}
