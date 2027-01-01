//! What the windows over the game share, all but the planner panel: each is a [`Popup`], made hidden,
//! never activated, and placed over the game on every follow tick. It's only touched when something
//! changed, and always on the main thread.

use std::sync::atomic::{AtomicIsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use tauri::{AppHandle, Manager, WindowEvent};

use crate::locks::lock;
use crate::settings::Settings;
use crate::status::Shared;
use crate::windows::native_window::{self, Rect};
use crate::windows::panel::{self, Surface};
use crate::windows::spot::{self, Keep};

/// How often a shown control is raised while nothing moved: a fallback for a topmost window (a game
/// overlay, a tooltip) that lands over it without changing the front window, which nothing else
/// would notice.
const RAISE_EVERY: Duration = Duration::from_secs(1);

/// A window over the game: a [`display`](Popup::display) or a [`control`](Popup::control).
pub struct Popup {
    /// Its page's `view` too.
    label: &'static str,
    title: &'static str,
    control: bool,
    /// `None`: it can't be dragged.
    keep: Option<Keep>,
    /// The native handle, once it exists; 0 before (and on Linux). Kept, because asking Tauri for it
    /// waits on the main thread, which may itself be waiting for a lock held here.
    raw: AtomicIsize,
    /// Only the settings, and what a window is placed by, are locked under it.
    placed: Mutex<Placed>,
}

/// What was done with a popup's window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    /// Shown, or moved.
    Move,
    /// Only raised, in case another topmost window came up.
    Raise,
    Hide,
}

impl Popup {
    /// Shows things: every click goes through it. It's never raised, so it stays beneath a panel that
    /// opens over the game after it, and it goes beneath one open on the desk.
    pub const fn display(label: &'static str, title: &'static str) -> Self {
        Self {
            label,
            title,
            control: false,
            keep: None,
            raw: AtomicIsize::new(0),
            placed: Mutex::new(Placed::NOWHERE),
        }
    }

    /// Takes clicks: it's raised now and then, though never over the open panel.
    pub const fn control(label: &'static str, title: &'static str) -> Self {
        let mut popup = Self::display(label, title);
        popup.control = true;
        popup
    }

    /// The player can drag it, and `keep` puts where they left it in the settings.
    pub const fn dragged(mut self, keep: Keep) -> Self {
        self.keep = Some(keep);
        self
    }

    /// Builds the window, hidden, at this size in logical pixels.
    pub fn create(&'static self, app: &AppHandle, (w, h): (f64, f64)) -> tauri::Result<()> {
        let window = native_window::floating(app, self.label, self.title)
            .focusable(false)
            .inner_size(w, h)
            .build()?;
        let moving = window.clone();
        window.on_window_event(move |event| match event {
            WindowEvent::Moved(to) if self.keep.is_some() => {
                let to = native_window::moved_to(&moving, *to);
                self.moved(&moving.state::<Arc<Shared>>(), to);
            }
            // Alt+F4: the app has one of each, made once.
            WindowEvent::CloseRequested { api, .. } => api.prevent_close(),
            _ => {}
        });
        let Some(raw) = native_window::handle(&window) else {
            return Ok(());
        };
        self.raw.store(raw, Ordering::SeqCst);
        app.run_on_main_thread(move || {
            if !self.control
                && let Err(e) = window.set_ignore_cursor_events(true)
            {
                log::warn!("the {} window may take clicks: {e}", self.label);
            }
            native_window::popup(raw, !self.control);
            if self.keep.is_some() {
                native_window::keep_drags_inside(raw);
            }
        })
    }

    /// Shows the window where `place` wants it with these settings, or hides it (`None`), and says
    /// what changed. Never while the player drags it.
    pub fn follow(
        &'static self,
        app: &AppHandle,
        place: impl FnOnce(&Settings) -> Option<Rect>,
    ) -> Option<Change> {
        let raw = self.raw();
        if raw == 0 || native_window::dragging(raw) {
            return None;
        }
        let shared = app.state::<Arc<Shared>>();
        let change = {
            let mut placed = lock(&self.placed);
            // Read under the lock a drag keeps the spot under ([`spot::dragged`]).
            placed.follow(place(&shared.settings.get()), Instant::now())
        };
        let change = change.filter(|c| self.control || *c != Change::Raise)?;
        let _ = app.run_on_main_thread(move || self.apply(change));
        Some(change)
    }

    /// Puts the window where it's wanted by now: several threads may place one, and the main thread
    /// hears of it later.
    fn apply(&self, change: Change) {
        let raw = self.raw();
        // The lock goes at once: Windows says the window moved while it's being placed.
        let Some(rect) = self.shown() else {
            return native_window::hide(raw);
        };
        let panel = panel::opened().filter(|panel| self.goes_beneath(panel.on));
        let above = panel.and_then(|_| panel::open_handle());
        match change {
            Change::Raise => native_window::raise(raw, above),
            Change::Move | Change::Hide => native_window::place(raw, rect, above),
        }
    }

    /// Whether it's kept beneath a panel open there.
    fn goes_beneath(&self, panel: Surface) -> bool {
        self.control || panel == Surface::Desk
    }

    fn moved(&self, shared: &Shared, to: (i32, i32)) {
        if let Some(keep) = self.keep
            && let Some(at) = &mut lock(&self.placed).at
        {
            spot::dragged(shared, self.raw(), at, to, keep);
        }
    }

    /// Where it is, while it's shown.
    pub fn shown(&self) -> Option<Rect> {
        let placed = lock(&self.placed);
        placed.at.filter(|_| placed.shown)
    }

    pub fn dragging(&self) -> bool {
        native_window::dragging(self.raw())
    }

    pub fn has_keyboard(&self) -> bool {
        native_window::has_keyboard(self.raw())
    }

    /// Cuts the window down to these rectangles, in its own pixels.
    pub fn cut_to(&'static self, app: &AppHandle, region: Vec<Rect>) {
        let _ = app.run_on_main_thread(move || native_window::set_region(self.raw(), &region));
    }

    /// Has a display take clicks for now, or let them through again.
    pub fn take_clicks(&'static self, app: &AppHandle, take: bool) {
        let _ = app.run_on_main_thread(move || native_window::pass_clicks(self.raw(), !take));
    }

    fn raw(&self) -> isize {
        self.raw.load(Ordering::SeqCst)
    }
}

/// Where a popup was last put, and when it was last raised.
#[derive(Debug)]
struct Placed {
    /// Kept while it's hidden.
    at: Option<Rect>,
    shown: bool,
    raised: Option<Instant>,
}

impl Placed {
    const NOWHERE: Self = Self {
        at: None,
        shown: false,
        raised: None,
    };

    /// The window is wanted at `target`, or hidden (`None`): what to do about it, if anything.
    fn follow(&mut self, target: Option<Rect>, now: Instant) -> Option<Change> {
        if target.is_none() {
            return std::mem::take(&mut self.shown).then_some(Change::Hide);
        }
        let moves = !self.shown || self.at != target;
        let long_ago = |at| now.saturating_duration_since(at) >= RAISE_EVERY;
        if !moves && !self.raised.is_none_or(long_ago) {
            return None;
        }
        *self = Self {
            at: target,
            shown: true,
            raised: Some(now),
        };
        Some(if moves { Change::Move } else { Change::Raise })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::windows::native_window::rect_at;

    const A: Rect = rect_at(10, 20, 89, 89);
    const B: Rect = rect_at(30, 20, 89, 89);

    #[test]
    fn a_popup_moves_on_change_and_is_raised_once_a_second() {
        let t0 = Instant::now();
        let mut p = Placed::NOWHERE;
        let mut at = |ms: u64, target| p.follow(target, t0 + Duration::from_millis(ms));
        // Nothing to hide before it was ever shown.
        assert_eq!(at(0, None), None);
        assert_eq!(at(0, Some(A)), Some(Change::Move));
        // The same spot each follow tick: left alone, then raised once a second.
        assert_eq!(at(50, Some(A)), None);
        assert_eq!(at(999, Some(A)), None);
        assert_eq!(at(1000, Some(A)), Some(Change::Raise));
        assert_eq!(at(1050, Some(A)), None);
        // A new spot moves it at once, and starts the second again.
        assert_eq!(at(1100, Some(B)), Some(Change::Move));
        assert_eq!(at(2000, Some(B)), None);
        // Hidden once; shown again it moves, even to the same spot.
        assert_eq!(at(2050, None), Some(Change::Hide));
        assert_eq!(at(2100, None), None);
        assert_eq!(at(2150, Some(B)), Some(Change::Move));
    }

    /// Nothing the app draws covers a planner open on the desk; over the game the marks may.
    #[test]
    fn only_a_display_over_the_game_may_cover_the_panel() {
        let (display, control) = (Popup::display("d", ""), Popup::control("c", ""));
        assert!(!display.goes_beneath(Surface::Game));
        assert!(display.goes_beneath(Surface::Desk));
        assert!(control.goes_beneath(Surface::Game) && control.goes_beneath(Surface::Desk));
    }

    /// Windows tells of a popup's own move too, maybe once it's wanted elsewhere.
    #[cfg(windows)]
    #[test]
    fn a_move_is_kept_as_the_players_only_while_they_drag() {
        use crate::settings::SettingsStore;
        use crate::windows::native_window::testing::Hidden;
        use crate::windows::spot::centre_of;

        let shared = Shared::new(SettingsStore::open("unsaved.json".into()));
        let popup = Popup::control("test", "").dragged(|settings, client, at| {
            settings.windows.button_pos = Some(centre_of(client, at));
        });
        let window = Hidden::new();
        native_window::keep_drags_inside(window.0);
        popup.raw.store(window.0, Ordering::SeqCst);
        let put = |target| lock(&popup.placed).follow(target, Instant::now());
        let kept = || shared.settings.get().windows.button_pos;

        put(Some(A));
        let drag = window.drag();
        popup.moved(&shared, (30, 20));
        assert_eq!(kept(), None, "no game to keep it over");

        let client = rect_at(0, 0, 1000, 500);
        shared.set_window(Some(buddy_capture::GameWindow {
            id: 1,
            pid: 1,
            client,
            scale: 1,
            minimized: false,
            foreground: true,
        }));
        popup.moved(&shared, (10, 20));
        assert_eq!(kept(), None, "where it was");
        popup.moved(&shared, (30, 20));
        assert_eq!(kept(), Some(centre_of(client, B)));
        // It's there already, so wanting it there takes no move.
        assert_eq!(put(Some(B)), None);

        drop(drag);
        put(Some(A));
        popup.moved(&shared, (30, 20));
        popup.moved(&shared, (500, 300));
        assert_eq!(kept(), Some(centre_of(client, B)), "its own moves");
    }
}
