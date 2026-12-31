//! State the capture threads share with the commands, and the `status` the app reports. The
//! panel's Settings page shows it, and its header shows `notice`.

use std::collections::VecDeque;
use std::io;
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard, RwLock};
use std::time::{Duration, Instant};

use buddy_capture::GameWindow;
use serde::Serialize;

use crate::locks::{lock, read, write};
use crate::playing::Playing;
use crate::settings::Settings;
use crate::windows::hotkey::Opens;

/// Sent to every window with the [`Status`]: once a second, and at once when a setting changes.
pub const STATUS_EVENT: &str = "status";

#[derive(Debug, Clone, PartialEq, Serialize)]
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

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct GameStatus {
    pub pid: u32,
    pub client: ClientRect,
    pub foreground: bool,
    pub minimized: bool,
}

/// The game's client area in physical screen pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct ClientRect {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

impl From<buddy_capture::Rect> for ClientRect {
    fn from(r: buddy_capture::Rect) -> Self {
        Self {
            x: r.x,
            y: r.y,
            width: r.width,
            height: r.height,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct StatusError {
    pub message: String,
    pub t_ms: u64,
}

impl From<&GameWindow> for GameStatus {
    fn from(w: &GameWindow) -> Self {
        Self {
            pid: w.pid,
            client: w.client.into(),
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

pub struct Shared {
    settings: RwLock<Settings>,
    /// Where the settings are saved.
    settings_path: PathBuf,
    /// Held by whoever changes or saves the settings, so changes take turns: none loses
    /// another's field, and two saves never write the file at once.
    settings_turn: Mutex<()>,
    live: Mutex<Live>,
}

pub fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

impl Shared {
    /// Shares `settings`, which save to `settings_path`.
    pub fn new(settings: Settings, settings_path: PathBuf) -> Self {
        Self {
            settings: RwLock::new(settings),
            settings_path,
            settings_turn: Mutex::new(()),
            live: Mutex::new(Live::default()),
        }
    }

    fn live(&self) -> MutexGuard<'_, Live> {
        lock(&self.live)
    }

    pub fn settings(&self) -> Settings {
        read(&self.settings).clone()
    }

    /// Makes `change` to the settings in use, saves them, and returns them before and after. A
    /// failed save changes nothing.
    pub fn update_settings(
        &self,
        change: impl FnOnce(&mut Settings),
    ) -> io::Result<(Settings, Settings)> {
        let _turn = lock(&self.settings_turn);
        let old = self.settings();
        let mut new = old.clone();
        change(&mut new);
        new.save(&self.settings_path)?;
        *write(&self.settings) = new.clone();
        Ok((old, new))
    }

    /// Makes `change` to the settings in use without saving them ([`Shared::save_settings`] does,
    /// later).
    pub fn update_settings_unsaved(&self, change: impl FnOnce(&mut Settings)) {
        let _turn = lock(&self.settings_turn);
        let mut new = self.settings();
        change(&mut new);
        *write(&self.settings) = new;
    }

    /// Saves the settings in use, in turn with [`Shared::update_settings`].
    pub fn save_settings(&self) -> io::Result<()> {
        let _turn = lock(&self.settings_turn);
        self.settings().save(&self.settings_path)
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
        let target = self.settings().shop_fps;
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

    /// The game window as last seen: [`Status::game`] without building the whole status.
    pub fn game(&self) -> Option<GameStatus> {
        self.live().window.as_ref().map(GameStatus::from)
    }

    pub fn status(&self) -> Status {
        let settings = self.settings();
        let live = self.live();
        Status {
            game: live.window.as_ref().map(GameStatus::from),
            capturing: live.capturing,
            read_fps: achieved_fps(&live.recent, Instant::now(), settings.shop_fps),
            read_ms: live.read_ms,
            notice: live.notice.clone(),
            last_error: live.last_error.clone(),
            shop_marks: settings.shop_marks,
            stats_window_available: crate::live::gamestate::DEV,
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

    /// What the UI is sent, as src/api.test.ts also reads it: every field set, then none.
    #[test]
    fn the_status_reaches_the_ui_in_the_shape_it_reads() {
        let full = Status {
            game: Some(GameStatus {
                pid: 7,
                client: ClientRect {
                    x: -8,
                    y: 0,
                    width: 3440,
                    height: 1440,
                },
                foreground: true,
                minimized: false,
            }),
            capturing: true,
            read_fps: 59.5,
            read_ms: Some(4.5),
            notice: Some("no English OCR".into()),
            last_error: Some(StatusError {
                message: "capture ended".into(),
                t_ms: 1_798_000_000_000,
            }),
            hotkey: "Ctrl+H".into(),
            board_hotkey: "Ctrl+S".into(),
            shop_marks: true,
            stats_window_available: true,
            hotkey_problem: Some("Another app holds Ctrl+H".into()),
            board_hotkey_problem: Some("Another app holds Ctrl+S".into()),
            version: "1.2.3",
            update: Some("1.3.0".into()),
        };
        let bare = Status {
            game: None,
            capturing: false,
            read_fps: 0.0,
            read_ms: None,
            notice: None,
            last_error: None,
            hotkey: String::new(),
            board_hotkey: String::new(),
            shop_marks: false,
            stats_window_available: false,
            hotkey_problem: None,
            board_hotkey_problem: None,
            version: "1.2.3",
            update: None,
        };
        let sent = serde_json::to_string(&[full, bare]).unwrap();
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&sent).unwrap(),
            serde_json::from_str::<serde_json::Value>(include_str!(
                "../tests/fixtures/statuses.json"
            ))
            .unwrap()
        );
    }

    #[test]
    fn notices_and_errors_show_in_the_status() {
        let shared = Shared::new(Settings::default(), PathBuf::from("settings.json"));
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

    #[test]
    fn a_settings_page_save_keeps_the_dragged_spots_and_marks_switch() {
        use crate::settings::Spot;

        let dir = std::env::temp_dir().join(format!("buddy-settings-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("settings.json");
        let shared = Shared::new(Settings::default(), path.clone());
        // The drag and the marks switch, after the page took its copy.
        let page = shared.settings();
        let spot = Spot { x: 0.5, y: 0.25 };
        shared.update_settings_unsaved(|s| {
            s.button_pos = Some(spot);
            s.panel_pos = Some(spot);
            s.stats_pos = Some(spot);
            s.stats_collapsed = true;
            s.strip_pos = Some(spot);
            s.strip_scale = 1.5;
        });
        shared.update_settings(|s| s.shop_marks = false).unwrap();

        let edited = Settings {
            hotkey: "Alt+P".into(),
            ..page
        };
        let (old, new) = shared
            .update_settings(|s| *s = edited.saved_over(s))
            .unwrap();
        assert_eq!(
            (old.button_pos, old.hotkey.as_str()),
            (Some(spot), "Ctrl+H")
        );
        assert_eq!(
            (
                new.button_pos,
                new.panel_pos,
                new.shop_marks,
                new.hotkey.as_str()
            ),
            (Some(spot), Some(spot), false, "Alt+P")
        );
        assert_eq!((new.stats_pos, new.stats_collapsed), (Some(spot), true));
        assert_eq!((new.strip_pos, new.strip_scale), (Some(spot), 1.5));
        assert_eq!(shared.settings(), new);
        assert_eq!(Settings::load(&path), new);

        // A save that fails changes nothing.
        std::fs::write(dir.join("file"), b"").unwrap();
        let unwritable = dir.join("file").join("settings.json");
        let stuck = Shared::new(new.clone(), unwritable);
        let failed = stuck.update_settings(|s| s.shop_marks = true);
        assert!(failed.is_err());
        assert_eq!(stuck.settings(), new);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
