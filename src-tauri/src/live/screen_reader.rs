//! [`ScreenReader`] sees whole frames of the game in the capture (`crate::live::service`), up to
//! [`FPS`] a second, or [`FIGHT_FPS`] in a fight, where little of use changes. It hands each to
//! `buddy_gamestate`'s hub, which looks at it where the capture has it, copies out the regions that
//! have changed and reads each on a thread of its own. The shop comes to it read, by the shop
//! worker. What nothing shows yet is left unread unless Settings says otherwise
//! (`Settings::read_extras`).
//!
//! While there's no match and none is loading, nobody needs the frames: after [`REST_AFTER`] of
//! that, the capture [rests](Quiet). Not before the planner has the last match over, though: it
//! tells by reads that show no shop. No shop is copied or read, and a frame is looked at every
//! [`GLANCE`], only to see a match begin.
//!
//! No frame is kept, and a release build keeps nothing it reads. Dev builds save cuts with new
//! pixels, a few per region per game (`buddy_gamestate::collector`), to be labelled and scored
//! against. Hiding what's shown in Settings stops none of it.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use buddy_capture::{GameWindow, Pixels, Wants, Watcher};
use buddy_gamestate::collector::Collector;
use buddy_gamestate::gate::Scene;
use buddy_gamestate::hub::MakeOcr;
use buddy_gamestate::layout::Screen;
use buddy_gamestate::pipelines::loading;
use buddy_gamestate::state::ShopSlot;
use buddy_gamestate::{GameProcess, Hub, Lanes};
use buddy_set::Catalog;
use buddy_vision::Frame;
use buddy_vision::layout::SHOP_SLOTS;
use buddy_vision::ocr::TextReader;
use buddy_vision::shop::{CardRead, ShopRead, hud_offset};

use crate::DEV;
use crate::locks::lock;
use crate::status::Shared;

/// Frames read a second, at most: of the board, as the rest is looked at less often
/// (`buddy_gamestate::ingress`).
pub const FPS: f64 = 30.0;
/// The same in a fight, when there's no board to read.
pub const FIGHT_FPS: f64 = 10.0;
/// How long nothing of a match must have shown before the capture rests: in one, the screen goes
/// without a sign of it for a few seconds at most.
const REST_AFTER: Duration = Duration::from_secs(10);
/// How often a frame is looked at then. Nothing but the screen says that a match begins, and its
/// loading screen is up for longer than this; it's well within `live_match`'s `STALL`.
const GLANCE: Duration = Duration::from_secs(1);
/// How often a read of the shop is taken from the shop worker, which reads it on every frame.
const SHOP_EVERY: Duration = Duration::from_millis(100);

/// Since when no frame has shown a match, or one loading, with the planner's last one over; `None`
/// while the last frame did, or before the first.
#[derive(Default, Clone, Copy)]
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

/// The game window being read, and what its frames have shown.
#[derive(Default, Clone)]
pub struct Watched {
    /// `None` while there's none, or it's minimized.
    pub game: Option<GameWindow>,
    /// Goes up with every window that comes, or comes back.
    pub run: u64,
    pub last_frame: Option<Instant>,
    /// The last frame showed a fight.
    fight: bool,
    quiet: Quiet,
}

impl Watched {
    fn wants(&self, now: Instant) -> Wants {
        let resting = self.quiet.rests(now);
        let interval = if resting {
            GLANCE
        } else {
            Duration::from_secs_f64(1.0 / if self.fight { FIGHT_FPS } else { FPS })
        };
        Wants { interval, resting }
    }
}

/// The shop worker's reads since the hub was last given one.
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

/// Reads the game state out of the frames of the capture.
pub struct ScreenReader {
    pub hub: Hub,
    watched: Mutex<Watched>,
    shop: Mutex<ShopReads>,
    match_on: MatchOn,
    /// Hears whether a game is on the screen.
    shared: Arc<Shared>,
}

impl ScreenReader {
    /// Names what it reads by `catalog`.
    pub fn start(
        shared: Arc<Shared>,
        catalog: Arc<Catalog>,
        dataset: Option<PathBuf>,
        match_on: MatchOn,
    ) -> std::io::Result<Self> {
        if !buddy_gamestate::set::use_catalog(catalog) {
            log::warn!("game-state reader: names things by the bundled catalog");
        }
        let make: MakeOcr = Arc::new(make_ocr);
        // Where the collector keeps cuts, in dev builds.
        let dataset = dataset.filter(|_| DEV);
        if let Some(dir) = &dataset {
            log::info!("dev: collecting cuts into {}", dir.display());
        }
        let hub = Hub::start(make, dataset.map(|dir| Arc::new(Collector::new(dir))))?;
        log::info!("reading the game state at up to {FPS} fps, {FIGHT_FPS} in fights");
        Ok(Self {
            hub,
            watched: Mutex::default(),
            shop: Mutex::default(),
            match_on,
            shared,
        })
    }

    /// The window the frames are of from now on, `None` for none worth reading, and whether to read
    /// what nothing shows. A window it wasn't watching is read from scratch.
    pub fn watch(&self, game: Option<GameWindow>, extras: bool) {
        self.hub.set_lanes(Lanes {
            extras,
            shop: false,
        });
        let mut watched = lock(&self.watched);
        let window = |g: &GameWindow| (g.id, g.pid);
        let same = watched.game.as_ref().map(window) == game.as_ref().map(window);
        if game.is_none() || !same {
            self.shared.lost_sight_of_game();
        }
        if let Some(game) = &game
            && !same
        {
            self.hub.restart(Some(GameProcess {
                pid: game.pid,
                t_ms: buddy_system::now_ms(),
            }));
            *watched = Watched {
                run: watched.run + 1,
                ..Watched::default()
            };
        }
        watched.game = game;
    }

    pub fn watched(&self) -> Watched {
        lock(&self.watched).clone()
    }

    /// Takes the shop as the shop worker read it in a frame captured at `t_ms`.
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
    fn wants(&self) -> Wants {
        lock(&self.watched).wants(Instant::now())
    }

    fn see(&self, frame: Pixels<'_>, t_ms: u64) {
        if lock(&self.watched).game.is_none() {
            return;
        }
        let Some(frame) = Frame::new(frame.bytes, frame.pitch, frame.width, frame.height) else {
            return;
        };
        let scene = self.hub.submit(frame, t_ms);
        let now = Instant::now();
        let game = scene != Scene::Off || (self.match_on)() || shows_a_game(frame);
        let mut watched = lock(&self.watched);
        watched.last_frame = Some(now);
        watched.fight = scene == Scene::Fight;
        watched.quiet.saw(game, now);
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

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicBool, Ordering};

    use super::*;

    /// A reader of its own files, and whether the planner has a match on for it.
    fn reader(name: &str) -> (ScreenReader, Arc<AtomicBool>) {
        let dir = std::env::temp_dir().join(format!("tft-buddy-reader-{name}"));
        let settings = crate::settings::SettingsStore::open(dir.join("settings.json"));
        let shared = Arc::new(Shared::new(settings));
        let catalog = buddy_set::testing::set19();
        let match_on = Arc::new(AtomicBool::new(false));
        let planner = match_on.clone();
        let on: MatchOn = Box::new(move || planner.load(Ordering::Relaxed));
        let reader = ScreenReader::start(shared, Arc::new(catalog), Some(dir.join("dataset")), on)
            .expect("start");
        (reader, match_on)
    }

    fn window(pid: u32) -> Option<GameWindow> {
        Some(GameWindow {
            id: 5,
            pid,
            client: buddy_capture::ClientRect::default(),
            scale: 1,
            minimized: false,
            foreground: true,
        })
    }

    /// Shows the reader a black frame.
    fn see(reader: &ScreenReader) {
        let frame = Pixels {
            bytes: &[0; 64 * 36 * 4],
            pitch: 64 * 4,
            width: 64,
            height: 36,
        };
        reader.see(frame, 1);
    }

    /// A window is read from scratch when it comes or comes back, and only then.
    #[test]
    fn a_window_starts_a_run_when_it_comes_into_sight() {
        let (reader, _) = reader("run");
        let run = || (reader.watched().run, reader.hub.epoch().generation.0);
        let seen = || reader.watched().last_frame.is_some();
        see(&reader);
        assert!(!seen(), "no window");
        reader.watch(window(1), false);
        assert_eq!(run(), (1, 1));
        see(&reader);
        assert!(seen());
        reader.watch(window(1), false);
        assert_eq!(run(), (1, 1), "the same one");
        reader.watch(None, false);
        reader.watch(window(1), false);
        assert_eq!(run(), (2, 2), "minimized for a while");
        assert!(!seen());
        reader.watch(window(2), false);
        assert_eq!(run(), (3, 3), "another game");
    }

    /// The next match may load while nobody sees it.
    #[test]
    fn a_lobby_left_minimized_may_have_become_a_game() {
        let (reader, _) = reader("minimized");
        let shared = &reader.shared;
        let long_ago = Instant::now().checked_sub(Duration::from_secs(60)).unwrap();
        shared.set_window(window(1));
        reader.watch(window(1), false);
        shared.saw_game(1, false, long_ago);
        reader.watch(window(1), false);
        assert!(!shared.may_be_in_game(false), "a lobby in sight");
        reader.watch(None, false);
        assert!(shared.may_be_in_game(false));
        shared.set_window(None);
        assert!(!shared.may_be_in_game(false), "TFT closed");
    }

    #[test]
    fn a_fight_is_read_less_often() {
        let interval = |fight| {
            let watched = Watched {
                fight,
                ..Watched::default()
            };
            watched.wants(Instant::now()).interval
        };
        assert_eq!(interval(true), Duration::from_millis(100));
        assert!(interval(false) < Duration::from_millis(34));
    }

    #[test]
    fn a_resting_capture_wakes_for_a_match_under_way_or_another_window() {
        let (reader, match_on) = reader("rest");
        reader.watch(window(1), false);
        let long_quiet = || {
            lock(&reader.watched).quiet = Quiet(Instant::now().checked_sub(REST_AFTER));
            see(&reader);
        };
        let resting = || reader.wants().resting;
        long_quiet();
        assert!(resting(), "an empty frame wakes nothing");
        assert_eq!(reader.wants().interval, GLANCE);
        // The planner ends a match by the shop reads that a resting capture wouldn't make.
        match_on.store(true, Ordering::Relaxed);
        see(&reader);
        assert!(!resting(), "the last match isn't over yet");
        match_on.store(false, Ordering::Relaxed);
        see(&reader);
        assert!(!resting(), "it only just was");
        long_quiet();
        assert!(resting());
        reader.watch(window(2), false);
        assert!(!resting());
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
}
