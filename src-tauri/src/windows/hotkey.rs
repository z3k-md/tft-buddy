//! The planner's chords, one to open it and one to open it with a snapshot: registered only while
//! TFT or the panel is in front (a registered chord takes its keys from every app), released while
//! Settings records a new one, and retried when another app held it. A failure that persists shows
//! in Settings (`Status::hotkey_problem` and `Status::board_hotkey_problem`).

use std::str::FromStr;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use tauri::{AppHandle, Manager};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutEvent, ShortcutState};

use crate::status::Shared;
use crate::windows::panel;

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

/// Where a chord stands with the system.
#[derive(Debug, PartialEq)]
enum Chord {
    Free,
    /// Registered with these keys.
    Armed(String),
    /// These keys didn't parse or register.
    Failed {
        keys: String,
        retry_at: Instant,
    },
}

/// What a chord needs doing.
#[derive(Debug, PartialEq)]
enum Act {
    /// Give up the keys it's registered with.
    Release,
    /// The keys that failed aren't the player's any more.
    Forget,
    Register,
}

impl Chord {
    /// The next thing to do so these keys are registered while they're wanted, and nothing is while
    /// they aren't.
    fn next(&mut self, keys: &str, wanted: bool, now: Instant) -> Option<Act> {
        let wanted = wanted && !keys.is_empty();
        match self {
            Chord::Free => wanted.then_some(Act::Register),
            Chord::Armed(armed) => (!wanted || armed != keys).then_some(Act::Release),
            Chord::Failed { keys: failed, .. } if failed != keys => Some(Act::Forget),
            Chord::Failed { retry_at, .. } if !wanted => {
                // Tried at once when it's wanted again.
                *retry_at = now;
                None
            }
            Chord::Failed { retry_at, .. } => (now >= *retry_at).then_some(Act::Register),
        }
    }
}

/// A chord, registered only while it should be. Driven by the follow loop (`follow.rs`).
pub struct Hotkey {
    opens: Opens,
    chord: Chord,
}

impl Hotkey {
    pub fn new(opens: Opens) -> Self {
        Self {
            opens,
            chord: Chord::Free,
        }
    }

    pub fn update(&mut self, app: &AppHandle, keys: &str, wanted: bool) {
        let (keys, wanted, now) = (keys.trim(), wanted && !recording(), Instant::now());
        while let Some(act) = self.chord.next(keys, wanted, now) {
            self.chord = match act {
                Act::Release => {
                    if let Chord::Armed(old) = &self.chord
                        && let Err(e) = app.global_shortcut().unregister(old.as_str())
                    {
                        log::warn!("couldn't release {old}: {e}");
                    }
                    Chord::Free
                }
                Act::Forget => {
                    self.set_problem(app, None);
                    Chord::Free
                }
                Act::Register => self.register(app, keys, now),
            };
        }
    }

    /// Registers these keys, or says in Settings why they don't work. The log hears of the first
    /// failure, and of the try that worked after one.
    fn register(&self, app: &AppHandle, keys: &str, now: Instant) -> Chord {
        let retry = self.chord != Chord::Free;
        let (warning, problem) = match Shortcut::from_str(keys) {
            Err(e) => (
                format!("the planner chord {keys:?} isn't a shortcut: {e}"),
                format!("“{keys}” isn’t a chord: record another"),
            ),
            Ok(shortcut) => {
                let handle = app.clone();
                let pressed = match self.opens {
                    Opens::Plan => panel::toggle,
                    Opens::Board => panel::toggle_on_board,
                };
                let on_press = move |_: &AppHandle, _: &Shortcut, event: ShortcutEvent| {
                    if event.state == ShortcutState::Pressed {
                        pressed(&handle);
                    }
                };
                match app.global_shortcut().on_shortcut(shortcut, on_press) {
                    Err(e) => (
                        format!("couldn't register {keys} (another app may use it): {e}"),
                        format!("Another app holds {keys}: record another"),
                    ),
                    Ok(()) => {
                        if retry {
                            log::info!("the planner chord {keys} registered on a retry");
                            self.set_problem(app, None);
                        }
                        return Chord::Armed(keys.to_owned());
                    }
                }
            }
        };
        if !retry {
            log::warn!("{warning}");
        }
        self.set_problem(app, Some(problem));
        Chord::Failed {
            keys: keys.to_owned(),
            retry_at: now + RETRY_EVERY,
        }
    }

    fn set_problem(&self, app: &AppHandle, problem: Option<String>) {
        if let Some(shared) = app.try_state::<Arc<Shared>>() {
            shared.set_hotkey_problem(self.opens, problem);
        }
    }
}

/// Whether Settings is recording a chord, which it can only while the panel is open.
fn recording() -> bool {
    if !panel::is_open() {
        RECORDING.store(false, Ordering::SeqCst);
    }
    RECORDING.load(Ordering::SeqCst)
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEYS: &str = "Ctrl+Space";

    fn failed(retry_at: Instant) -> Chord {
        Chord::Failed {
            keys: KEYS.into(),
            retry_at,
        }
    }

    #[test]
    fn a_chord_is_registered_only_while_its_wanted_and_with_the_keys_set_now() {
        let now = Instant::now();
        assert_eq!(Chord::Free.next(KEYS, true, now), Some(Act::Register));
        assert_eq!(Chord::Free.next(KEYS, false, now), None);
        assert_eq!(Chord::Free.next("", true, now), None, "no chord set");
        let mut armed = Chord::Armed(KEYS.into());
        assert_eq!(armed.next(KEYS, true, now), None);
        assert_eq!(armed.next(KEYS, false, now), Some(Act::Release));
        assert_eq!(armed.next("Alt+P", true, now), Some(Act::Release));
        assert_eq!(armed.next("", true, now), Some(Act::Release));
    }

    #[test]
    fn keys_another_app_holds_are_tried_again_after_a_pause_or_once_wanted_again() {
        let now = Instant::now();
        let later = now + RETRY_EVERY;
        let mut chord = failed(later);
        assert_eq!(chord.next(KEYS, true, now), None);
        assert_eq!(chord.next(KEYS, true, later), Some(Act::Register));
        assert_eq!(chord.next(KEYS, false, now), None);
        assert_eq!(chord.next(KEYS, true, now), Some(Act::Register));
    }

    /// Wanted or not: the problem in Settings is about keys that are gone.
    #[test]
    fn new_keys_clear_what_failed() {
        let now = Instant::now();
        for wanted in [true, false] {
            let mut chord = failed(now + RETRY_EVERY);
            assert_eq!(chord.next("Alt+P", wanted, now), Some(Act::Forget));
        }
    }
}
