//! The windows over the game and how focus moves between them and TFT.
//!
//! - **overlay** (`overlay.rs`): click-through, never focused; draws the shop marks. Shown over
//!   the game's client area while the game is in front or the panel is open over it. It stays
//!   up as the panel opens, so it stays beneath the panel.
//! - **strip** (`strip.rs`): the lit plans as checklists. Shown when the overlay is, beneath the
//!   panel too, but it takes clicks and drags as the button does. One that takes the keyboard from
//!   the panel gives it back.
//! - **button**: a small round TFT Buddy button over the game. Clickable but never activated
//!   (`WS_EX_NOACTIVATE`), so clicking it doesn't take the keyboard from TFT; dragged anywhere,
//!   its spot remembered as fractions of the client area. Shown while the game is in front and
//!   the panel is closed.
//! - **ticks** (`ticks.rs`): the tick boxes on marked shop cards. Clickable like the button, and
//!   shown when it is. So is the **Collab badge** (`collab_badge.rs`), which can be dragged as the
//!   button can.
//! - **panel**: the planner over the game. Created hidden at start so opening it is only a
//!   show and a focus. A chord opens it on the plan as it is, another with the player's board in
//!   the game copied in. It takes the keyboard while open; `Esc`, either chord, or a click on the
//!   game closes it, and closing gives TFT the keyboard back (`SetForegroundWindow`:
//!   window management, never input). Dragged by its header, its spot is remembered as the
//!   button's is; a double-click on the header puts it back over the board.
//!
//! One thread follows the game every [`FOLLOW_EVERY`]: it places the overlay and the button,
//! closes the panel when the player clicks the game or goes to another app, and arms the
//! chords only while TFT or the panel is in front (a registered chord takes its keys from every
//! app).
//!
//! With no game the panel opens on the desk, centred on the primary monitor at its design size, and
//! stays open until the player closes it.

pub mod collab_badge;
pub mod hotkey;
pub mod native_window;
pub mod overlay;
pub mod stats_window;
pub mod strip;
pub mod ticks;
pub mod update_toast;

use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use buddy_planner::api::events;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, WebviewWindow};

use crate::locks::lock;
use crate::settings::{Settings, Spot};
use crate::status::{ClientRect, Shared, now_ms};
use hotkey::{Hotkey, Opens};
use native_window::{Placed, Rect};

pub const BUTTON: &str = "button";
pub const PANEL: &str = "panel";

/// The button's size as a share of the game's height. The game's UI scales with its height, so
/// this keeps the hex level with the game's own buttons beside it (the Team Planner's, the
/// settings cog) at any resolution: 89 pixels on a 1440-pixel-tall game.
const BUTTON_SHARE: f64 = 0.062;
/// The panel's height as a share of the game's, and its width per unit of height. The page is
/// laid out 728 pixels tall and zooms to fit (src/panel/design.ts), so it looks the same at
/// any size: a 1240×800 logical window on a 1440-pixel-tall game at 125%.
const PANEL_HEIGHT: f64 = 0.694;
const PANEL_ASPECT: f64 = 1.55;
/// Where the panel's top goes, as a share of the game's height: over the board, clear of the
/// top bar, with room between it and the shop.
const PANEL_TOP: f64 = 0.065;
/// Its initial size, in logical pixels, before it first opens over the game.
const PANEL_W: f64 = 1240.0;
const PANEL_H: f64 = 800.0;
/// How often the windows follow the game.
const FOLLOW_EVERY: Duration = Duration::from_millis(50);
/// After opening, focus may take a moment to land on the panel: don't read the game still being
/// in front as a click on it.
const OPEN_GRACE_MS: u64 = 400;

static PANEL_OPEN: AtomicBool = AtomicBool::new(false);
/// The open panel is on the desk, not over the game.
static PANEL_ON_DESK: AtomicBool = AtomicBool::new(false);
static OPENED_AT: AtomicU64 = AtomicU64::new(0);
/// The panel's native handle, once it exists; 0 before (and on Linux).
static PANEL_HWND: AtomicIsize = AtomicIsize::new(0);
/// The button's, likewise: kept, because asking Tauri for it on every follow tick wakes the main
/// thread and waits on it.
static BUTTON_HWND: AtomicIsize = AtomicIsize::new(0);
/// Where the button was last put (physical), so its own moves aren't read as drags, and when it
/// was last raised.
static BUTTON_PLACED: Mutex<Placed> = Mutex::new(Placed::new());
/// Where the panel was last put (physical), so its own moves aren't read as drags.
static PANEL_PLACED: Mutex<Option<Rect>> = Mutex::new(None);
/// A window's spot changed by a drag and isn't saved yet; when the drag last
/// moved it.
static SPOT_DIRTY_AT: AtomicU64 = AtomicU64::new(0);

pub fn panel_open() -> bool {
    PANEL_OPEN.load(Ordering::SeqCst)
}

/// The panel is open over the game (not on the desk): the game is still on screen beneath it.
pub fn panel_over_game() -> bool {
    panel_open() && !PANEL_ON_DESK.load(Ordering::SeqCst)
}

/// The panel's native handle, while it's open.
pub fn open_panel_handle() -> Option<isize> {
    let raw = PANEL_HWND.load(Ordering::SeqCst);
    (panel_open() && raw != 0).then_some(raw)
}

/// The panel has the keyboard.
fn panel_has_focus() -> bool {
    native_window::has_keyboard(PANEL_HWND.load(Ordering::SeqCst))
}

/// Builds the button and the panel, hidden.
pub fn create(app: &AppHandle) -> tauri::Result<()> {
    let button = native_window::floating(app, BUTTON, "button", "TFT Buddy")
        .focusable(false)
        .inner_size(BUTTON_SHARE * 1440.0, BUTTON_SHARE * 1440.0)
        .build()?;
    if let Some(raw) = native_window::handle(&button) {
        native_window::popup(raw, false);
        native_window::keep_drags_inside(raw);
        BUTTON_HWND.store(raw, Ordering::SeqCst);
    }

    let panel = native_window::floating(app, PANEL, "panel", "TFT Buddy planner")
        .inner_size(PANEL_W, PANEL_H)
        .build()?;
    if let Some(raw) = native_window::handle(&panel) {
        native_window::keyboard_panel(raw);
        PANEL_HWND.store(raw, Ordering::SeqCst);
    }
    Ok(())
}

fn shared(app: &AppHandle) -> Option<Arc<Shared>> {
    app.try_state::<Arc<Shared>>().map(|s| s.inner().clone())
}

/// The game's client area while it's open and not minimized.
pub fn game_rect(shared: &Shared) -> Option<ClientRect> {
    shared
        .game()
        .filter(|g| !g.minimized && g.client.width > 0 && g.client.height > 0)
        .map(|g| g.client)
}

pub fn toggle_panel(app: &AppHandle) {
    if panel_open() {
        close_panel(app, true);
    } else {
        open_panel(app);
    }
}

/// As [`toggle_panel`], opening with the player's board in the game. The planner page takes the
/// snapshot, and says how it went.
pub fn toggle_board(app: &AppHandle) {
    toggle_panel(app);
    if panel_open() {
        let _ = app.emit_to(PANEL, events::SNAPSHOT, ());
    }
}

/// Shows the panel with the keyboard, over the game or, without one, on the desk.
pub fn open_panel(app: &AppHandle) {
    let Some(shared) = shared(app) else { return };
    let Some((area, on_desk)) = panel_area(app, &shared) else {
        return;
    };
    let Some(window) = app.get_webview_window(PANEL) else {
        return;
    };
    put_panel(app, &window, area);
    OPENED_AT.store(now_ms(), Ordering::SeqCst);
    PANEL_ON_DESK.store(on_desk, Ordering::SeqCst);
    PANEL_OPEN.store(true, Ordering::SeqCst);
    let raw = PANEL_HWND.load(Ordering::SeqCst);
    native_window::show_with_keyboard(app, &window, raw, on_desk);
    let _ = app.emit_to(PANEL, events::OPENED, ());
}

/// Where an open panel is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PanelOn {
    Desk,
    Game,
}

/// The open panel is about to close with the app: where it is, for [`panel_ready`] to open it
/// there again. The next copy of the app may take the keyboard from this one.
pub fn hand_over_panel() -> Option<PanelOn> {
    if !panel_open() {
        return None;
    }
    if panel_has_focus() {
        native_window::hand_over_keyboard();
    }
    Some(if panel_over_game() {
        PanelOn::Game
    } else {
        PanelOn::Desk
    })
}

/// Whether the panel can open there yet: at the app's start its window comes first, and the game
/// takes a moment to be found.
pub fn panel_ready(shared: &Shared, on: PanelOn) -> bool {
    PANEL_HWND.load(Ordering::SeqCst) != 0 && (on == PanelOn::Desk || game_rect(shared).is_some())
}

/// Where the panel opens, and whether that's on the desk: over the game at its spot, or with no
/// game, on the desk.
fn panel_area(app: &AppHandle, shared: &Shared) -> Option<(Rect, bool)> {
    match game_rect(shared) {
        Some(rect) => Some((panel_rect(rect, shared.settings().panel_pos), false)),
        None => desk_rect(app).map(|area| (area, true)),
    }
}

/// Moves and sizes the panel, noting where, so the move isn't read as the player's drag.
fn put_panel(app: &AppHandle, window: &WebviewWindow, rect: Rect) {
    *lock(&PANEL_PLACED) = Some(rect);
    native_window::move_to(app, window, PANEL_HWND.load(Ordering::SeqCst), rect);
}

/// Where the panel goes over this client area: (x, y, width, height) in physical pixels. It
/// scales with the game, narrower than the game on a tall window. With no `spot` it's centred
/// across the game over the board; at a spot, it's centred there, kept inside the client area.
fn panel_rect(rect: ClientRect, spot: Option<Spot>) -> Rect {
    let (gw, gh) = (rect.width as f64, rect.height as f64);
    let h = (gh * PANEL_HEIGHT).min(gw * 0.96 / PANEL_ASPECT);
    let w = h * PANEL_ASPECT;
    let (w, h) = (w.round() as u32, h.round() as u32);
    let (x, y) = match spot {
        Some(spot) => centred_at(rect, spot, w, h),
        None => (
            rect.x + (rect.width.saturating_sub(w) / 2) as i32,
            rect.y + ((gh * PANEL_TOP) as i32).min(rect.height.saturating_sub(h) as i32),
        ),
    };
    (x, y, w, h)
}

/// The top-left that puts a `w`×`h` window's centre at `spot`, kept inside the client area.
pub fn centred_at(rect: ClientRect, spot: Spot, w: u32, h: u32) -> (i32, i32) {
    let cx = rect.x as f64 + spot.x as f64 * rect.width as f64;
    let cy = rect.y as f64 + spot.y as f64 * rect.height as f64;
    let max_x = (rect.x + rect.width as i32 - w as i32).max(rect.x);
    let max_y = (rect.y + rect.height as i32 - h as i32).max(rect.y);
    let x = ((cx - w as f64 / 2.0).round() as i32).clamp(rect.x, max_x);
    let y = ((cy - h as f64 / 2.0).round() as i32).clamp(rect.y, max_y);
    (x, y)
}

/// The spot of a window at `(x, y, w, h)`: its centre as fractions of the client area.
pub fn spot_of(rect: ClientRect, (x, y, w, h): Rect) -> Spot {
    let cx = x as f64 + w as f64 / 2.0 - rect.x as f64;
    let cy = y as f64 + h as f64 / 2.0 - rect.y as f64;
    Spot {
        x: (cx / rect.width as f64).clamp(0.0, 1.0) as f32,
        y: (cy / rect.height as f64).clamp(0.0, 1.0) as f32,
    }
}

/// The panel moved. A move to anywhere but where we last put it is the player's drag: over the
/// game, the new spot is remembered (and saved once the drag settles); on the desk it isn't.
pub fn panel_moved(app: &AppHandle, x: i32, y: i32) {
    let Some(shared) = shared(app) else { return };
    let mut placed = lock(&PANEL_PLACED);
    let Some((px, py, w, h)) = *placed else {
        return;
    };
    let raw = PANEL_HWND.load(Ordering::SeqCst);
    if !native_window::dragged(raw, (px, py), (x, y)) || PANEL_ON_DESK.load(Ordering::SeqCst) {
        return;
    }
    let Some(rect) = game_rect(&shared) else {
        return;
    };
    let dragged = (x, y, w, h);
    *placed = Some(dragged);
    drop(placed);
    let spot = spot_of(rect, dragged);
    remember_spot(&shared, |s| s.panel_pos = Some(spot));
}

/// Forgets the panel's dragged spot and, while it's open, puts it back over the board.
pub fn reset_panel_spot(app: &AppHandle) {
    let Some(shared) = shared(app) else { return };
    if let Err(e) = shared.update_settings(|s| s.panel_pos = None) {
        log::warn!("couldn't save the panel's spot: {e}");
    }
    if !panel_open() {
        return;
    }
    if let (Some((area, on_desk)), Some(window)) =
        (panel_area(app, &shared), app.get_webview_window(PANEL))
    {
        put_panel(app, &window, area);
        // The game may have started or closed since it opened.
        PANEL_ON_DESK.store(on_desk, Ordering::SeqCst);
    }
}

/// Where the panel goes with no game: its design size, centred on the primary monitor and shrunk
/// to fit a smaller one.
fn desk_rect(app: &AppHandle) -> Option<Rect> {
    let monitor = app.primary_monitor().ok().flatten()?;
    let (pos, size, scale) = (monitor.position(), monitor.size(), monitor.scale_factor());
    native_window::set_scale(scale);
    let fit = (size.width as f64 * 0.9 / (PANEL_W * scale))
        .min(size.height as f64 * 0.9 / (PANEL_H * scale))
        .min(1.0);
    let w = (PANEL_W * scale * fit).round() as u32;
    let h = (PANEL_H * scale * fit).round() as u32;
    let x = pos.x + (size.width.saturating_sub(w) / 2) as i32;
    let y = pos.y + (size.height.saturating_sub(h) / 2) as i32;
    Some((x, y, w, h))
}

/// Hides the panel; with `refocus`, gives TFT the keyboard back.
pub fn close_panel(app: &AppHandle, refocus: bool) {
    if !PANEL_OPEN.swap(false, Ordering::SeqCst) {
        return;
    }
    if let Some(window) = app.get_webview_window(PANEL) {
        let _ = window.hide();
    }
    let _ = app.emit_to(PANEL, events::CLOSED, ());
    if refocus && let Some(game) = shared(app).and_then(|s| s.window()) {
        native_window::focus(&game);
    }
}

/// Where the button goes for this client area: its centre at the remembered fractions, kept
/// inside the client area.
fn button_rect(rect: ClientRect, pos: Spot) -> Rect {
    let size = (BUTTON_SHARE * rect.height as f64).round() as u32;
    let (x, y) = centred_at(rect, pos, size, size);
    (x, y, size, size)
}

/// The button moved. A move to anywhere but where we last put it is the player's drag: the
/// new spot is remembered (and saved once the drag settles).
pub fn button_moved(app: &AppHandle, x: i32, y: i32) {
    let Some(shared) = shared(app) else { return };
    let mut placed = lock(&BUTTON_PLACED);
    let Some((px, py, size, _)) = placed.rect() else {
        return;
    };
    let raw = BUTTON_HWND.load(Ordering::SeqCst);
    if !native_window::dragged(raw, (px, py), (x, y)) {
        return;
    }
    let Some(rect) = game_rect(&shared) else {
        return;
    };
    let dragged = (x, y, size, size);
    placed.moved_to(dragged);
    drop(placed);
    let spot = spot_of(rect, dragged);
    remember_spot(&shared, |s| s.button_pos = Some(spot));
}

/// The player dragged a window: `keep` puts its spot in the settings, saved once the drag
/// settles.
pub fn remember_spot(shared: &Shared, keep: impl FnOnce(&mut Settings)) {
    shared.update_settings_unsaved(keep);
    SPOT_DIRTY_AT.store(now_ms(), Ordering::SeqCst);
}

/// Saves the dragged windows' spots once a drag has settled.
fn save_spots(shared: &Shared) {
    let at = SPOT_DIRTY_AT.load(Ordering::SeqCst);
    if at == 0 || now_ms().saturating_sub(at) < 600 {
        return;
    }
    SPOT_DIRTY_AT.store(0, Ordering::SeqCst);
    if let Err(e) = shared.save_settings() {
        log::warn!("couldn't save a dragged spot: {e}");
    }
}

/// What the follow thread sees of the game and the panel at once.
#[derive(Debug, Clone, Copy)]
struct Seen {
    /// The game's client area while it's open and not minimized.
    game: Option<ClientRect>,
    /// The game is in front, in that area.
    game_front: bool,
    panel_open: bool,
    /// The open panel is on the desk, not over the game.
    panel_on_desk: bool,
    /// The open panel has the keyboard, or the strip, which gives it back.
    panel_front: bool,
    /// The panel opened less than [`OPEN_GRACE_MS`] ago.
    in_grace: bool,
}

/// Where the windows over the game go (`None`: hidden), and whether the chords are armed.
#[derive(Debug, PartialEq)]
struct Shown {
    /// The plan strip too.
    overlay: Option<ClientRect>,
    button: Option<ClientRect>,
    ticks: Option<ClientRect>,
    chords: bool,
}

impl Seen {
    /// A click on the game, a switch to another app, or the game closing or minimizing closes
    /// the panel. On the desk, only the player closes it.
    fn closes_panel(&self) -> bool {
        let left = !self.in_grace && !self.panel_front;
        self.panel_open && !self.panel_on_desk && (left || self.game.is_none())
    }

    fn shown(&self) -> Shown {
        let over_game = |show: bool| self.game.filter(|_| show);
        let playing = self.game_front && !self.panel_open;
        Shown {
            // Marks and strip show over the game while it's in front or the panel is open over it.
            overlay: over_game(self.game_front || (self.panel_open && !self.panel_on_desk)),
            // With the panel open it would only sit over it.
            button: over_game(playing),
            ticks: over_game(playing),
            // Only while TFT or the panel is in front. Over the game, an open panel without the
            // keyboard is still taking it, or closes on this tick.
            chords: self.game_front || self.panel_open && (self.panel_front || !self.panel_on_desk),
        }
    }
}

/// Follows the game for the life of the app; see the module docs.
pub fn start_following(app: AppHandle, shared: Arc<Shared>) -> std::io::Result<()> {
    std::thread::Builder::new()
        .name("buddy-follow".into())
        .spawn(move || {
            let mut plan_hotkey = Hotkey::new(Opens::Plan);
            let mut board_hotkey = Hotkey::new(Opens::Board);
            loop {
                let span = buddy_perf::span("follow");
                {
                    let _span = buddy_perf::span("follow.window");
                    shared.refresh_window(buddy_capture::refresh_game_window);
                }
                let settings = shared.settings();
                let game = game_rect(&shared);
                if game.is_some()
                    && let Some(window) = shared.window()
                {
                    native_window::set_scale(window.scale.into());
                }
                native_window::set_drag_area(game.map(|g| (g.x, g.y, g.width, g.height)));
                let game_front = game.is_some() && shared.game().is_some_and(|g| g.foreground);
                // Asked once: a panel opening on another thread meanwhile hasn't had the focus yet.
                let open = panel_open();
                let on_strip = open && strip::has_keyboard();
                let mut seen = Seen {
                    game,
                    game_front,
                    panel_open: open,
                    panel_front: open && (on_strip || panel_has_focus()),
                    in_grace: now_ms().saturating_sub(OPENED_AT.load(Ordering::SeqCst))
                        < OPEN_GRACE_MS,
                    panel_on_desk: PANEL_ON_DESK.load(Ordering::SeqCst),
                };
                if seen.closes_panel() {
                    close_panel(&app, false);
                }
                // Asked again, so the button is back on the tick that closes the panel.
                seen.panel_open = panel_open();
                seen.panel_on_desk = PANEL_ON_DESK.load(Ordering::SeqCst);
                if on_strip
                    && !strip::dragging()
                    && let Some(panel) = open_panel_handle()
                {
                    native_window::give_keyboard(panel);
                }
                let shown = seen.shown();
                overlay::update(&app, shown.overlay);
                place_button(&app, &settings, shown.button);
                ticks::follow(&app, shown.ticks);
                strip::follow(&app, &shared, shown.overlay);
                collab_badge::follow(&app, &settings, shown.ticks);
                stats_window::follow_pointer(&app);
                save_spots(&shared);

                // A new game process is a new match, read or no read.
                if let Some(planner) = app.try_state::<Arc<crate::planner::Planner>>() {
                    planner.note_game(shared.game().map(|g| g.pid));
                }

                plan_hotkey.update(&app, &settings.hotkey, shown.chords);
                board_hotkey.update(&app, &settings.board_hotkey, shown.chords);

                drop(span);
                std::thread::sleep(FOLLOW_EVERY);
            }
        })?;
    Ok(())
}

/// Shows the button over this client area, or hides it (`None`). It's only touched when something
/// changed, and raised now and then in case another topmost window came up ([`Placed`]), but never
/// while the player drags it.
fn place_button(app: &AppHandle, settings: &Settings, rect: Option<ClientRect>) {
    let hwnd = BUTTON_HWND.load(Ordering::SeqCst);
    if hwnd == 0 || native_window::dragging(hwnd) {
        return;
    }
    let mut placed = lock(&BUTTON_PLACED);
    match rect {
        Some(rect) => {
            // Moved when it's shown again (the game came to the front, or the panel closed).
            let shown = placed.show(button_rect(rect, settings.button()), Instant::now());
            drop(placed);
            if let Some((target, moved)) = shown {
                let _ = app.run_on_main_thread(move || native_window::place(hwnd, target, moved));
            }
        }
        None => {
            let hide = placed.hide();
            drop(placed);
            if hide {
                let _ = app.run_on_main_thread(move || native_window::hide(hwnd));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RECT: ClientRect = ClientRect {
        x: 100,
        y: 50,
        width: 3440,
        height: 1440,
    };

    #[test]
    fn the_panel_scales_with_the_game_and_leaves_the_shop_clear() {
        let (x, y, w, h) = panel_rect(RECT, None);
        assert_eq!((w, h), (1549, 999));
        assert_eq!(x, 100 + (3440 - 1549) / 2);
        assert_eq!(y, 50 + 93);
        // The shop starts at 1236/1440 of the height.
        assert!(((y - 50) as u32 + h) as f64 / 1440.0 < 1236.0 / 1440.0);
        // A tall, narrow window: the width decides.
        let narrow = ClientRect {
            width: 1000,
            ..RECT
        };
        let (_, _, w, _) = panel_rect(narrow, None);
        assert!(w <= 960);
    }

    #[test]
    fn a_dragged_panel_opens_where_it_was_left_inside_the_game() {
        let (_, _, w, h) = panel_rect(RECT, None);
        // Dragged left and down, then opened again: the same spot.
        let dragged = (300, 400, w, h);
        let spot = spot_of(RECT, dragged);
        assert_eq!(panel_rect(RECT, Some(spot)), dragged);
        // The same spot in a smaller game window: the same place, the panel scaled.
        let half = ClientRect {
            x: 0,
            y: 0,
            width: 1720,
            height: 720,
        };
        let (x, y, hw, hh) = panel_rect(half, Some(spot));
        assert_eq!((hw, hh), (775, 500));
        assert!((x - (300 - 100) / 2).abs() <= 1 && (y - (400 - 50) / 2).abs() <= 1);
        // Dragged half off the game: it opens back inside it.
        let off = spot_of(RECT, (3000, -300, w, h));
        let (x, y, _, _) = panel_rect(RECT, Some(off));
        assert_eq!((x, y), (100 + 3440 - w as i32, 50));
    }

    #[test]
    fn the_button_sits_at_its_fractions_inside_the_client_area() {
        let middle = button_rect(RECT, Spot { x: 0.5, y: 0.5 });
        assert_eq!(middle, (100 + 1720 - 44, 50 + 720 - 44, 89, 89));
        let corner = button_rect(RECT, Spot { x: 0.0, y: 1.0 });
        assert_eq!(corner, (100, 50 + 1440 - 89, 89, 89));
    }

    /// The game in front, the panel closed.
    const PLAYING: Seen = Seen {
        game: Some(RECT),
        game_front: true,
        panel_open: false,
        panel_on_desk: false,
        panel_front: false,
        in_grace: false,
    };
    /// The panel open over the game, with the keyboard.
    const PLANNING: Seen = Seen {
        game_front: false,
        panel_open: true,
        panel_front: true,
        ..PLAYING
    };
    /// Nothing over the game, and the chords left to other apps.
    const NOTHING: Shown = Shown {
        overlay: None,
        button: None,
        ticks: None,
        chords: false,
    };

    /// One tick: whether the panel closes, and what shows once it has.
    fn tick(mut seen: Seen) -> (bool, Shown) {
        let closes = seen.closes_panel();
        seen.panel_open &= !closes;
        (closes, seen.shown())
    }

    #[test]
    fn everything_shows_over_the_game_in_front() {
        let all = Shown {
            overlay: Some(RECT),
            button: Some(RECT),
            ticks: Some(RECT),
            chords: true,
        };
        assert_eq!(tick(PLAYING), (false, all));
    }

    #[test]
    fn the_panel_over_the_game_keeps_the_marks_and_hides_the_button_and_boxes() {
        let marks_alone = Shown {
            overlay: Some(RECT),
            chords: true,
            ..NOTHING
        };
        assert_eq!(tick(PLANNING), (false, marks_alone));
    }

    #[test]
    fn a_click_on_the_game_closes_the_panel_and_the_button_is_back_at_once() {
        let clicked = Seen {
            game_front: true,
            panel_front: false,
            ..PLANNING
        };
        assert_eq!(tick(clicked), (true, tick(PLAYING).1));
        // Just opened, the focus may not have landed on the panel yet.
        let opening = Seen {
            in_grace: true,
            ..clicked
        };
        let (closes, shown) = tick(opening);
        assert!(!closes);
        assert_eq!((shown.overlay, shown.button), (Some(RECT), None));
    }

    #[test]
    fn another_app_in_front_closes_the_panel_and_hides_everything() {
        let away = Seen {
            panel_front: false,
            ..PLANNING
        };
        assert_eq!(tick(away), (true, NOTHING));
        let game_away = Seen {
            game_front: false,
            ..PLAYING
        };
        assert_eq!(tick(game_away), (false, NOTHING));
    }

    #[test]
    fn the_game_closing_or_minimizing_closes_the_panel_even_just_opened() {
        for in_grace in [false, true] {
            let gone = Seen {
                game: None,
                in_grace,
                ..PLANNING
            };
            assert_eq!(tick(gone), (true, NOTHING));
        }
    }

    #[test]
    fn on_the_desk_only_the_player_closes_the_panel() {
        let chords_alone = || Shown {
            chords: true,
            ..NOTHING
        };
        let desk = Seen {
            game: None,
            panel_on_desk: true,
            ..PLANNING
        };
        assert_eq!(tick(desk), (false, chords_alone()));
        // Another app in front, or a game open behind it: the chords are that app's.
        for game in [None, Some(RECT)] {
            let left = Seen {
                game,
                panel_front: false,
                ..desk
            };
            assert_eq!(tick(left), (false, NOTHING));
        }
        // The game in front has its marks, the panel still open.
        let game_front = Seen {
            game: Some(RECT),
            game_front: true,
            panel_front: false,
            ..desk
        };
        let (closes, shown) = tick(game_front);
        assert!(!closes);
        assert_eq!((shown.overlay, shown.button), (Some(RECT), None));
    }
}
