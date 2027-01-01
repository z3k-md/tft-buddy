//! How the capture goes, as its threads tell it, and the `status` the app reports of it. The panel's
//! Settings page shows it, and its header shows `notice`.

use std::collections::VecDeque;
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

use buddy_capture::{ClientRect, GameWindow};
use buddy_link::now_ms;
use serde::Serialize;
use ts_rs::TS;

use crate::locks::lock;
use crate::playing::Playing;
use crate::settings::SettingsStore;
use crate::windows::hotkey::Opens;

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
pub struct Status {
    /// The game window, when it's open.
    pub game: Option<GameStatus>,
    pub capturing: bool,
    /// The shop-read rate achieved over the last few seconds.
    pub read_fps: f64,
    /// The last shop read's time, in ms.
    pub read_ms: Option<f32>,
    /// One line about something that keeps the shop marks from working (no English OCR, an
    /// unsupported resolution), shown in the panel header and in Settings.
    pub notice: Option<String>,
    pub last_error: Option<StatusError>,
    /// The planner chord as set ("Ctrl+H"); empty when it’s off.
    pub hotkey: String,
    /// The chord for the player's own board, likewise ("Ctrl+S").
    pub board_hotkey: String,
    /// The shop marks are on (`Settings::shop_marks`).
    pub shop_marks: bool,
    /// This build has the game-state reader's stats window.
    pub stats_window_available: bool,
    /// Why the planner chord doesn’t work (another app holds it), while that lasts.
    pub hotkey_problem: Option<String>,
    /// The same of the board's.
    pub board_hotkey_problem: Option<String>,
    /// The version running.
    pub version: &'static str,
    /// The newer version that installs once the player isn't in a game.
    pub update: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
pub struct GameStatus {
    pub pid: u32,
    pub client: ClientRect,
    pub foreground: bool,
    pub minimized: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
pub struct StatusError {
    pub message: String,
    pub t_ms: u64,
}

impl From<&GameWindow> for GameStatus {
    fn from(w: &GameWindow) -> Self {
        Self {
            pid: w.pid,
            client: w.client,
            foreground: w.foreground,
            minimized: w.minimized,
        }
    }
}

#[derive(Default)]
struct Live {
    window: Option<GameWindow>,
    capturing: bool,
    read_ms: Option<f32>,
    notice: Option<String>,
    last_error: Option<StatusError>,
    hotkey_problem: Option<String>,
    board_hotkey_problem: Option<String>,
    update: Option<String>,
    playing: Playing,
    recent: VecDeque<Instant>,
}

/// What the app's threads and the commands share.
pub struct Shared {
    pub settings: SettingsStore,
    live: Mutex<Live>,
}

impl Shared {
    pub fn new(settings: SettingsStore) -> Self {
        Self {
            settings,
            live: Mutex::default(),
        }
    }

    fn live(&self) -> MutexGuard<'_, Live> {
        lock(&self.live)
    }

    pub fn set_window(&self, window: Option<GameWindow>) {
        self.live().window = window;
    }

    /// Re-reads the known game window (position, focus), keeping it unless another thread put a
    /// different window in meanwhile.
    pub fn refresh_window(
        &self,
        refresh: impl FnOnce(&GameWindow) -> Option<GameWindow>,
    ) -> Option<GameWindow> {
        let known = self.live().window.clone()?;
        let fresh = refresh(&known);
        let mut live = self.live();
        if live.window.as_ref().map(|w| w.hwnd) == Some(known.hwnd) {
            live.window = fresh.clone();
        }
        fresh
    }

    /// The game window as last seen.
    pub fn window(&self) -> Option<GameWindow> {
        self.live().window.clone()
    }

    pub fn set_capturing(&self, capturing: bool) {
        self.live().capturing = capturing;
    }

    pub fn frame_read(&self, read_ms: f32) {
        let target = self.settings.get().shop_fps;
        let mut live = self.live();
        live.read_ms = Some(read_ms);
        let now = Instant::now();
        live.recent.push_back(now);
        let window = rate_window(target);
        while live
            .recent
            .front()
            .is_some_and(|t| now.duration_since(*t) > window)
        {
            live.recent.pop_front();
        }
    }

    pub fn set_notice(&self, notice: Option<String>) {
        let mut live = self.live();
        if live.notice != notice {
            if let Some(n) = &notice {
                log::warn!("{n}");
            }
            live.notice = notice;
        }
    }

    /// A chord failed to register (or works again, with `None`).
    pub fn set_hotkey_problem(&self, opens: Opens, problem: Option<String>) {
        let mut live = self.live();
        match opens {
            Opens::Plan => live.hotkey_problem = problem,
            Opens::Board => live.board_hotkey_problem = problem,
        }
    }

    /// A newer version is downloaded and waiting to install.
    pub fn set_update(&self, version: Option<String>) {
        self.live().update = version;
    }

    /// The screen reader looked at TFT's window: whether a game is on it, or loading.
    pub fn saw_game(&self, pid: u32, game: bool) {
        self.live().playing.saw(pid, game, Instant::now());
    }

    /// The screen reader starts over on TFT's window.
    pub fn lost_sight_of_game(&self) {
        self.live().playing.lost_sight();
    }

    /// Whether the player may be in a game; `match_on`: the planner knows of a match under way.
    pub fn may_be_in_game(&self, match_on: bool) -> bool {
        let live = self.live();
        let tft = live.window.as_ref().map(|w| w.pid);
        live.playing.may_be_on(tft, match_on, Instant::now())
    }

    pub fn error(&self, message: impl Into<String>) {
        let message = message.into();
        let mut live = self.live();
        if live.last_error.as_ref().map(|e| &e.message) != Some(&message) {
            log::warn!("{message}");
        }
        live.last_error = Some(StatusError {
            message,
            t_ms: now_ms(),
        });
    }

    pub fn status(&self) -> Status {
        let settings = self.settings.get();
        let live = self.live();
        Status {
            game: live.window.as_ref().map(GameStatus::from),
            capturing: live.capturing,
            read_fps: achieved_fps(&live.recent, Instant::now(), settings.shop_fps),
            read_ms: live.read_ms,
            notice: live.notice.clone(),
            last_error: live.last_error.clone(),
            shop_marks: settings.shop_marks,
            stats_window_available: crate::DEV,
            hotkey: settings.hotkey,
            board_hotkey: settings.board_hotkey,
            hotkey_problem: live.hotkey_problem.clone(),
            board_hotkey_problem: live.board_hotkey_problem.clone(),
            version: env!("CARGO_PKG_VERSION"),
            update: live.update.clone(),
        }
    }
}

/// How far back the achieved rate looks.
fn rate_window(target_fps: f64) -> Duration {
    Duration::from_secs_f64((4.0 / target_fps.max(0.01)).max(5.0))
}

/// Frames per second over `times`; 0 when the last frame is stale or there are too few.
fn achieved_fps(times: &VecDeque<Instant>, now: Instant, target_fps: f64) -> f64 {
    let (Some(first), Some(last)) = (times.front(), times.back()) else {
        return 0.0;
    };
    let stale_after = Duration::from_secs_f64((2.5 / target_fps.max(0.01)).max(2.0));
    if times.len() < 2 || now.duration_since(*last) > stale_after {
        return 0.0;
    }
    let span = last.duration_since(*first).as_secs_f64();
    if span <= 0.0 {
        0.0
    } else {
        (times.len() - 1) as f64 / span
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn achieved_rate_counts_intervals_between_recent_frames() {
        let start = Instant::now();
        let times: VecDeque<Instant> = (0..5)
            .map(|i| start + Duration::from_millis(i * 500))
            .collect();
        let now = start + Duration::from_millis(2_100);
        let fps = achieved_fps(&times, now, 2.0);
        assert!((fps - 2.0).abs() < 1e-9, "{fps}");
    }

    #[test]
    fn achieved_rate_is_zero_without_enough_fresh_frames() {
        let start = Instant::now();
        assert_eq!(achieved_fps(&VecDeque::new(), start, 2.0), 0.0);
        let one: VecDeque<Instant> = [start].into();
        assert_eq!(achieved_fps(&one, start, 2.0), 0.0);
        let two: VecDeque<Instant> = [start, start + Duration::from_millis(500)].into();
        assert_eq!(
            achieved_fps(&two, start + Duration::from_secs(10), 2.0),
            0.0
        );
    }

    #[test]
    fn notices_and_errors_show_in_the_status() {
        let shared = Shared::new(SettingsStore::open("unsaved.json".into()));
        shared.frame_read(9.5);
        shared.frame_read(11.0);
        shared.error("boom");
        shared.set_notice(Some("no English OCR".into()));
        shared.set_hotkey_problem(Opens::Board, Some("taken".into()));
        let status = shared.status();
        assert_eq!(status.read_ms, Some(11.0));
        assert_eq!(status.notice.as_deref(), Some("no English OCR"));
        assert_eq!(status.last_error.unwrap().message, "boom");
        assert_eq!(status.hotkey_problem, None);
        assert_eq!(status.board_hotkey_problem.as_deref(), Some("taken"));
    }
}
