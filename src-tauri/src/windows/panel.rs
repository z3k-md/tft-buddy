//! The panel: the planner over the game, or with no game on the desk, centred on the primary monitor.
//! It's made hidden at start, so opening it is only a show and a focus. It takes the keyboard while
//! it's open; closing gives it back to TFT. Dragged by its header, it opens where it was left; a
//! double-click on the header puts it back over the board.

use std::sync::atomic::{AtomicIsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, WebviewWindow, WindowEvent};

use crate::events;
use crate::locks::lock;
use crate::settings::Spot;
use crate::status::Shared;
use crate::windows::native_window::{self, Rect, rect_at};
use crate::windows::spot::{self, centre_of, centred_at};
use crate::windows::{client_area, game_rect};

pub const LABEL: &str = "panel";

/// Its height as a share of the game's, and its width per unit of height. The page is laid out 728
/// pixels tall and zooms to fit (src/panel/fit.ts), so it looks the same at any size: a 1240×800
/// logical window on a 1440-pixel-tall game at 125%.
const HEIGHT: f64 = 0.694;
const ASPECT: f64 = 1.55;
/// Where its top goes, as a share of the game's height: over the board, clear of the top bar, with
/// room between it and the shop.
const TOP: f64 = 0.065;
/// Its size on the desk, in logical pixels.
const DESK_SIZE: (f64, f64) = (1240.0, 800.0);
/// After opening, focus may take a moment to land on the panel: don't read the game still being
/// in front as a click on it.
const OPEN_GRACE: Duration = Duration::from_millis(400);

/// The native handle, once the window exists; 0 before (and on Linux).
static HWND: AtomicIsize = AtomicIsize::new(0);
/// `None` while it's closed. Only the settings are locked under it.
static OPEN: Mutex<Option<Open>> = Mutex::new(None);

/// The open panel.
#[derive(Debug, Clone, Copy)]
pub struct Open {
    pub on: Surface,
    since: Instant,
    /// Where it was last put or dragged to.
    at: Rect,
}

impl Open {
    pub fn just_opened(&self) -> bool {
        self.since.elapsed() < OPEN_GRACE
    }
}

/// What the panel is open over. Its names are in the note an update leaves (`updates.rs`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Surface {
    Desk,
    Game,
}

/// Where the panel goes.
struct Place {
    on: Surface,
    at: Rect,
    /// Pixels to a point there, for a Mac.
    scale: f64,
}

/// Builds the panel, hidden.
pub fn create(app: &AppHandle) -> tauri::Result<()> {
    let window = native_window::floating(app, LABEL, "TFT Buddy planner")
        .inner_size(DESK_SIZE.0, DESK_SIZE.1)
        .build()?;
    let of = window.clone();
    window.on_window_event(move |event| match event {
        WindowEvent::Moved(to) => moved(of.app_handle(), native_window::moved_to(&of, *to)),
        // Alt+F4: the app has one, made at start.
        WindowEvent::CloseRequested { api, .. } => {
            api.prevent_close();
            close_and_refocus(of.app_handle());
        }
        _ => {}
    });
    if let Some(raw) = native_window::handle(&window) {
        native_window::keyboard_panel(&window);
        HWND.store(raw, Ordering::SeqCst);
    }
    Ok(())
}

fn raw() -> isize {
    HWND.load(Ordering::SeqCst)
}

fn shared(app: &AppHandle) -> Option<Arc<Shared>> {
    app.try_state::<Arc<Shared>>().map(|s| s.inner().clone())
}

/// The panel, while it's open.
pub fn opened() -> Option<Open> {
    *lock(&OPEN)
}

pub fn is_open() -> bool {
    opened().is_some()
}

/// It's open, and the game is still on screen beneath it.
pub fn is_over_game() -> bool {
    opened().is_some_and(|open| open.on == Surface::Game)
}

/// Its native handle, while it's open.
pub fn open_handle() -> Option<isize> {
    Some(raw()).filter(|&raw| raw != 0 && is_open())
}

pub fn has_keyboard() -> bool {
    native_window::has_keyboard(raw())
}

/// Whether it can open there yet: at the app's start its window comes first, and the game takes a
/// moment to be found.
pub fn is_ready(shared: &Shared, on: Surface) -> bool {
    raw() != 0 && (on == Surface::Desk || game_rect(shared).is_some())
}

/// Hides the panel and gives TFT the focus back.
#[tauri::command(rename_all = "snake_case")]
pub fn planner_close(app: AppHandle) {
    close_and_refocus(&app);
}

/// The floating button was clicked: open the panel, or close it.
#[tauri::command(rename_all = "snake_case")]
pub fn planner_toggle(app: AppHandle) {
    toggle(&app);
}

/// A double-click on the panel's header: forget where it was dragged and put it back over the board.
#[tauri::command(rename_all = "snake_case")]
pub fn planner_reset_spot(app: AppHandle) {
    reset_spot(&app);
}

/// Opens the panel, or closes it.
pub fn toggle(app: &AppHandle) {
    if is_open() {
        close_and_refocus(app);
    } else {
        open(app);
    }
}

/// As [`toggle`], opening with the player's board in the game. The planner page takes the snapshot,
/// and says how it went.
pub fn toggle_on_board(app: &AppHandle) {
    toggle(app);
    if is_open() {
        events::PLANNER_SNAPSHOT.send_to(app, LABEL, &());
    }
}

/// Shows the panel with the keyboard, over the game or, without one, on the desk.
pub fn open(app: &AppHandle) {
    let Some(shared) = shared(app) else { return };
    let Some(place) = place(app, &shared) else {
        return;
    };
    let Some(window) = app.get_webview_window(LABEL) else {
        return;
    };
    // Before it moves, so the move isn't read as the player's drag.
    *lock(&OPEN) = Some(Open {
        on: place.on,
        since: Instant::now(),
        at: place.at,
    });
    put(&window, &place);
    native_window::show_with_keyboard(&window, place.on);
    events::PLANNER_OPENED.send_to(app, LABEL, &());
}

/// Closes the panel and leaves the keyboard where it is. Returns what it was open over, if it was.
pub fn close(app: &AppHandle) -> Option<Surface> {
    let closed = lock(&OPEN).take()?;
    let closing = app.clone();
    let _ = app.run_on_main_thread(move || {
        // A chord handled there meanwhile has it open again.
        if !is_open()
            && let Some(window) = closing.get_webview_window(LABEL)
        {
            let _ = window.hide();
        }
    });
    Some(closed.on)
}

/// Closes the panel and, if it was over the game, gives TFT the keyboard back.
fn close_and_refocus(app: &AppHandle) {
    if close(app) == Some(Surface::Game)
        && let Some(game) = shared(app).and_then(|s| s.window())
    {
        native_window::focus(&game);
    }
}

/// The panel is about to go with the app: where it's open, for the next copy of the app to open it
/// there again. That copy may take the keyboard from this one.
pub fn hand_over() -> Option<Surface> {
    let open = opened()?;
    if has_keyboard() {
        native_window::hand_over_keyboard();
    }
    Some(open.on)
}

/// Forgets where the panel was dragged and, while it's open, puts it back over the board.
fn reset_spot(app: &AppHandle) {
    let Some(shared) = shared(app) else { return };
    if let Err(e) = shared.settings.update(|s| s.windows.panel_pos = None) {
        log::warn!("couldn't save the panel's spot: {e}");
    }
    if !is_open() {
        return;
    }
    let (Some(place), Some(window)) = (place(app, &shared), app.get_webview_window(LABEL)) else {
        return;
    };
    if let Some(open) = &mut *lock(&OPEN) {
        // The game may have started or closed since it opened.
        (open.on, open.at) = (place.on, place.at);
    }
    put(&window, &place);
}

fn put(window: &WebviewWindow, place: &Place) {
    native_window::set_scale(place.scale);
    native_window::move_to(window, place.at);
}

/// Over the game, the player's drag is kept; on the desk it isn't.
fn moved(app: &AppHandle, to: (i32, i32)) {
    let Some(shared) = shared(app) else { return };
    if let Some(open) = &mut *lock(&OPEN)
        && open.on == Surface::Game
    {
        spot::dragged(&shared, raw(), &mut open.at, to, |settings, client, at| {
            settings.windows.panel_pos = Some(centre_of(client, at));
        });
    }
}

/// Where the panel opens now.
fn place(app: &AppHandle, shared: &Shared) -> Option<Place> {
    let game = shared.window();
    if let Some((game, client)) = game.and_then(|g| client_area(&g).map(|client| (g, client))) {
        return Some(Place {
            on: Surface::Game,
            at: over_game(client, shared.settings.get().windows.panel_pos),
            scale: game.scale.into(),
        });
    }
    let monitor = app.primary_monitor().ok().flatten()?;
    let (pos, size, scale) = (monitor.position(), monitor.size(), monitor.scale_factor());
    let monitor = rect_at(pos.x, pos.y, size.width, size.height);
    Some(Place {
        on: Surface::Desk,
        at: on_desk(monitor, scale),
        scale,
    })
}

/// Where the panel goes over this client area. It scales with the game, narrower than the game on a
/// tall window. With no `spot` it's centred across the game over the board; at a spot, it's centred
/// there, kept inside the client area.
fn over_game(client: Rect, spot: Option<Spot>) -> Rect {
    let (gw, gh) = (f64::from(client.width), f64::from(client.height));
    let h = (gh * HEIGHT).min(gw * 0.96 / ASPECT);
    let (width, height) = ((h * ASPECT).round() as u32, h.round() as u32);
    if let Some(spot) = spot {
        return centred_at(client, spot, width, height);
    }
    let x = client.x + (client.width.saturating_sub(width) / 2) as i32;
    let y = client.y + ((gh * TOP) as i32).min(client.height.saturating_sub(height) as i32);
    rect_at(x, y, width, height)
}

/// Where the panel goes on a monitor: centred, and shrunk to fit a small one.
fn on_desk(monitor: Rect, scale: f64) -> Rect {
    let (w, h) = (DESK_SIZE.0 * scale, DESK_SIZE.1 * scale);
    let fit = (f64::from(monitor.width) * 0.9 / w)
        .min(f64::from(monitor.height) * 0.9 / h)
        .min(1.0);
    let (width, height) = ((w * fit).round() as u32, (h * fit).round() as u32);
    let x = monitor.x + (monitor.width.saturating_sub(width) / 2) as i32;
    let y = monitor.y + (monitor.height.saturating_sub(height) / 2) as i32;
    rect_at(x, y, width, height)
}

#[cfg(test)]
mod tests {
    use super::*;

    const RECT: Rect = rect_at(100, 50, 3440, 1440);

    #[test]
    fn the_panel_scales_with_the_game_and_leaves_the_shop_clear() {
        let at = over_game(RECT, None);
        let middle = 100 + (3440 - 1549) / 2;
        assert_eq!(at, rect_at(middle, 50 + 93, 1549, 999));
        // The shop starts at 1236/1440 of the height.
        assert!(93 + at.height < 1236);
        // A tall, narrow window: the width decides.
        let narrow = Rect {
            width: 1000,
            ..RECT
        };
        assert!(over_game(narrow, None).width <= 960);
    }

    #[test]
    fn a_dragged_panel_opens_where_it_was_left_inside_the_game() {
        // Dragged left and down, then opened again: the same spot.
        let dragged = Rect {
            x: 300,
            y: 400,
            ..over_game(RECT, None)
        };
        let spot = centre_of(RECT, dragged);
        assert_eq!(over_game(RECT, Some(spot)), dragged);
        // The same spot in a smaller game window: the same place, the panel scaled.
        let half = over_game(rect_at(0, 0, 1720, 720), Some(spot));
        assert_eq!((half.width, half.height), (775, 500));
        assert!((half.x - (300 - 100) / 2).abs() <= 1 && (half.y - (400 - 50) / 2).abs() <= 1);
        // Dragged half off the game: it opens back inside it.
        let off = Rect {
            x: 3000,
            y: -300,
            ..dragged
        };
        let back = over_game(RECT, Some(centre_of(RECT, off)));
        assert_eq!((back.x, back.y), (100 + 3440 - back.width as i32, 50));
    }

    #[test]
    fn on_the_desk_the_panel_is_centred_at_its_design_size_or_what_fits() {
        let main = on_desk(rect_at(0, 0, 2560, 1440), 1.25);
        assert_eq!(main, rect_at(505, 220, 1550, 1000));
        // A small monitor left of the main one: nine tenths of its height.
        let small = on_desk(rect_at(-1366, 100, 1366, 768), 1.0);
        assert_eq!(small, rect_at(-1219, 138, 1071, 691));
    }
}
