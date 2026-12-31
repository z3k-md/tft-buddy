//! The overlay: a separate transparent window over the game that draws the shop marks. It's
//! never drawn inside the game, takes no clicks or focus, and Windows Graphics Capture of the
//! game window never sees it (docs/compliance.md).

use std::sync::Mutex;

use tauri::{AppHandle, Manager};

use crate::locks::lock;
use crate::status::ClientRect;
use crate::windows::native_window;

pub const LABEL: &str = "overlay";

/// Where the overlay was last put; `None` while hidden.
static PLACED: Mutex<Option<ClientRect>> = Mutex::new(None);

/// Builds the overlay hidden; [`update`] shows it over the game.
pub fn create(app: &AppHandle) -> tauri::Result<()> {
    let window = native_window::floating(app, LABEL, "overlay", "TFT Buddy overlay")
        .focusable(false)
        .inner_size(640.0, 360.0)
        .build()?;
    native_window::click_through(&window)
}

/// Covers the game's client area with the overlay, or hides it (`None`). Called on every
/// follow tick; it only touches the window when something changed.
pub fn update(app: &AppHandle, wanted: Option<ClientRect>) {
    let mut placed = lock(&PLACED);
    let previous = *placed;
    if wanted == previous {
        return;
    }
    *placed = wanted;
    drop(placed);

    let Some(window) = app.get_webview_window(LABEL) else {
        return;
    };
    let Some(hwnd) = native_window::handle(&window) else {
        return;
    };
    // Shown straight through Windows, so Tauri still believes the window is hidden.
    let target = wanted.map(|r| (r.x, r.y, r.width, r.height));
    native_window::put(app, hwnd, target);
}
