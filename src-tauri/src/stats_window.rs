//! Dev builds: the stats window, which shows what the game-state reader reads (src/stats/).
//!
//! It shows the reader at work, sight, doubts and raw text included, so it takes the reader's own
//! [`GameState`] and not the `buddy_match` one every feature gets. It sits in the game's
//! bottom-right corner until it's dragged elsewhere by its header, whose minus collapses it to that
//! header. Clicks pass through all but the header ([`follow_pointer`]). The app's own CPU and memory
//! use (`crate::usage`) is on it too.

use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use buddy_capture::GameWindow;
use buddy_gamestate::GameState;
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};

use crate::commands::CommandResult;
use crate::locks::lock;
use crate::native_window::{self, Rect};
use crate::settings::{Settings, Spot};
use crate::status::{ClientRect, Shared, now_ms};
use crate::usage::{Meter, Usage};

pub const LABEL: &str = "stats";
/// The latest state, to the stats window.
pub const EVENT: &str = "gamestate://state";
/// The stats window's size and its gap from the game's corner, logical pixels.
const SIZE: (f64, f64) = (560.0, 450.0);
/// Its size collapsed: the header alone.
const COLLAPSED: (f64, f64) = (110.0, HEADER);
/// Its header's height, the part that takes clicks (src/stats/StatsView.vue).
const HEADER: f64 = 24.0;
const MARGIN: f64 = 10.0;
/// How often the app's own CPU and memory use is sampled; CPU is the average between samples.
const USAGE_EVERY: Duration = Duration::from_secs(2);

/// The stats window's native handle, once it exists; 0 before (and off Windows). Kept, because
/// asking Tauri for it waits on the main thread.
static HWND: AtomicIsize = AtomicIsize::new(0);

/// Where the stats window was last put or dragged to, with its header's height, in physical
/// pixels; `None` while it's hidden.
static PLACED: Mutex<Option<(Rect, u32)>> = Mutex::new(None);
/// The pointer is on the stats window's header, so the window takes clicks.
static ON_HEADER: AtomicBool = AtomicBool::new(false);

/// What the stats window gets.
#[derive(Clone, Serialize)]
struct Payload<'a> {
    state: &'a GameState,
    /// What the app itself uses; null until it's sampled.
    usage: Option<Usage>,
    /// When this was sent, Unix ms: the fields' ages count from it.
    now_ms: u64,
    /// The window is down to its header.
    collapsed: bool,
}

/// Builds the stats window, hidden; the reader shows it over the game.
pub fn create(app: &AppHandle) -> tauri::Result<()> {
    if !crate::gamestate::DEV {
        return Ok(());
    }
    let window = native_window::floating(app, LABEL, "stats", "TFT Buddy stats")
        .focusable(false)
        .inner_size(SIZE.0, SIZE.1)
        .build()?;
    native_window::click_through(&window)?;
    if let Some(raw) = native_window::handle(&window) {
        native_window::keep_drags_inside(raw);
        HWND.store(raw, Ordering::SeqCst);
    }
    Ok(())
}

/// What the reader shows its states with.
pub struct StatsWindow {
    app: AppHandle,
    meter: Meter,
    usage: Option<Usage>,
    sampled: Instant,
}

impl StatsWindow {
    pub fn new(app: AppHandle) -> Self {
        let mut meter = Meter::default();
        let usage = meter.sample();
        Self {
            app,
            meter,
            usage,
            sampled: Instant::now(),
        }
    }

    /// Sends the window the reader's state, and shows it over `game` while a match is on there
    /// (`None` when none is).
    pub fn update(&mut self, state: &GameState, game: Option<&GameWindow>) {
        if self.sampled.elapsed() >= USAGE_EVERY {
            self.sampled = Instant::now();
            let _span = buddy_perf::span("usage.sample");
            self.usage = self.meter.sample();
        }
        let settings = self.app.state::<Arc<Shared>>().settings();
        let over = game.filter(|g| settings.show_stats_window && in_front(g));
        place(&self.app, over.map(|g| (g.client.into(), &settings)));
        let _span = buddy_perf::span("reader.emit");
        let _ = self.app.emit_to(
            LABEL,
            EVENT,
            Payload {
                state,
                usage: self.usage,
                now_ms: now_ms(),
                collapsed: settings.stats_collapsed,
            },
        );
    }

    pub fn hide(&self) {
        place(&self.app, None);
    }
}

/// The stats window shows only over the game in use: the game in front, or the panel open over
/// it. Checked with every state, so it comes and goes with an alt-tab.
fn in_front(game: &GameWindow) -> bool {
    native_window::in_front(game) || crate::windows::panel_over_game()
}

/// Shows the stats window over this client area, or hides it (`None`). Only touches the window when
/// the spot changed, and never while the player drags it.
fn place(app: &AppHandle, over: Option<(ClientRect, &Settings)>) {
    let Some(window) = app.get_webview_window(LABEL) else {
        return;
    };
    let hwnd = HWND.load(Ordering::SeqCst);
    if hwnd == 0 || native_window::dragging(hwnd) {
        return;
    }
    let target = over.map(|(client, settings)| {
        let scale = window.scale_factor().unwrap_or(1.0);
        let header = (HEADER * scale).round() as u32;
        (stats_rect(client, scale, settings), header)
    });
    let mut placed = lock(&PLACED);
    if target == *placed {
        return;
    }
    *placed = target;
    drop(placed);
    native_window::put(app, hwnd, target.map(|(rect, _)| rect));
}

/// Where the stats window goes over this client area, kept inside it: its top-right corner at the
/// spot it was dragged to, or else, open, it sits in the bottom-right corner. Collapsing keeps the corner, so the header doesn't move.
fn stats_rect(client: ClientRect, scale: f64, settings: &Settings) -> Rect {
    let px = |logical: f64| (logical * scale).round() as i32;
    let (width, height) = (client.width as i32, client.height as i32);
    let (w, h) = if settings.stats_collapsed {
        COLLAPSED
    } else {
        SIZE
    };
    let (w, h) = (px(w), px(h));
    let (right, top) = match settings.stats_pos {
        Some(spot) => (
            (spot.x as f64 * width as f64).round() as i32,
            (spot.y as f64 * height as f64).round() as i32,
        ),
        None => (width - px(MARGIN), height - px(SIZE.1) - px(MARGIN)),
    };
    (
        client.x + (right - w).clamp(0, (width - w).max(0)),
        client.y + top.clamp(0, (height - h).max(0)),
        w as u32,
        h as u32,
    )
}

/// The spot of a stats window at this rect: its top-right corner as fractions of the client area.
fn corner_of(client: ClientRect, (x, y, w, _): Rect) -> Spot {
    let right = (x - client.x) as f64 + w as f64;
    let top = (y - client.y) as f64;
    Spot {
        x: (right / client.width as f64).clamp(0.0, 1.0) as f32,
        y: (top / client.height as f64).clamp(0.0, 1.0) as f32,
    }
}

/// The stats window moved. A move to anywhere but where we last put it is the player's drag: the
/// new spot is remembered (and saved once the drag settles).
pub fn moved(app: &AppHandle, x: i32, y: i32) {
    let shared = app.state::<Arc<Shared>>();
    let Some(client) = crate::windows::game_rect(&shared) else {
        return;
    };
    let mut placed = lock(&PLACED);
    let Some(((px, py, w, h), header)) = *placed else {
        return;
    };
    if !native_window::dragged(HWND.load(Ordering::SeqCst), (px, py), (x, y)) {
        return;
    }
    let dragged = (x, y, w, h);
    *placed = Some((dragged, header));
    drop(placed);
    let spot = corner_of(client, dragged);
    crate::windows::remember_spot(&shared, |s| s.stats_pos = Some(spot));
}

/// Has the stats window take clicks while the pointer is on its header, and let them through to
/// the game anywhere else. Called on each follow tick (`crate::windows`).
pub fn follow_pointer(app: &AppHandle) {
    let hwnd = HWND.load(Ordering::SeqCst);
    // Held at the game's edge, the pointer may leave the header: it's still the header's.
    if native_window::dragging(hwnd) {
        return;
    }
    let placed = *lock(&PLACED);
    let on = placed.is_some_and(|(rect, header)| {
        native_window::pointer().is_some_and(|at| on_header(rect, header, at))
    });
    if ON_HEADER.swap(on, Ordering::SeqCst) == on {
        return;
    }
    let _ = app.run_on_main_thread(move || native_window::pass_clicks(hwnd, !on));
}

fn on_header((x, y, w, _): Rect, header: u32, at: (i32, i32)) -> bool {
    (x..x + w as i32).contains(&at.0) && (y..y + header as i32).contains(&at.1)
}

/// Collapses the stats window to its header, or opens it again, and saves it. The reader's next
/// state resizes the window and tells its page.
#[tauri::command(rename_all = "snake_case")]
pub fn stats_collapse(shared: State<'_, Arc<Shared>>, on: bool) -> CommandResult<()> {
    shared
        .update_settings(|s| Settings {
            stats_collapsed: on,
            ..s.clone()
        })
        .map(|_| ())
        .map_err(|e| format!("couldn't save settings: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    const CLIENT: ClientRect = ClientRect {
        x: 100,
        y: 50,
        width: 3440,
        height: 1440,
    };

    #[test]
    fn it_starts_in_the_corner_and_collapses_under_its_header() {
        let open = Settings::default();
        let (x, y, w, h) = stats_rect(CLIENT, 1.25, &open);
        assert_eq!((w, h), (700, 563));
        assert_eq!(x + w as i32, 100 + 3440 - 13);
        assert_eq!(y + h as i32, 50 + 1440 - 13);
        let collapsed = Settings {
            stats_collapsed: true,
            ..open
        };
        let (cx, cy, cw, ch) = stats_rect(CLIENT, 1.25, &collapsed);
        assert_eq!((cw, ch), (138, 30));
        assert_eq!((cx + cw as i32, cy), (x + w as i32, y));
    }

    #[test]
    fn a_dragged_window_stays_where_it_was_left_inside_the_game() {
        let at = |rect, stats_collapsed| {
            let settings = Settings {
                stats_pos: Some(corner_of(CLIENT, rect)),
                stats_collapsed,
                ..Settings::default()
            };
            stats_rect(CLIENT, 1.0, &settings)
        };
        // Every pixel comes back as itself, or the window would creep as it's dragged.
        for x in 100..100 + 3440 - 560 {
            let dragged = (x, 50 + x % 900, 560, 450);
            assert_eq!(at(dragged, false), dragged);
        }
        // Collapsed and dragged to the bottom, it opens upwards, inside the game.
        let bar = (2000, 50 + 1440 - 24, 110, 24);
        assert_eq!(at(bar, true), bar);
        assert_eq!(at(bar, false), (2110 - 560, 50 + 1440 - 450, 560, 450));
        // Dragged off the game, it comes back in.
        assert_eq!(
            at((4000, -80, 110, 24), true),
            (100 + 3440 - 110, 50, 110, 24)
        );
    }

    #[test]
    fn only_the_header_takes_clicks() {
        let rect = (100, 200, 560, 450);
        assert!(on_header(rect, 24, (100, 200)));
        assert!(on_header(rect, 24, (659, 223)));
        for below_or_beside in [(300, 224), (660, 210), (99, 210), (300, 199)] {
            assert!(!on_header(rect, 24, below_or_beside));
        }
    }
}
