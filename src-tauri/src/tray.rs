//! The tray icon, the app's only lasting presence outside the game: its menu opens the planner or
//! its Settings over TFT, or on the desk without it, and exits. The menu shows the chord.

use std::sync::Mutex;

use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{AppHandle, Emitter, Manager, Wry};

use crate::locks::lock;
use crate::status::Status;
use crate::windows;

const TRAY_ID: &str = "tft-buddy";
/// Sent to the panel after it opens from the tray's Settings item, so it opens its Settings.
pub const SETTINGS_EVENT: &str = "panel://settings";

/// The menu item that changes, and the chord it last showed.
struct Tray {
    open: MenuItem<Wry>,
    shown: Mutex<Option<String>>,
}

pub fn create(app: &AppHandle) -> tauri::Result<()> {
    let open = MenuItem::with_id(app, "open", "Open planner", true, None::<&str>)?;
    let settings = MenuItem::with_id(app, "settings", "Settings…", true, None::<&str>)?;
    let exit = MenuItem::with_id(app, "exit", "Exit TFT Buddy", true, None::<&str>)?;
    let separator = PredefinedMenuItem::separator(app)?;
    let menu = Menu::with_items(app, &[&open, &settings, &separator, &exit])?;
    let mut tray = TrayIconBuilder::with_id(TRAY_ID)
        .tooltip("TFT Buddy")
        .menu(&menu)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "open" => windows::open_panel(app),
            "settings" => open_settings(app),
            "exit" => app.exit(0),
            _ => {}
        });
    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    tray.build(app)?;
    app.manage(Tray {
        open,
        shown: Mutex::new(None),
    });
    Ok(())
}

/// Opens the panel over the game with its Settings showing.
pub fn open_settings(app: &AppHandle) {
    windows::open_panel(app);
    if windows::panel_open() {
        // After the panel's `opened`, which starts it at the planner.
        let _ = app.emit_to(windows::PANEL, SETTINGS_EVENT, ());
    }
}

/// Brings the menu in step with the status, when the chord changed.
pub fn update(app: &AppHandle, status: &Status) {
    let Some(tray) = app.try_state::<Tray>() else {
        return;
    };
    let mut shown = lock(&tray.shown);
    if shown.as_ref() == Some(&status.hotkey) {
        return;
    }
    // The chord shows as the item's accelerator text; the tray menu never claims its keys.
    let keys = (!status.hotkey.is_empty()).then_some(status.hotkey.as_str());
    let _ = tray.open.set_accelerator(keys);
    *shown = Some(status.hotkey.clone());
}
