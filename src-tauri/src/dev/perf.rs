//! Dev builds: performance logging, turned on in Settings (`Settings::log_performance`).
//!
//! While it's on and the game is open, `buddy_perf` times everything instrumented with it, across
//! every crate, into a log per game process in [`FOLDER`], the newest [`KEEP`] kept. This module
//! opens and closes the log and says what was on screen; its children put in what the app and the
//! machine spend ([`samples`]), how soon the features hear what changed ([`news`]) and what the
//! windows time themselves ([`page_times`]). `bun scripts/perf.ts` sums a log up.

mod news;
pub mod page_times;
mod samples;

use std::io;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use buddy_capture::GameWindow;
use buddy_gamestate::GameState;
use buddy_gamestate::matches::{Cause, Generation};
use serde::Serialize;
use serde_json::json;
use tauri::AppHandle;

use crate::events;
use crate::live::screen_reader;
use crate::locks::lock;
use crate::settings::Settings;
use crate::status::Shared;
use crate::threads;

pub use news::News;
use samples::Sampler;

pub const FOLDER: &str = "perf";
/// Logs kept: months of games, at about 15 MB an hour.
const KEEP: usize = 300;
/// How often the setting and the game are looked at.
const TICK: Duration = Duration::from_secs(1);
/// How long the log sums calls up for, and the least before a change of round or scene ends that.
/// CPU, GPU and memory are sampled as each window ends, so no sample is of two scenes: one takes
/// some 20 ms of CPU, most of what logging costs.
const WINDOW: Duration = Duration::from_secs(10);
const LEAST_WINDOW: Duration = Duration::from_secs(3);

/// For [`saw`], while a log is open.
static WATCH: Mutex<Option<Watch>> = Mutex::new(None);

struct Watch {
    /// The epoch of the last state seen, to tell when it changes.
    epoch: Option<Generation>,
    /// Tells the logger's thread that a window has ended, which it's to sample.
    ended: Sender<()>,
}

/// Starts the logger's thread. Called on the main thread, to know it by.
pub fn start(app: AppHandle, shared: Arc<Shared>, dir: PathBuf) {
    let main_thread = samples::current_thread();
    threads::spawn("buddy-perf", "the performance log", move || {
        run(&app, &shared, &dir, main_thread)
    });
}

fn run(app: &AppHandle, shared: &Shared, dir: &Path, main_thread: u32) {
    // Dev starts what it builds, so the source as it is now is what the app was built from.
    let commit = commit();
    let (ended, ends) = channel();
    let mut log: Option<Log> = None;
    let mut refused = None;
    loop {
        // A window's end cuts it short.
        let has_ended = ends.recv_timeout(TICK).is_ok();
        let settings = shared.settings.get();
        let game = shared.window().filter(|_| settings.log_performance);
        let pid = game.as_ref().map(|g| g.pid);
        if let Some(last) = log.take_if(|log| Some(log.pid) != pid) {
            *lock(&WATCH) = None;
            last.close(app);
        }
        let Some(game) = game else { continue };
        let conditions = Conditions::of(&settings, &game);
        if let Some(log) = &mut log {
            log.tick(app, conditions, has_ended);
        } else if refused != pid {
            match Log::open(app, dir, game.pid, conditions, &commit, main_thread) {
                Ok(opened) => {
                    log = Some(opened);
                    *lock(&WATCH) = Some(Watch {
                        epoch: None,
                        ended: ended.clone(),
                    });
                }
                Err(e) => {
                    // Said once a game: it would repeat every second.
                    refused = pid;
                    log::warn!("couldn't start the performance log: {e}");
                }
            }
        }
    }
}

/// The log under way.
struct Log {
    /// The game's.
    pid: u32,
    /// When the window under way began.
    window: Instant,
    sampler: Sampler,
    conditions: Conditions,
}

/// What the log is of: its first line.
#[derive(Serialize)]
struct About<'a> {
    started: String,
    version: &'static str,
    commit: &'a Option<String>,
    network: String,
    cores: usize,
    cpu: Option<String>,
    reader_fps: f64,
    reader_fight_fps: f64,
    #[serde(flatten)]
    conditions: &'a Conditions,
}

/// What the player can change while a log is open, and costs hang on.
#[derive(PartialEq, Serialize)]
struct Conditions {
    frame: (u32, u32),
    shop_fps: f64,
    read_extras: bool,
    shop_marks: bool,
    stats_window: bool,
}

impl Conditions {
    fn of(settings: &Settings, game: &GameWindow) -> Self {
        Self {
            frame: (game.client.width, game.client.height),
            shop_fps: settings.shop_fps,
            read_extras: settings.read_extras,
            shop_marks: settings.shop_marks,
            stats_window: settings.show_stats_window,
        }
    }
}

impl Log {
    fn open(
        app: &AppHandle,
        dir: &Path,
        pid: u32,
        conditions: Conditions,
        commit: &Option<String>,
        main_thread: u32,
    ) -> io::Result<Self> {
        let mut now = flexi_logger::DeferredNow::new();
        let about = About {
            started: now.format("%Y-%m-%d %H:%M:%S").to_string(),
            version: env!("CARGO_PKG_VERSION"),
            commit,
            network: buddy_gamestate::sight::Sight::shipped(),
            cores: std::thread::available_parallelism().map_or(1, usize::from),
            cpu: std::env::var("PROCESSOR_IDENTIFIER").ok(),
            reader_fps: screen_reader::FPS,
            reader_fight_fps: screen_reader::FIGHT_FPS,
            conditions: &conditions,
        };
        let name = now.format("%Y-%m-%dT%H-%M-%S").to_string();
        let path = buddy_perf::start(dir, &name, KEEP, &about)?;
        log::info!("logging performance to {}", path.display());
        events::PERF_BEAT.send(app, &true);
        Ok(Self {
            pid,
            window: Instant::now(),
            sampler: Sampler::new(main_thread),
            conditions,
        })
    }

    /// Ends the window under way when it's time, or if a change on screen `ended` it already.
    fn tick(&mut self, app: &AppHandle, conditions: Conditions, ended: bool) {
        let changed = conditions != self.conditions;
        if !changed && !ended && self.window.elapsed() < WINDOW {
            return;
        }
        if !ended {
            warn_unwritten(buddy_perf::flush());
        }
        // After what ran under the old ones.
        if changed {
            warn_unwritten(buddy_perf::write("changed", &conditions));
            self.conditions = conditions;
        }
        self.window = Instant::now();
        self.sampler.sample(app);
        // What the windows send of the one that ended goes into the one that starts now.
        events::PERF_BEAT.send(app, &true);
    }

    fn close(mut self, app: &AppHandle) {
        self.sampler.sample(app);
        buddy_perf::stop();
        events::PERF_BEAT.send(app, &false);
        log::info!("performance log closed");
    }
}

fn warn_unwritten(written: io::Result<()>) {
    if let Err(e) = written {
        log::warn!("couldn't write the performance log: {e}");
    }
}

/// The commit the source is at, `+` when it has changes.
fn commit() -> Option<String> {
    let git = |args: &[&str]| {
        let out = std::process::Command::new("git")
            .args(["-C", env!("CARGO_MANIFEST_DIR")])
            .args(args)
            .output()
            .ok()?;
        let text = String::from_utf8(out.stdout).ok()?;
        out.status.success().then(|| text.trim().to_owned())
    };
    let head = git(&["rev-parse", "--short", "HEAD"])?;
    let changed = git(&["status", "--porcelain"]).is_some_and(|s| !s.is_empty());
    Some(if changed { head + "+" } else { head })
}

/// Notes what the game shows, so costs can be put down to it, and the starts of matches.
pub fn saw(state: &GameState) {
    let mut watch = lock(&WATCH);
    let Some(watch) = &mut *watch else {
        return;
    };
    let scene = serde_json::to_value(state.scene).ok();
    let now = buddy_perf::Context {
        round: state.stage.value.map(|s| s.to_string()),
        scene: scene.and_then(|s| s.as_str().map(str::to_owned)),
        panel: crate::windows::panel::is_open(),
    };
    let ended = buddy_perf::context(now, LEAST_WINDOW);
    if matches!(ended, Ok(true)) {
        let _ = watch.ended.send(());
    }
    warn_unwritten(ended.map(drop));
    let epoch = state.epoch.generation;
    if watch.epoch.replace(epoch) != Some(epoch) {
        // A new match is only told from the old a while into it.
        let late_s = match state.epoch.cause {
            Cause::NewMatch(m) => m.at_ms.saturating_sub(m.since_ms) as f64 / 1000.0,
            Cause::Start | Cause::Restart => 0.0,
        };
        warn_unwritten(buddy_perf::write(
            "epoch",
            &json!({
                "new_match": matches!(state.epoch.cause, Cause::NewMatch(_)),
                "late_s": late_s,
            }),
        ));
    }
}
