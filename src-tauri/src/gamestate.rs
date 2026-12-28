//! The screen reader as the app's source of match state ([`ScreenSource`]).
//!
//! It captures whole frames of the game, up to [`FPS`] a second, through `buddy_capture` like the
//! shop service, and hands each to `buddy_gamestate`'s hub: the hub cuts the frame into its regions,
//! drops it, and reads each region on a thread of its own. Every [`UPDATE_EVERY`] what it knows goes
//! out as a `buddy_match` state, which is all the app's features see of it (`crate::live_match`), and
//! whole to dev builds' stats window (`crate::stats_window`).
//!
//! A match is on while a round or the player list was seen in a cut the lanes took in the last
//! [`FRESH_MS`], and for [`MATCH_HOLD`] after. TFT keeps its window between matches, so the lobby
//! has none; a capture that stops sending frames ends it after [`STALL`].
//!
//! No frame is kept, and a release build keeps nothing it reads. Dev builds save cuts with new
//! pixels to a dataset, in `dataset` under the app's cache folder, a few per region per game
//! (`buddy_gamestate::collector`), to be labelled and scored against. Hiding what's shown in
//! Settings stops none of it.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use buddy_capture::{
    CaptureConfig, RowPicker, find_game_window, refresh_game_window, start_capture,
};
use buddy_gamestate::collector::Collector;
use buddy_gamestate::hub::MakeOcr;
use buddy_gamestate::{GameProcess, Hub};
use buddy_match::{MatchSource, MatchState};
use buddy_planner::Catalog;
use buddy_vision::ocr::TextReader;
use crossbeam_channel::RecvTimeoutError;
use tauri::AppHandle;

use crate::stats_window::StatsWindow;
use crate::status::Shared;

/// Every build reads the game state. Only dev builds also save cuts of it, log it, and show it in
/// the stats window.
pub const DEV: bool = cfg!(debug_assertions);
/// Frames captured a second, at most.
pub const FPS: f64 = 10.0;
/// How often what's known goes out.
const UPDATE_EVERY: Duration = Duration::from_millis(200);
/// How often the game window is looked for, and re-checked while captured.
const POLL: Duration = Duration::from_secs(1);
/// How long a match stays on after the last frame that showed it, so a missed read doesn't
/// flicker what's shown for it.
const MATCH_HOLD: Duration = Duration::from_secs(5);
/// How recently a round or a player must have been seen to show a match: the state holds what it
/// last knew, through covered cuts and a stuck lane alike, and that's no evidence.
const FRESH_MS: u64 = 2_000;
/// How long without a frame before the capture counts as stalled and the match as gone.
const STALL: Duration = Duration::from_secs(3);

/// Whether a match is on, from the frames that come and what they show.
#[derive(Default)]
struct Presence {
    last_frame: Option<Instant>,
    /// When a frame last showed a match.
    seen_match: Option<Instant>,
}

impl Presence {
    /// A frame came.
    fn frame(&mut self, now: Instant) {
        self.last_frame = Some(now);
    }

    /// Whether frames are coming.
    fn live(&self, now: Instant) -> bool {
        self.last_frame
            .is_some_and(|t| now.duration_since(t) < STALL)
    }

    /// Whether a match is on; `shown` says whether the reader sees one now. Without frames what it
    /// sees is old, and counts for nothing.
    fn in_match(&mut self, shown: bool, now: Instant) -> bool {
        if !self.live(now) {
            return false;
        }
        if shown {
            self.seen_match = Some(now);
        }
        self.seen_match
            .is_some_and(|t| now.duration_since(t) < MATCH_HOLD)
    }
}

/// Reads the match off the game's window.
pub struct ScreenSource {
    /// Where the collector keeps cuts, in dev builds.
    dataset: Option<PathBuf>,
    stats: Option<StatsWindow>,
    /// Hears whether a game is on the screen.
    shared: Arc<Shared>,
}

impl ScreenSource {
    /// Names what it reads by `catalog`.
    pub fn new(
        app: AppHandle,
        shared: Arc<Shared>,
        catalog: Arc<Catalog>,
        cache_dir: &Path,
    ) -> Self {
        if !buddy_gamestate::set::use_catalog(catalog) {
            log::warn!("game-state reader: names things by the bundled catalog");
        }
        Self {
            dataset: DEV.then(|| cache_dir.join("dataset")),
            stats: DEV.then(|| StatsWindow::new(app)),
            shared,
        }
    }
}

/// A text reader for one lane's thread.
fn make_ocr() -> Arc<dyn TextReader> {
    #[cfg(any(windows, target_os = "macos"))]
    match buddy_vision::ocr::OsOcr::new() {
        Ok(ocr) => return Arc::new(ocr),
        Err(e) => log::warn!("game-state reader: no OCR for a lane ({e})"),
    }
    Arc::new(buddy_vision::ocr::NoOcr)
}

impl MatchSource for ScreenSource {
    fn follow(&mut self, update: &mut dyn FnMut(Option<&MatchState>)) {
        let make: MakeOcr = Arc::new(make_ocr);
        let collector = self
            .dataset
            .clone()
            .map(|dir| Arc::new(Collector::new(dir)));
        let hub = match Hub::start(make, collector) {
            Ok(hub) => hub,
            Err(e) => {
                log::warn!("couldn't start the game-state reader: {e}");
                return;
            }
        };
        log::info!("reading the game state at up to {FPS} fps");
        if let Some(dir) = &self.dataset {
            log::info!("dev: collecting cuts into {}", dir.display());
        }

        loop {
            // No match until the reader sees one.
            if let Some(stats) = &self.stats {
                stats.hide();
            }
            update(None);
            let game = match find_game_window() {
                Some(g) if !g.minimized => g,
                _ => {
                    std::thread::sleep(POLL);
                    continue;
                }
            };
            let config = CaptureConfig {
                name: "reader",
                min_interval: Duration::from_secs_f64(1.0 / FPS),
                rows: RowPicker::new(|_, h| 0..h),
            };
            let capture = match start_capture(&game, config) {
                Ok(c) => c,
                Err(e) => {
                    log::warn!("game-state reader: couldn't capture the game: {e}");
                    std::thread::sleep(Duration::from_secs(10));
                    continue;
                }
            };
            hub.restart(Some(GameProcess {
                pid: game.pid,
                t_ms: crate::status::now_ms(),
            }));
            self.shared.lost_sight_of_game();
            let mut presence = Presence::default();
            let mut game = game;
            let mut checked = Instant::now();
            let mut updated = Instant::now();
            loop {
                if checked.elapsed() >= POLL {
                    checked = Instant::now();
                    match refresh_game_window(&game) {
                        Some(g) if !g.minimized => game = g,
                        _ => break,
                    }
                }
                if capture.is_finished() {
                    break;
                }
                match capture.frames().recv_timeout(Duration::from_millis(250)) {
                    Ok(frame) => {
                        let t_ms = frame.t_ms();
                        hub.submit(&frame.image, t_ms);
                        // Its buffer takes the next one.
                        drop(frame);
                        presence.frame(Instant::now());
                    }
                    Err(RecvTimeoutError::Timeout) => {}
                    Err(RecvTimeoutError::Disconnected) => break,
                }
                if updated.elapsed() >= UPDATE_EVERY {
                    updated = Instant::now();
                    let _span = buddy_perf::span("reader.publish");
                    let state = hub.state();
                    crate::perf::saw(&state);
                    let (now, now_ms) = (Instant::now(), crate::status::now_ms());
                    let in_match = presence.in_match(state.in_match(now_ms, FRESH_MS), now);
                    // A still lobby sends no frames: what was last seen stands.
                    if presence.live(now) {
                        let loading = state.loading_shown(now_ms, FRESH_MS);
                        self.shared.saw_game(game.pid, in_match || loading);
                    }
                    update(in_match.then(|| state.match_state()).as_ref());
                    if let Some(stats) = &mut self.stats {
                        stats.update(&state, in_match.then_some(&game));
                    }
                }
            }
            capture.stop();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A frame every 100 ms up to `last_frame`, and whether a match is on at `at`, when it was
    /// last shown at `shown`.
    fn on(shown: Option<u64>, last_frame: u64, at: u64) -> bool {
        let start = Instant::now();
        let mut presence = Presence::default();
        let mut on = false;
        for ms in (0..=at).step_by(100) {
            let now = start + Duration::from_millis(ms);
            if ms <= last_frame {
                presence.frame(now);
            }
            on = presence.in_match(shown.is_some_and(|until| ms <= until), now);
        }
        on
    }

    #[test]
    fn the_lobby_has_no_match() {
        assert!(!on(None, 10_000, 10_000));
        assert!(
            !Presence::default().in_match(true, Instant::now()),
            "no frame yet"
        );
    }

    #[test]
    fn a_missed_read_doesnt_end_the_match_until_the_hold_is_over() {
        assert!(on(Some(1_000), 10_000, 1_000));
        assert!(on(Some(1_000), 10_000, 5_900));
        assert!(!on(Some(1_000), 10_000, 6_000));
    }

    /// However recently a match was shown, and whatever the reader still holds.
    #[test]
    fn a_stalled_capture_ends_the_match_at_once() {
        assert!(on(Some(9_000), 1_000, 3_900));
        assert!(!on(Some(9_000), 1_000, 4_000));
    }
}
