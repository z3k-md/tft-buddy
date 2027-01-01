//! Dev builds: the stats window, which shows what the game-state reader reads (src/debug/).
//!
//! It shows the reader at work, sight, doubts and raw text included, so it takes the reader's own
//! [`GameState`] and not the `buddy_match` one every feature gets. It sits in the game's
//! bottom-right corner until it's dragged elsewhere by its header, whose minus collapses it to that
//! header. Clicks pass through all but the header ([`follow_pointer`]). The app's own CPU and memory
//! use (`crate::dev::usage`) is on it too.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::time::{Duration, Instant};

use buddy_capture::GameWindow;
use buddy_gamestate::GameState;
use buddy_link::now_ms;
use serde::Serialize;
use tauri::{AppHandle, Manager, State};
use ts_rs::TS;

use crate::commands::{CommandResult, save_settings};
use crate::dev::usage::{Meter, Usage};
use crate::events;
use crate::settings::{Settings, Spot};
use crate::status::Shared;
use crate::windows::native_window::{self, Rect};
use crate::windows::panel;
use crate::windows::popup::Popup;

pub const LABEL: &str = "stats";
/// The stats window's size and its gap from the game's corner, logical pixels.
const SIZE: (f64, f64) = (560.0, 450.0);
/// Its size collapsed: the header alone.
const COLLAPSED: (f64, f64) = (110.0, HEADER);
/// Its header's height, the part that takes clicks (src/debug/DebugView.vue).
const HEADER: f64 = 24.0;
const MARGIN: f64 = 10.0;
/// How often the page gets a state, at most.
const UPDATE_EVERY: Duration = Duration::from_millis(200);
/// How often the app's own CPU and memory use is sampled; CPU is the average between samples.
const USAGE_EVERY: Duration = Duration::from_secs(2);

static POPUP: Popup = Popup::display(LABEL, "TFT Buddy stats")
    .dragged(|settings, client, at| settings.windows.stats_pos = Some(corner_of(client, at)));

/// Its header's height in physical pixels, where it was last shown.
static HEADER_PX: AtomicU32 = AtomicU32::new(0);
/// The pointer is on the stats window's header, so the window takes clicks.
static ON_HEADER: AtomicBool = AtomicBool::new(false);

/// What the stats window gets.
#[derive(Clone, Serialize, TS)]
pub struct StatePayload<'a> {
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
    if !crate::DEV {
        return Ok(());
    }
    POPUP.create(app, SIZE)
}

/// What the reader shows its states with.
pub struct StatsWindow {
    app: AppHandle,
    due: Instant,
    usage: Meter,
    asked: Instant,
}

impl StatsWindow {
    pub fn new(app: AppHandle) -> Self {
        Self {
            app,
            due: Instant::now(),
            usage: Meter::start(),
            asked: Instant::now(),
        }
    }

    /// Sends the window the reader's state, and shows it over `game` while a match is on there;
    /// with none (`None`) it only hides. Called with every state: most are too soon to send.
    pub fn update(&mut self, state: &GameState, game: Option<&GameWindow>) {
        let now = Instant::now();
        if now < self.due {
            return;
        }
        self.due = now + UPDATE_EVERY;
        let Some(game) = game else {
            return self.hide();
        };
        let settings = self.app.state::<Arc<Shared>>().settings.get();
        let shown = settings.show_stats_window && in_front(game);
        // Collapsed, it doesn't say what the app uses.
        if shown && !settings.windows.stats_collapsed && self.asked.elapsed() >= USAGE_EVERY {
            self.asked = Instant::now();
            self.usage.ask();
        }
        follow(&self.app, shown.then_some(game.client));
        let _span = buddy_perf::span("reader.emit");
        events::GAME_STATE.send_to(
            &self.app,
            LABEL,
            &StatePayload {
                state,
                usage: self.usage.latest(),
                now_ms: now_ms(),
                collapsed: settings.windows.stats_collapsed,
            },
        );
    }

    pub fn hide(&self) {
        follow(&self.app, None);
    }
}

/// The stats window shows only over the game in use: the game in front, or the panel open over
/// it. Checked with every state, so it comes and goes with an alt-tab.
fn in_front(game: &GameWindow) -> bool {
    native_window::in_front(game) || panel::is_over_game()
}

/// Shows the stats window over this client area, or hides it (`None`).
fn follow(app: &AppHandle, client: Option<Rect>) {
    // Asking for the scale waits on the main thread, so it's asked first, and never during a drag.
    if POPUP.dragging() {
        return;
    }
    let scale = app
        .get_webview_window(LABEL)
        .filter(|_| client.is_some())
        .and_then(|window| window.scale_factor().ok())
        .unwrap_or(1.0);
    HEADER_PX.store((HEADER * scale).round() as u32, Ordering::SeqCst);
    POPUP.follow(app, |settings| Some(stats_rect(client?, scale, settings)));
}

/// Where the stats window goes over this client area, kept inside it: its top-right corner at the
/// spot it was dragged to, or else, open, it sits in the bottom-right corner. Collapsing keeps the
/// corner, so the header doesn't move.
fn stats_rect(client: Rect, scale: f64, settings: &Settings) -> Rect {
    let px = |logical: f64| (logical * scale).round() as i32;
    let (width, height) = (client.width as i32, client.height as i32);
    let (w, h) = if settings.windows.stats_collapsed {
        COLLAPSED
    } else {
        SIZE
    };
    let (w, h) = (px(w), px(h));
    let (right, top) = match settings.windows.stats_pos {
        Some(spot) => (
            (spot.x as f64 * width as f64).round() as i32,
            (spot.y as f64 * height as f64).round() as i32,
        ),
        None => (width - px(MARGIN), height - px(SIZE.1) - px(MARGIN)),
    };
    Rect {
        x: client.x + (right - w).clamp(0, (width - w).max(0)),
        y: client.y + top.clamp(0, (height - h).max(0)),
        width: w as u32,
        height: h as u32,
    }
}

/// The spot of a stats window at this rect: its top-right corner as fractions of the client area.
fn corner_of(client: Rect, at: Rect) -> Spot {
    let right = (at.x - client.x) as f64 + at.width as f64;
    let top = (at.y - client.y) as f64;
    Spot {
        x: (right / client.width as f64).clamp(0.0, 1.0) as f32,
        y: (top / client.height as f64).clamp(0.0, 1.0) as f32,
    }
}

/// Has the stats window take clicks while the pointer is on its header, and let them through to
/// the game anywhere else. Called on each follow tick (`crate::windows`).
pub fn follow_pointer(app: &AppHandle) {
    // Held at the game's edge, the pointer may leave the header: it's still the header's.
    if POPUP.dragging() {
        return;
    }
    let header = HEADER_PX.load(Ordering::SeqCst);
    let on = POPUP
        .shown()
        .is_some_and(|rect| native_window::pointer().is_some_and(|at| on_header(rect, header, at)));
    if ON_HEADER.swap(on, Ordering::SeqCst) != on {
        POPUP.take_clicks(app, on);
    }
}

fn on_header(window: Rect, header: u32, (x, y): (i32, i32)) -> bool {
    (window.x..window.x + window.width as i32).contains(&x)
        && (window.y..window.y + header as i32).contains(&y)
}

/// Collapses the stats window to its header, or opens it again, and saves it. The reader's next
/// state resizes the window and tells its page.
#[tauri::command(rename_all = "snake_case")]
pub fn stats_collapse(shared: State<'_, Arc<Shared>>, on: bool) -> CommandResult<()> {
    save_settings(&shared.settings, |s| s.windows.stats_collapsed = on).map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Windows;
    use crate::windows::native_window::rect_at;

    const CLIENT: Rect = rect_at(100, 50, 3440, 1440);

    #[test]
    fn it_starts_in_the_corner_and_collapses_under_its_header() {
        let open = Settings::default();
        let (right, bottom) = (100 + 3440 - 13, 50 + 1440 - 13);
        let whole = stats_rect(CLIENT, 1.25, &open);
        assert_eq!(whole, rect_at(right - 700, bottom - 563, 700, 563));
        let collapsed = Settings {
            windows: Windows {
                stats_collapsed: true,
                ..Windows::default()
            },
            ..open
        };
        let header = stats_rect(CLIENT, 1.25, &collapsed);
        assert_eq!(header, rect_at(right - 138, whole.y, 138, 30));
    }

    #[test]
    fn a_dragged_window_stays_where_it_was_left_inside_the_game() {
        let at = |rect, stats_collapsed| {
            let settings = Settings {
                windows: Windows {
                    stats_pos: Some(corner_of(CLIENT, rect)),
                    stats_collapsed,
                    ..Windows::default()
                },
                ..Settings::default()
            };
            stats_rect(CLIENT, 1.0, &settings)
        };
        // Every pixel comes back as itself, or the window would creep as it's dragged.
        for x in 100..100 + 3440 - 560 {
            let dragged = rect_at(x, 50 + x % 900, 560, 450);
            assert_eq!(at(dragged, false), dragged);
        }
        // Collapsed and dragged to the bottom, it opens upwards, inside the game.
        let bar = rect_at(2000, 50 + 1440 - 24, 110, 24);
        assert_eq!(at(bar, true), bar);
        let opened = rect_at(2110 - 560, 50 + 1440 - 450, 560, 450);
        assert_eq!(at(bar, false), opened);
        // Dragged off the game, it comes back in.
        let back = rect_at(100 + 3440 - 110, 50, 110, 24);
        assert_eq!(at(rect_at(4000, -80, 110, 24), true), back);
    }

    #[test]
    fn only_the_header_takes_clicks() {
        let rect = rect_at(100, 200, 560, 450);
        assert!(on_header(rect, 24, (100, 200)));
        assert!(on_header(rect, 24, (659, 223)));
        for below_or_beside in [(300, 224), (660, 210), (99, 210), (300, 199)] {
            assert!(!on_header(rect, 24, below_or_beside));
        }
    }
}
