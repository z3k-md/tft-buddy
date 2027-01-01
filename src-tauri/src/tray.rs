//! The tray icon, the app's only lasting presence outside the game: its menu opens the planner or
//! its Settings over TFT, or on the desk without it, and exits. The menu shows the chord. Should it
//! fail, starting the app again opens the planner, whose Settings exits too.

use std::sync::Mutex;

use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{AppHandle, Manager, Wry};

use crate::events;
use crate::locks::lock;
use crate::status::Status;
use crate::windows::panel;

const TRAY_ID: &str = "tft-buddy";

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
            "open" => panel::open(app),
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
fn open_settings(app: &AppHandle) {
    panel::open(app);
    if panel::is_open() {
        // After the panel's `opened`, which starts it at the planner.
        events::PANEL_SETTINGS.send_to(app, panel::LABEL, &());
    }
}

/// Brings the menu in step with the status, when the chord changed.
pub fn update(app: &AppHandle, status: &Status) {
    let Some(tray) = app.try_state::<Tray>() else {
        return;
    };
    let keys = &status.hotkey.keys;
    let mut shown = lock(&tray.shown);
    if shown.as_ref() == Some(keys) {
        return;
    }
    // The chord shows as the item's accelerator text; the tray menu never claims its keys.
    let _ = tray
        .open
        .set_accelerator((!keys.is_empty()).then_some(keys));
    *shown = Some(keys.clone());
}
