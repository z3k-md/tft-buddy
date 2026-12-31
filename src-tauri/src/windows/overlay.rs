//! The overlay: a separate transparent window over the game that draws the shop marks. It's
//! never drawn inside the game, takes no clicks or focus, and Windows Graphics Capture of the
//! game window never sees it (docs/compliance.md).

use buddy_capture::ClientRect;
use tauri::AppHandle;

use crate::windows::native_window::all_of;
use crate::windows::popup::Popup;

pub const LABEL: &str = "overlay";

static POPUP: Popup = Popup::display(LABEL, "TFT Buddy overlay");

pub fn create(app: &AppHandle) -> tauri::Result<()> {
    POPUP.create(app, (640.0, 360.0))
}

/// Covers the game's client area with the overlay, or hides it (`None`).
pub fn follow(app: &AppHandle, client: Option<ClientRect>) {
    POPUP.follow(app, |_| client.map(all_of));
}
