//! The planner chord: registered only while TFT or the panel is in front (a registered chord takes
//! its keys from every app), released while Settings records a new one, and retried when another
//! app held it. A failure that persists shows in Settings (`Status::hotkey_problem`).

use std::str::FromStr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use tauri::{AppHandle, Manager};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};

/// How often a chord another app held is tried again while it's wanted.
const RETRY_EVERY: Duration = Duration::from_secs(5);

/// Settings is recording a new chord: the old one lets its keys through until it's done.
static RECORDING: AtomicBool = AtomicBool::new(false);

/// Settings started or stopped recording a chord.
#[tauri::command(rename_all = "snake_case")]
pub fn planner_chord_recording(on: bool) {
    RECORDING.store(on, Ordering::SeqCst);
}

/// The chord that toggles the panel, registered only while it should be. Driven by the follow
/// loop (`windows.rs`).
#[derive(Default)]
pub struct Hotkey {
    /// The keys registered now.
    armed: Option<(String, Shortcut)>,
    /// Keys that failed to parse or register, and when they were last tried.
    failed: Option<(String, Instant)>,
    /// Whether the chord was wanted on the last tick, so becoming wanted again retries at once.
    was_wanted: bool,
}

impl Hotkey {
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
            set_problem(app, None);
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
        match app
            .global_shortcut()
            .on_shortcut(shortcut, move |_, _, event| {
                if event.state == ShortcutState::Pressed {
                    crate::windows::toggle_panel(&handle);
                }
            }) {
            Ok(()) => {
                if !first_try {
                    log::info!("the planner chord {keys} registered on a retry");
                    set_problem(app, None);
                }
                self.failed = None;
                self.armed = Some((keys.to_owned(), shortcut));
            }
            Err(e) => self.fail(
                app,
                keys,
                first_try
                    .then(|| format!("couldn't register {keys} (another app may use it): {e}")),
                format!("Another app holds {keys}, so it can’t open the planner: record another"),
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
        set_problem(app, Some(problem));
    }
}

fn set_problem(app: &AppHandle, problem: Option<String>) {
    if let Some(shared) = app.try_state::<std::sync::Arc<crate::status::Shared>>() {
        shared.set_hotkey_problem(problem);
    }
}
