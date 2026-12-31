//! The screen reader as the app's source of match state ([`ScreenSource`]).
//!
//! [`ScreenReader`] sees whole frames of the game in the shop service's capture (`crate::live::service`),
//! up to [`FPS`] a second, or [`FIGHT_FPS`] in a fight, where little of use changes. It hands each to
//! `buddy_gamestate`'s hub, which looks at it where the capture has it, copies out the regions that
//! have changed and reads each on a thread of its own. The shop comes to it read, by the shop
//! service. What nothing shows yet is left unread unless Settings says otherwise
//! (`Settings::read_extras`).
//!
//! As soon as it knows something new of the match, and every [`UPDATE_EVERY`] besides, what it knows
//! goes out as a `buddy_match` state, which is all the app's features see of it
//! (`crate::live::live_match`), and whole to dev builds' stats window every [`UPDATE_EVERY`]
//! (`crate::windows::stats_window`).
//!
//! A match is on while a round or the player list was seen in a cut the lanes took in the last
//! [`FRESH_MS`], and for [`MATCH_HOLD`] after. TFT keeps its window between matches, so the lobby
//! has none; a capture that stops sending frames ends it after [`STALL`], and a window that closes
//! or is minimized at once.
//!
//! While there's no match and none is loading, nobody needs the frames: after [`REST_AFTER`] of
//! that, the capture [rests](Quiet). Not before the planner has the last match over, though: it
//! tells by reads that show no shop. No shop is copied or read, and a frame is looked at every
//! [`GLANCE`], only to see a match begin.
//!
//! No frame is kept, and a release build keeps nothing it reads. Dev builds save cuts with new
//! pixels to a dataset ([`bench::dataset`]), a few per region per game (`buddy_gamestate::collector`), to be labelled and scored against. Hiding what's shown in
//! Settings stops none of it.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use buddy_capture::{GameWindow, RawFrame, Watcher};
use buddy_gamestate::collector::Collector;
use buddy_gamestate::gate::Scene;
use buddy_gamestate::hub::MakeOcr;
use buddy_gamestate::layout::Screen;
use buddy_gamestate::pipelines::loading;
use buddy_gamestate::state::ShopSlot;
use buddy_gamestate::{GameProcess, Hub, Lanes};
use buddy_match::{MatchSource, Sight};
use buddy_set::Catalog;
use buddy_vision::Frame;
use buddy_vision::layout::SHOP_SLOTS;
use buddy_vision::ocr::TextReader;
use buddy_vision::shop::{CardRead, ShopRead, hud_offset};
use tauri::AppHandle;

use crate::locks::lock;
use crate::status::Shared;
use crate::windows::stats_window::StatsWindow;

/// Every build reads the game state. Only dev builds also save cuts of it, log it, and show it in
/// the stats window.
pub const DEV: bool = cfg!(debug_assertions);
/// Frames read a second, at most: of the board, as the rest is looked at less often
/// (`buddy_gamestate::ingress`).
pub const FPS: f64 = 30.0;
/// The same in a fight, when there's no board to read.
pub const FIGHT_FPS: f64 = 10.0;
/// How long nothing of a match must have shown before the capture rests: in one, the screen goes
/// without a sign of it for a few seconds at most.
const REST_AFTER: Duration = Duration::from_secs(10);
/// How often a frame is looked at then. Nothing but the screen says that a match begins, and its
/// loading screen is up for longer than this; it's well within [`STALL`].
const GLANCE: Duration = Duration::from_secs(1);
/// How often a read of the shop is taken from the shop service, which reads it on every frame.
const SHOP_EVERY: Duration = Duration::from_millis(100);
/// How often what's known goes out while none of it is new: how long ago it was seen is.
const UPDATE_EVERY: Duration = Duration::from_millis(200);
/// How often that is said while there's no game to read.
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

/// Since when no frame has shown a match, or one loading, with the planner's last one over; `None`
/// while the last frame did, or before the first.
#[derive(Default)]
struct Quiet(Option<Instant>);

impl Quiet {
    fn saw(&mut self, game: bool, now: Instant) {
        self.0 = (!game).then(|| self.0.unwrap_or(now));
    }

    /// Whether that's long enough for the capture to rest.
    fn rests(&self, now: Instant) -> bool {
        self.0
            .is_some_and(|since| now.saturating_duration_since(since) >= REST_AFTER)
    }
}

/// Whether a frame that shows no match by [`Scene`] has a sign of one after all: its loading
/// screen, or a shop, whose highlights don't wait for the reader to know the match.
fn shows_a_game(frame: Frame<'_>) -> bool {
    let _span = buddy_perf::span("reader.idle");
    let screen = Screen::new(frame.width(), frame.height());
    loading::shown(frame, &screen) || hud_offset(frame).is_some()
}

/// The game window being read.
#[derive(Default, Clone)]
struct Watched {
    /// `None` while there's none, or it's minimized.
    game: Option<GameWindow>,
    /// Goes up with every window that comes, or comes back.
    run: u64,
    last_frame: Option<Instant>,
}

/// The shop service's reads since the hub was last given one.
#[derive(Default)]
struct ShopReads {
    given: Option<Instant>,
    /// The cards that changed in any of them.
    changed: [bool; SHOP_SLOTS],
}

impl ShopReads {
    /// Notes a read with these cards changed. The cards changed since the hub was last given one,
    /// if it's due another.
    fn note(&mut self, changed: [bool; SHOP_SLOTS], now: Instant) -> Option<[bool; SHOP_SLOTS]> {
        for (all, new) in self.changed.iter_mut().zip(changed) {
            *all |= new;
        }
        let given = self.given;
        if given.is_some_and(|at| now.saturating_duration_since(at) < SHOP_EVERY) {
            return None;
        }
        self.given = Some(now);
        Some(std::mem::take(&mut self.changed))
    }
}

/// Whether the planner has a match under way.
pub type MatchOn = Box<dyn Fn() -> bool + Send + Sync>;

/// Reads the game state out of the frames of the shop service's capture.
pub struct ScreenReader {
    hub: Hub,
    watched: Mutex<Watched>,
    shop: Mutex<ShopReads>,
    /// The last frame showed a fight.
    fight: AtomicBool,
    quiet: Mutex<Quiet>,
    match_on: MatchOn,
    /// Hears whether a game is on the screen.
    shared: Arc<Shared>,
}

impl ScreenReader {
    /// Names what it reads by `catalog`.
    pub fn start(
        shared: Arc<Shared>,
        catalog: Arc<Catalog>,
        dataset: PathBuf,
        match_on: MatchOn,
    ) -> std::io::Result<Self> {
        if !buddy_gamestate::set::use_catalog(catalog) {
            log::warn!("game-state reader: names things by the bundled catalog");
        }
        let make: MakeOcr = Arc::new(make_ocr);
        // Where the collector keeps cuts, in dev builds.
        let dataset = DEV.then_some(dataset);
        if let Some(dir) = &dataset {
            log::info!("dev: collecting cuts into {}", dir.display());
        }
        let hub = Hub::start(make, dataset.map(|dir| Arc::new(Collector::new(dir))))?;
        log::info!("reading the game state at up to {FPS} fps, {FIGHT_FPS} in fights");
        Ok(Self {
            hub,
            watched: Mutex::default(),
            shop: Mutex::default(),
            fight: AtomicBool::new(false),
            quiet: Mutex::default(),
            match_on,
            shared,
        })
    }

    /// The window the frames are of from now on, `None` for none worth reading, and whether to read
    /// what nothing shows. A window it wasn't watching is read from scratch.
    pub fn watch(&self, game: Option<GameWindow>, extras: bool) {
        self.hub.read_only(Lanes {
            extras,
            shop: false,
        });
        let mut watched = lock(&self.watched);
        let window = |g: &GameWindow| (g.hwnd, g.pid);
        if let Some(game) = &game
            && watched.game.as_ref().map(window) != Some(window(game))
        {
            self.hub.restart(Some(GameProcess {
                pid: game.pid,
                t_ms: crate::status::now_ms(),
            }));
            self.shared.lost_sight_of_game();
            self.fight.store(false, Ordering::Relaxed);
            *lock(&self.quiet) = Quiet::default();
            watched.run += 1;
            watched.last_frame = None;
        }
        watched.game = game;
    }

    fn watched(&self) -> Watched {
        lock(&self.watched).clone()
    }

    /// Takes the shop as the shop service read it in a frame captured at `t_ms`.
    pub fn shop(&self, read: &ShopRead, t_ms: u64) {
        let changed = std::array::from_fn(|i| read.cards[i].changed);
        let Some(changed) = lock(&self.shop).note(changed, Instant::now()) else {
            return;
        };
        let slot = |(card, changed): (&CardRead, bool)| ShopSlot {
            name: (!card.name.is_empty()).then(|| card.name.clone()),
            unread: card.name.is_empty() && card.occupied,
            changed,
        };
        let cards = || read.cards.iter().zip(changed).map(slot).collect();
        self.hub.shop(read.visible.then(cards), t_ms, read.ms);
    }

    /// Waits until the cuts kept so far are written, at exit.
    pub fn flush(&self) {
        self.hub.flush();
    }
}

impl Watcher for ScreenReader {
    fn interval(&self) -> Duration {
        if self.resting() {
            return GLANCE;
        }
        let fight = self.fight.load(Ordering::Relaxed);
        Duration::from_secs_f64(1.0 / if fight { FIGHT_FPS } else { FPS })
    }

    fn resting(&self) -> bool {
        lock(&self.quiet).rests(Instant::now())
    }

    fn see(&self, frame: RawFrame<'_>) {
        if lock(&self.watched).game.is_none() {
            return;
        }
        let t_ms = frame.t_ms();
        let Some(frame) = Frame::new(frame.pixels, frame.pitch, frame.width, frame.height) else {
            return;
        };
        let scene = self.hub.submit(frame, t_ms);
        self.fight.store(scene == Scene::Fight, Ordering::Relaxed);
        let now = Instant::now();
        lock(&self.watched).last_frame = Some(now);
        let game = scene != Scene::Off || (self.match_on)() || shows_a_game(frame);
        lock(&self.quiet).saw(game, now);
    }
}

/// Follows the match a [`ScreenReader`] sees.
pub struct ScreenSource {
    reader: Arc<ScreenReader>,
    stats: Option<StatsWindow>,
    shared: Arc<Shared>,
}

impl ScreenSource {
    pub fn new(app: AppHandle, shared: Arc<Shared>, reader: Arc<ScreenReader>) -> Self {
        Self {
            reader,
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
    fn follow(&mut self, update: &mut dyn FnMut(Sight<'_>)) {
        let mut run = 0;
        let mut presence = Presence::default();
        let mut told = crate::dev::perf::News::default();
        let mut news = 0;
        let mut stats_due = Instant::now();
        loop {
            let watched = self.reader.watched();
            if watched.run != run {
                run = watched.run;
                presence = Presence::default();
            }
            let Some(game) = watched.game else {
                if let Some(stats) = &self.stats {
                    stats.hide();
                }
                update(Sight::Nothing);
                std::thread::sleep(POLL);
                continue;
            };
            presence.last_frame = watched.last_frame;
            {
                let _span = buddy_perf::span("reader.publish");
                let state = self.reader.hub.state();
                crate::dev::perf::saw(&state);
                let (now, now_ms) = (Instant::now(), crate::status::now_ms());
                let in_match = presence.in_match(state.in_match(now_ms, FRESH_MS), now);
                let loading = presence.live(now) && state.loading_shown(now_ms, FRESH_MS);
                // A still lobby sends no frames: what was last seen stands.
                if presence.live(now) {
                    self.shared.saw_game(game.pid, in_match || loading);
                }
                if in_match {
                    self.reader.hub.log_ages();
                    update(Sight::Match(&state.match_state()));
                    told.told(&state);
                } else if loading {
                    update(Sight::Loading);
                } else {
                    update(Sight::Nothing);
                }
                if let Some(stats) = &mut self.stats
                    && now >= stats_due
                {
                    stats_due = now + UPDATE_EVERY;
                    stats.update(&state, in_match.then_some(&game));
                }
            }
            news = self.reader.hub.wait(news, UPDATE_EVERY);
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
                presence.last_frame = Some(now);
            }
            on = presence.in_match(shown.is_some_and(|until| ms <= until), now);
        }
        on
    }

    /// A window is read from scratch when it comes or comes back, and only then.
    #[test]
    fn a_window_starts_a_run_when_it_comes_into_sight() {
        let dir = std::env::temp_dir().join("tft-buddy-reader-test");
        let settings = crate::settings::Settings::default();
        let shared = Arc::new(Shared::new(settings, dir.join("settings.json")));
        let pack = include_str!("../../../crates/planner/tests/fixtures/setpack.set19.json");
        let catalog = Catalog::from_setpack(&serde_json::from_str(pack).expect("the pack"));
        let match_on = Arc::new(AtomicBool::new(false));
        let planner = match_on.clone();
        let on: MatchOn = Box::new(move || planner.load(Ordering::Relaxed));
        let reader =
            ScreenReader::start(shared, Arc::new(catalog), dir.join("dataset"), on).expect("start");
        let pixels = vec![0; 64 * 36 * 4];
        let see = || {
            reader.see(RawFrame {
                pixels: &pixels,
                pitch: 64 * 4,
                width: 64,
                height: 36,
                captured_at: std::time::SystemTime::now(),
            });
            reader.watched().last_frame.is_some()
        };
        let window = |pid| {
            Some(GameWindow {
                hwnd: 5,
                pid,
                client: buddy_capture::Rect::default(),
                scale: 1,
                minimized: false,
                foreground: true,
            })
        };
        let run = || (reader.watched().run, reader.hub.epoch().generation);
        assert!(!see(), "no window");
        reader.watch(window(1), false);
        assert_eq!(run(), (1, 1));
        assert!(see());
        reader.watch(window(1), false);
        assert_eq!(run(), (1, 1), "the same one");
        reader.watch(None, false);
        reader.watch(window(1), false);
        assert_eq!(run(), (2, 2), "minimized for a while");
        assert!(reader.watched().last_frame.is_none());
        reader.watch(window(2), false);
        assert_eq!(run(), (3, 3), "another game");
        assert_eq!(reader.interval(), Duration::from_secs_f64(1.0 / FPS));
        reader.fight.store(true, Ordering::Relaxed);
        assert_eq!(reader.interval(), Duration::from_secs_f64(1.0 / FIGHT_FPS));

        // Nothing on screen for a while, and then a window to read afresh.
        *lock(&reader.quiet) = Quiet(Instant::now().checked_sub(REST_AFTER));
        assert_eq!((reader.resting(), reader.interval()), (true, GLANCE));
        assert!(see());
        assert!(reader.resting(), "an empty frame wakes nothing");
        // The planner ends a match by the shop reads that a resting capture wouldn't make.
        match_on.store(true, Ordering::Relaxed);
        assert!(see());
        assert!(!reader.resting(), "the last match isn't over yet");
        match_on.store(false, Ordering::Relaxed);
        assert!(see());
        assert!(!reader.resting(), "it only just was");
        *lock(&reader.quiet) = Quiet(Instant::now().checked_sub(REST_AFTER));
        assert!(see());
        assert!(reader.resting());
        reader.watch(window(3), false);
        assert!(!reader.resting());
    }

    #[test]
    fn the_capture_rests_once_no_match_has_shown_for_a_while_and_wakes_at_the_first_sign() {
        let start = Instant::now();
        let at = |s| start + Duration::from_secs(s);
        let mut quiet = Quiet::default();
        assert!(!quiet.rests(at(60)), "no frame yet");
        quiet.saw(false, at(0));
        quiet.saw(false, at(9));
        assert!(!quiet.rests(at(9)));
        assert!(quiet.rests(at(10)));
        quiet.saw(true, at(11));
        assert!(!quiet.rests(at(60)));
        // A moment without a sign of it, as between two rounds.
        quiet.saw(false, at(70));
        quiet.saw(true, at(75));
        quiet.saw(false, at(79));
        assert!(!quiet.rests(at(88)));
    }

    /// The marks' reads come faster than the hub wants them, and none of their changes is lost.
    #[test]
    fn a_card_that_changed_between_two_reads_given_is_told_with_the_next() {
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        let still = [false; SHOP_SLOTS];
        let third = std::array::from_fn(|i| i == 2);
        let mut reads = ShopReads::default();
        assert_eq!(reads.note(still, at(0)), Some(still));
        assert_eq!(reads.note(third, at(16)), None);
        assert_eq!(reads.note(still, at(33)), None);
        assert_eq!(reads.note(still, at(100)), Some(third));
        assert_eq!(reads.note(still, at(200)), Some(still));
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
