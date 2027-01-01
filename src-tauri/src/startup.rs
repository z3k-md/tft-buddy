//! Starting when the player signs in, so the button is there whenever TFT is and updates arrive on
//! their own. An installed build turns it on once; after that only the Settings switch changes it, so
//! turning it off in Task Manager (or a Mac's Login Items) sticks. Dev builds leave it alone: they'd
//! register the dev exe.

use tauri::AppHandle;
use tauri_plugin_autostart::ManagerExt;

use crate::DEV;
use crate::commands::CommandResult;
use crate::settings::SettingsStore;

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

/// Has the system do what the setting says as `save` saves it: both change, or neither.
pub fn change_with<T>(
    app: &AppHandle,
    was: Option<bool>,
    wanted: Option<bool>,
    save: impl FnOnce() -> CommandResult<T>,
) -> CommandResult<T> {
    match wanted.filter(|_| !DEV && wanted != was) {
        Some(on) => both(on, |on| set(app, on), save),
        None => save(),
    }
}

fn both<T>(
    on: bool,
    set: impl Fn(bool) -> CommandResult<()>,
    save: impl FnOnce() -> CommandResult<T>,
) -> CommandResult<T> {
    set(on)?;
    save().inspect_err(|_| {
        if let Err(e) = set(!on) {
            log::warn!("{e}");
        }
    })
}

fn set(app: &AppHandle, on: bool) -> CommandResult<()> {
    let autostart = app.autolaunch();
    let done = if on {
        autostart.enable()
    } else {
        autostart.disable()
    };
    done.map_err(|e| format!("couldn't change starting when you sign in: {e}"))
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::*;

    #[test]
    fn it_changes_with_the_setting_or_not_at_all() {
        let started = Cell::new(true);
        let set = |on| {
            started.set(on);
            Ok(())
        };
        assert!(both(false, set, || Err::<(), _>("no room".into())).is_err());
        assert!(started.get());
        both(false, set, || Ok(())).unwrap();
        assert!(!started.get());

        let refused = both(
            true,
            |_| Err("no".into()),
            || -> CommandResult<()> { panic!("saved what the system refused") },
        );
        assert!(refused.is_err());
    }
}
