//! The planner's chords, one to open it and one to open it with a snapshot: registered only while
//! TFT or the panel is in front (a registered chord takes its keys from every app), released while
//! Settings records a new one, and retried when another app held it. A failure that persists shows
//! in Settings (`Status::hotkey_problem` and `Status::board_hotkey_problem`).

use std::str::FromStr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use tauri::{AppHandle, Manager};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};

/// How often a chord another app held is tried again while it's wanted.
const RETRY_EVERY: Duration = Duration::from_secs(5);

/// Settings is recording a new chord: the old ones let their keys through until it's done.
static RECORDING: AtomicBool = AtomicBool::new(false);

/// Settings started or stopped recording a chord.
#[tauri::command(rename_all = "snake_case")]
pub fn planner_chord_recording(on: bool) {
    RECORDING.store(on, Ordering::SeqCst);
}

/// What a chord opens the panel on. Either closes it when it's open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Opens {
    /// The plan as it is.
    Plan,
    /// The player's board in the game, taking the plan over.
    Board,
}

/// A chord, registered only while it should be. Driven by the follow loop (`windows.rs`).
pub struct Hotkey {
    opens: Opens,
    /// The keys registered now.
    armed: Option<(String, Shortcut)>,
    /// Keys that failed to parse or register, and when they were last tried.
    failed: Option<(String, Instant)>,
    /// Whether the chord was wanted on the last tick, so becoming wanted again retries at once.
    was_wanted: bool,
}

impl Hotkey {
    pub fn new(opens: Opens) -> Self {
        Self {
            opens,
            armed: None,
            failed: None,
            was_wanted: false,
        }
    }

    pub fn update(&mut self, app: &AppHandle, keys: &str, wanted: bool) {
        let keys = keys.trim();
        // Recording counts only while the panel (and its Settings) is open.
        let recording = RECORDING.load(Ordering::SeqCst) && {
            let open = crate::windows::panel_open();
            if !open {
                RECORDING.store(false, Ordering::SeqCst);
            }
            open
        };
        let wanted = wanted && !recording;
        let became_wanted = wanted && !self.was_wanted;
        self.was_wanted = wanted;

        let same = self.armed.as_ref().is_some_and(|(k, _)| k == keys);
        if wanted && same {
            return;
        }
        if let Some((old, shortcut)) = self.armed.take()
            && let Err(e) = app.global_shortcut().unregister(shortcut)
        {
            log::warn!("couldn't release {old}: {e}");
        }
        if self.failed.as_ref().is_some_and(|(k, _)| k != keys) {
            self.failed = None;
            self.set_problem(app, None);
        }
        if !wanted || keys.is_empty() {
            return;
        }
        if let Some((_, at)) = &self.failed
            && !became_wanted
            && at.elapsed() < RETRY_EVERY
        {
            return;
        }
        let first_try = self.failed.is_none();
        let shortcut = match Shortcut::from_str(keys) {
            Ok(s) => s,
            Err(e) => {
                self.fail(
                    app,
                    keys,
                    first_try.then(|| format!("the planner chord {keys:?} isn't a shortcut: {e}")),
                    format!("“{keys}” isn’t a chord: record another"),
                );
                return;
            }
        };
        let handle = app.clone();
        let pressed = match self.opens {
            Opens::Plan => crate::windows::toggle_panel,
            Opens::Board => crate::windows::toggle_board,
        };
        match app
            .global_shortcut()
            .on_shortcut(shortcut, move |_, _, event| {
                if event.state == ShortcutState::Pressed {
                    pressed(&handle);
                }
            }) {
            Ok(()) => {
                if !first_try {
                    log::info!("the planner chord {keys} registered on a retry");
                    self.set_problem(app, None);
                }
                self.failed = None;
                self.armed = Some((keys.to_owned(), shortcut));
            }
            Err(e) => self.fail(
                app,
                keys,
                first_try
                    .then(|| format!("couldn't register {keys} (another app may use it): {e}")),
                format!("Another app holds {keys}: record another"),
            ),
        }
    }

    /// `keys` didn't parse or register: they're tried again later, and `problem` shows until
    /// then. `warning` (the first try's) goes to the log.
    fn fail(&mut self, app: &AppHandle, keys: &str, warning: Option<String>, problem: String) {
        if let Some(warning) = warning {
            log::warn!("{warning}");
        }
        self.failed = Some((keys.to_owned(), Instant::now()));
        self.set_problem(app, Some(problem));
    }

    fn set_problem(&self, app: &AppHandle, problem: Option<String>) {
        if let Some(shared) = app.try_state::<std::sync::Arc<crate::status::Shared>>() {
            shared.set_hotkey_problem(self.opens, problem);
        }
    }
}
