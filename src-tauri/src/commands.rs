//! The app's own commands: status and settings. The planner's are in `planner/mod.rs`.

use std::sync::Arc;

use tauri::{AppHandle, Emitter, Manager, State};

use crate::service::Service;
use crate::settings::Settings;
use crate::status::{STATUS_EVENT, Shared, Status};

pub(crate) type CommandResult<T> = Result<T, String>;

#[tauri::command]
pub fn get_status(shared: State<'_, Arc<Shared>>) -> Status {
    shared.status()
}

#[tauri::command]
pub fn get_settings(shared: State<'_, Arc<Shared>>) -> Settings {
    shared.settings()
}

#[tauri::command]
pub fn set_settings(
    app: AppHandle,
    shared: State<'_, Arc<Shared>>,
    service: State<'_, Service>,
    settings: Settings,
) -> CommandResult<Settings> {
    if let Some(problem) = settings.problem() {
        return Err(problem);
    }
    crate::startup::settings_changing(&app, &shared.settings(), &settings)?;
    let (old, settings) = save_settings(&shared, |current| settings.saved_over(current))?;
    log::info!("settings changed: {settings:?}");
    send_status(&app, &shared);
    service.settings_changed();
    if let Some(packs) = app.try_state::<Arc<crate::setpack::SetPacks>>() {
        crate::setpack::settings_changed(&packs, &old.server, &settings.server);
    }
    if let Some(stats) = app.try_state::<Arc<crate::stats::Stats>>() {
        stats.settings_changed(&old.server, &settings.server);
    }
    Ok(settings)
}

/// Turns the shop marks on or off (the floating button's right-click, the switch in the panel's
/// header, Settings), saves it, and tells every window at once. Returns the setting as saved.
#[tauri::command(rename_all = "snake_case")]
pub fn set_shop_marks(
    app: AppHandle,
    shared: State<'_, Arc<Shared>>,
    on: bool,
) -> CommandResult<bool> {
    save_settings(&shared, |current| Settings {
        shop_marks: on,
        ..current.clone()
    })?;
    log::info!("shop marks {}", if on { "on" } else { "off" });
    if !on && let Some(planner) = app.try_state::<Arc<crate::planner::Planner>>() {
        planner.clear_marks();
    }
    send_status(&app, &shared);
    Ok(on)
}

/// Saves the settings `change` makes from the ones in use and puts them to use; a failed save
/// changes nothing. Returns the settings before and after.
fn save_settings(
    shared: &Shared,
    change: impl FnOnce(&Settings) -> Settings,
) -> CommandResult<(Settings, Settings)> {
    shared
        .update_settings(change)
        .map_err(|e| format!("couldn't save settings: {e}"))
}

/// Sends every window the status, at once after a setting changes.
fn send_status(app: &AppHandle, shared: &Shared) {
    let _ = app.emit(STATUS_EVENT, shared.status());
}

/// Exits the app (the tray's Exit and the Settings page).
#[tauri::command]
pub fn quit(app: AppHandle) {
    app.exit(0);
}
