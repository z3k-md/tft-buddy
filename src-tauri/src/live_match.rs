//! The live match, from whichever source knows it to the features that use it.
//!
//! This is the only place that says which source that is. The features (the plan strip, Snapshot and
//! the star log, through the planner) take a `buddy_match` state and know nothing of where it came from. The
//! shop marks don't come this way: the shop service reads the shop on every frame, for marks
//! that are never late, and hands the planner its own `ShopFrame` (`crate::service`).

use std::path::Path;
use std::sync::Arc;

use buddy_match::MatchSource;
use tauri::{AppHandle, Manager};

use crate::gamestate::ScreenSource;
use crate::planner::Planner;
use crate::status::Shared;
use crate::threads;

/// Follows the live match for the life of the app.
pub fn start(app: &AppHandle, cache_dir: &Path) {
    let planner = app.state::<Arc<Planner>>().inner().clone();
    let shared = app.state::<Arc<Shared>>().inner().clone();
    let source = ScreenSource::new(
        app.clone(),
        shared.clone(),
        planner.catalog().clone(),
        cache_dir,
    );
    threads::spawn("buddy-gamestate", "the game-state reader", move || {
        feed(source, &planner, &shared);
    });
}

/// Hands the planner everything `source` says of the match.
fn feed(mut source: impl MatchSource, planner: &Planner, shared: &Shared) {
    source.follow(&mut |state| {
        let show_strip = shared.settings().plan_strip && !crate::windows::panel_open();
        planner.match_state(state, show_strip);
    });
}
