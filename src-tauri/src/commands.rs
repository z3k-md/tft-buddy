//! The app's own commands: status and settings. The planner's are in `planner/commands.rs`.

use std::sync::Arc;

use tauri::{AppHandle, Manager, State};

use crate::data::setpack::SetPacks;
use crate::data::stats::Stats;
use crate::events;
use crate::live::service::Service;
use crate::planner::Planner;
use crate::settings::{Settings, SettingsStore};
use crate::startup;
use crate::status::{Shared, Status};

pub(crate) type CommandResult<T> = Result<T, String>;

#[tauri::command]
pub fn get_status(shared: State<'_, Arc<Shared>>) -> Status {
    shared.status()
}

#[tauri::command]
pub fn get_settings(shared: State<'_, Arc<Shared>>) -> Settings {
    shared.settings.get()
}

#[tauri::command]
pub fn set_settings(
    app: AppHandle,
    shared: State<'_, Arc<Shared>>,
    packs: State<'_, Arc<SetPacks>>,
    stats: State<'_, Arc<Stats>>,
    settings: Settings,
) -> CommandResult<Settings> {
    if let Some(problem) = settings.problem() {
        return Err(problem);
    }
    let was = shared.settings.get().start_with_windows;
    let (old, settings) = startup::change_with(&app, was, settings.start_with_windows, || {
        save_settings(&shared.settings, |s| *s = settings.saved_over(s))
    })?;
    log::info!("settings changed: {settings:?}");
    send_status(&app, &shared);
    // None if the capture couldn't start: that's no reason to refuse the settings.
    if let Some(service) = app.try_state::<Service>() {
        service.settings_changed();
    }
    packs.settings_changed(&old.server, &settings.server);
    stats.settings_changed(&old.server, &settings.server);
    Ok(settings)
}

/// Turns the highlights on or off (the floating button's right-click, the switch and the flags in
/// the panel), saves it, and tells every window at once. Off trumps the boards' flags, which keep
/// what they were; on with none lit lights the board that's up. Returns the setting as saved.
#[tauri::command(rename_all = "snake_case")]
pub fn set_shop_marks(
    app: AppHandle,
    shared: State<'_, Arc<Shared>>,
    planner: State<'_, Arc<Planner>>,
    on: bool,
) -> CommandResult<bool> {
    save_settings(&shared.settings, |s| s.shop_marks = on)?;
    log::info!("shop marks {}", if on { "on" } else { "off" });
    if on {
        planner.light_active_if_none();
    } else {
        planner.clear_marks();
        planner.hide_strip();
    }
    send_status(&app, &shared);
    Ok(on)
}

/// [`SettingsStore::update`], for a command: a failed save is said in words.
pub(crate) fn save_settings(
    settings: &SettingsStore,
    change: impl FnOnce(&mut Settings),
) -> CommandResult<(Settings, Settings)> {
    settings
        .update(change)
        .map_err(|e| format!("couldn't save settings: {e}"))
}

/// Sends every window the status, at once after a setting changes.
fn send_status(app: &AppHandle, shared: &Shared) {
    events::STATUS.send(app, &shared.status());
}

/// Exits the app (the tray's Exit and the Settings page).
#[tauri::command]
pub fn quit(app: AppHandle) {
    app.exit(0);
}
