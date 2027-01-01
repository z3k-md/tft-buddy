//! Tells the features of the live match.
//!
//! This is the only place that says which source knows the match: today the screen reader
//! ([`ScreenSource`]). The features (the plan strip, Snapshot and the star log, through the planner)
//! take a `buddy_match` state and know nothing of where it came from. The shop marks don't come this
//! way: the shop worker reads the shop on every frame, for marks that are never late
//! (`crate::live::shop_worker`).
//!
//! A match is on while the reader saw a round or the player list in the last [`FRESH_MS`], and for
//! [`MATCH_HOLD`] after. An open window is no sign of one: TFT keeps its window between matches.
//! When frames stop coming the match is taken as gone after [`STALL`], and when the window closes
//! or is minimized, at once.

use std::sync::Arc;
use std::time::{Duration, Instant};

use buddy_capture::GameWindow;
use buddy_gamestate::{GameState, Hub};
use buddy_match::{MatchSource, MatchUpdate};
use buddy_system::now_ms;
use tauri::{AppHandle, Manager};

use crate::DEV;
use crate::dev::perf;
use crate::live::screen_reader::{ScreenReader, Watched};
use crate::planner::Planner;
use crate::status::Shared;
use crate::threads;
use crate::windows::debug_panel::DebugPanel;

/// How often the features get the state while the reader reads nothing new, so they see its values
/// grow old.
const UPDATE_EVERY: Duration = Duration::from_millis(200);
/// How often to look for a game while there's none to read.
const POLL: Duration = Duration::from_secs(1);
/// How long a match stays on after the last frame that showed it, so a missed read doesn't
/// flicker what's shown for it.
const MATCH_HOLD: Duration = Duration::from_secs(5);
/// How recently a round or a player must have been seen for a match to be on. The state keeps the
/// last value it read, even when nothing can be read any more, so an older one proves nothing.
const FRESH_MS: u64 = 2_000;
/// How long without a frame before the capture counts as stalled and the match as gone.
const STALL: Duration = Duration::from_secs(3);

/// Follows the live match, as `reader` sees it, for the life of the app.
pub fn start(app: &AppHandle, reader: Arc<ScreenReader>) {
    let planner = app.state::<Arc<Planner>>().inner().clone();
    let shared = app.state::<Arc<Shared>>().inner().clone();
    let source = ScreenSource {
        reader,
        presence: Presence::default(),
        shared: shared.clone(),
        dev: Reports {
            told: perf::News::default(),
            debug: DEV.then(|| DebugPanel::new(app.clone())),
        },
    };
    threads::spawn("buddy-gamestate", "the game-state reader", move || {
        feed(source, &planner, &shared);
    });
}

/// Hands the planner everything `source` says of the match.
fn feed(mut source: impl MatchSource, planner: &Planner, shared: &Shared) {
    source.follow(&mut |update| {
        let settings = shared.settings.get();
        // The switch that turns the shop marks off hides the strip too.
        let show_strip = settings.shop_marks && settings.plan_strip;
        planner.match_update(update, show_strip);
    });
}

/// The match a [`ScreenReader`] sees.
struct ScreenSource {
    reader: Arc<ScreenReader>,
    presence: Presence,
    shared: Arc<Shared>,
    dev: Reports,
}

impl MatchSource for ScreenSource {
    fn follow(&mut self, update: &mut dyn FnMut(MatchUpdate<'_>)) {
        let mut news = 0;
        loop {
            if self.look(update) {
                news = self.reader.hub.wait(news, UPDATE_EVERY);
            } else {
                std::thread::sleep(POLL);
            }
        }
    }
}

impl ScreenSource {
    /// Tells of what the reader has now. Returns whether there's a game to read.
    fn look(&mut self, update: &mut dyn FnMut(MatchUpdate<'_>)) -> bool {
        let watched = self.reader.watched();
        let Some(game) = &watched.game else {
            self.dev.no_game();
            update(MatchUpdate::Nothing);
            return false;
        };
        let _span = buddy_perf::span("reader.publish");
        let state = self.reader.hub.state();
        let now = Instant::now();
        let on = self.presence.of(&watched, On::screen(&state), now);
        // A still lobby sends no frames: what was last seen stands.
        if live(&watched, now) {
            self.shared.saw_game(game.pid, on != On::Nothing, now);
        }
        let playing = (on == On::Match).then_some(game);
        self.dev
            .around(&self.reader.hub, &state, playing, || match on {
                On::Match => update(MatchUpdate::Match(&state.match_state())),
                On::Loading => update(MatchUpdate::Loading),
                On::Nothing => update(MatchUpdate::Nothing),
            });
        true
    }
}

/// What dev builds show and time of the reader at work.
struct Reports {
    told: perf::News,
    debug: Option<DebugPanel>,
}

impl Reports {
    fn no_game(&self) {
        if let Some(debug) = &self.debug {
            debug.hide();
        }
    }

    /// Calls `tell`, which tells the features of `state`, and times how long the news in it took to
    /// reach them. `playing`: the game, while a match is on in it.
    fn around(
        &mut self,
        hub: &Hub,
        state: &GameState,
        playing: Option<&GameWindow>,
        tell: impl FnOnce(),
    ) {
        perf::saw(state);
        if playing.is_some() {
            hub.log_ages();
        }
        tell();
        if playing.is_some() {
            self.told.told(state);
        }
        if let Some(debug) = &mut self.debug {
            debug.update(state, playing);
        }
    }
}

/// What the game's window is at.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum On {
    Match,
    Loading,
    Nothing,
}

impl On {
    /// What the screen showed in the last [`FRESH_MS`].
    fn screen(state: &GameState) -> On {
        let now_ms = now_ms();
        if state.in_match(now_ms, FRESH_MS) {
            On::Match
        } else if state.loading_shown(now_ms, FRESH_MS) {
            On::Loading
        } else {
            On::Nothing
        }
    }
}

/// Whether frames are coming.
fn live(watched: &Watched, now: Instant) -> bool {
    let last = watched.last_frame;
    last.is_some_and(|t| now.duration_since(t) < STALL)
}

/// Keeps a match on through a missed read.
#[derive(Default)]
struct Presence {
    /// The [`Watched::run`] it's of.
    run: u64,
    /// When a frame last showed a match.
    seen_match: Option<Instant>,
}

impl Presence {
    /// What the window is at, given what its `screen` last showed, which counts for nothing once
    /// frames stop coming.
    fn of(&mut self, watched: &Watched, screen: On, now: Instant) -> On {
        if watched.run != self.run {
            (self.run, self.seen_match) = (watched.run, None);
        }
        if !live(watched, now) {
            return On::Nothing;
        }
        if screen == On::Match {
            self.seen_match = Some(now);
        }
        let held = self
            .seen_match
            .is_some_and(|t| now.duration_since(t) < MATCH_HOLD);
        if held { On::Match } else { screen }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What's on at `at`, with a frame every 100 ms up to `last_frame` that shows a match up to
    /// `shown` and `after` it from then on.
    fn on(shown: u64, after: On, last_frame: u64, at: u64) -> On {
        let start = Instant::now();
        let (mut presence, mut watched) = (Presence::default(), Watched::default());
        let mut on = On::Nothing;
        for ms in (0..=at).step_by(100) {
            let now = start + Duration::from_millis(ms);
            if ms <= last_frame {
                watched.last_frame = Some(now);
            }
            let screen = if ms <= shown { On::Match } else { after };
            on = presence.of(&watched, screen, now);
        }
        on
    }

    #[test]
    fn a_missed_read_doesnt_end_the_match_until_the_hold_is_over() {
        for after in [On::Nothing, On::Loading] {
            assert_eq!(on(1_000, after, 10_000, 1_000), On::Match);
            assert_eq!(on(1_000, after, 10_000, 5_900), On::Match);
            assert_eq!(on(1_000, after, 10_000, 6_000), after);
        }
    }

    /// However recently a match was shown, and whatever the reader still holds.
    #[test]
    fn a_stalled_capture_ends_the_match_at_once() {
        assert_eq!(on(9_000, On::Nothing, 1_000, 3_900), On::Match);
        assert_eq!(on(9_000, On::Nothing, 1_000, 4_000), On::Nothing);
    }

    #[test]
    fn a_window_that_comes_back_has_no_match_until_it_shows_one() {
        let now = Instant::now();
        let (mut presence, mut watched) = (Presence::default(), Watched::default());
        assert_eq!(
            presence.of(&watched, On::Match, now),
            On::Nothing,
            "no frame yet"
        );
        watched.last_frame = Some(now);
        assert_eq!(presence.of(&watched, On::Match, now), On::Match);
        watched.run += 1;
        assert_eq!(presence.of(&watched, On::Nothing, now), On::Nothing);
    }
}
