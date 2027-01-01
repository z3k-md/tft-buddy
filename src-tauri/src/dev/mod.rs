//! What dev builds record to test and tune the app with, in `buddy_gamestate::dataset::collected`.

use std::sync::Arc;

use buddy_gamestate::dataset;
use tauri::AppHandle;

use crate::status::Shared;

pub mod panel_shots;
pub mod perf;
pub mod star_log;
pub mod usage;

/// Starts the panel's screenshots and the performance log, for the life of the app. Called on the
/// main thread.
pub fn start(app: &AppHandle, shared: &Arc<Shared>) {
    let Some(collected) = dataset::collected() else {
        log::warn!("dev: nowhere to record to");
        return;
    };
    panel_shots::start(app.clone(), collected.join(panel_shots::FOLDER));
    perf::start(app.clone(), shared.clone(), collected.join(perf::FOLDER));
}
