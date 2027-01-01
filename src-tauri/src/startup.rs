//! Starting when the player signs in, so the button is there whenever TFT is and updates arrive on
//! their own. An installed build turns it on once; after that only the Settings switch changes it, so
//! turning it off in Task Manager (or a Mac's Login Items) sticks. Dev builds leave it alone: they'd
//! register the dev exe.

use tauri::AppHandle;
use tauri_plugin_autostart::ManagerExt;

use crate::DEV;
use crate::settings::{Settings, SettingsStore};

/// Turns it on the first time an installed build runs.
pub fn first_run(app: &AppHandle, settings: &SettingsStore) {
    if DEV || settings.get().start_with_windows.is_some() {
        return;
    }
    if settings.is_damaged() {
        // No first run: the player may have turned it off, which the system still knows.
        match app.autolaunch().is_enabled() {
            Ok(on) => settings.update_unsaved(|s| s.start_with_windows = Some(on)),
            Err(e) => log::warn!("couldn't tell whether TFT Buddy starts when you sign in: {e}"),
        }
        return;
    }
    if let Err(e) = set(app, true) {
        log::warn!("{e}");
        return;
    }
    if let Err(e) = settings.update(|s| s.start_with_windows = Some(true)) {
        log::warn!("couldn't save that TFT Buddy starts with Windows: {e}");
    }
}

/// Settings is saving `new` over `old`.
pub fn settings_changing(app: &AppHandle, old: &Settings, new: &Settings) -> Result<(), String> {
    match new.start_with_windows {
        Some(on) if !DEV && old.start_with_windows != Some(on) => set(app, on),
        _ => Ok(()),
    }
}

fn set(app: &AppHandle, on: bool) -> Result<(), String> {
    let autostart = app.autolaunch();
    let done = if on {
        autostart.enable()
    } else {
        autostart.disable()
    };
    done.map_err(|e| format!("couldn't change starting when you sign in: {e}"))
}
