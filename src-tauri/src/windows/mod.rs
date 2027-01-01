//! The windows over the game and how focus moves between them and TFT.
//!
//! All but the panel are [`popup`]s, never activated, so a click on one doesn't take the keyboard
//! from TFT. [`follow`]'s thread places them as the game moves, comes and goes:
//!
//! - [`overlay`]: click-through; draws the shop marks. Shown while the game is in front or the panel
//!   is open over it.
//! - [`strip`]: the lit plans as checklists. Shown when the overlay is, beneath the panel too. One
//!   that takes the keyboard from the panel gives it back.
//! - [`button`], [`ticks`] (the tick boxes on marked shop cards) and [`collab_badge`]: shown while the
//!   game is in front and the panel is closed.
//! - [`debug_panel`]: dev builds; the reader shows it.
//! - [`update_toast`]: the countdown to an update.
//!
//! The [`panel`] is the planner. A chord ([`hotkey`]) opens it on the plan as it is, another with the
//! player's board in the game copied in. It takes the keyboard while open; `Esc`, either chord, or a
//! click on the game closes it, and TFT has the keyboard back (`SetForegroundWindow`: window
//! management, never input). With no game it opens on the desk, and stays open until the player
//! closes it.

pub mod button;
pub mod collab_badge;
pub mod debug_panel;
pub mod follow;
pub mod hotkey;
pub mod native_window;
pub mod overlay;
pub mod panel;
mod popup;
mod spot;
pub mod strip;
pub mod ticks;
pub mod update_toast;

use buddy_capture::GameWindow;
use tauri::AppHandle;

use crate::status::Shared;
use crate::windows::native_window::Rect;

/// Builds the windows, hidden. The app does without one that fails.
pub fn create(app: &AppHandle) {
    for (what, made) in [
        ("overlay", overlay::create(app)),
        ("tick boxes", ticks::create(app)),
        ("plan strip", strip::create(app)),
        ("Collab badge", collab_badge::create(app)),
        ("button", button::create(app)),
        ("planner", panel::create(app)),
        ("debug panel", debug_panel::create(app)),
    ] {
        if let Err(e) = made {
            log::error!("couldn't create the {what}: {e}");
        }
    }
}

/// The game's client area while it's open and not minimized.
pub fn game_rect(shared: &Shared) -> Option<Rect> {
    shared.window().as_ref().and_then(client_area)
}

/// The window's client area, while it has one to cover.
fn client_area(game: &GameWindow) -> Option<Rect> {
    let shows = !game.minimized && game.client.width > 0 && game.client.height > 0;
    shows.then_some(game.client)
}
