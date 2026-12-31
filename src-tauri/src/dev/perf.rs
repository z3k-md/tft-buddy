//! Dev builds: performance logging, turned on in Settings (`Settings::log_performance`).
//!
//! While it's on and the game is open, `buddy_perf` times everything instrumented with it, across
//! every crate, into a log per game process in [`FOLDER`] beside the other things dev builds
//! collect, the newest [`KEEP`] kept. This module opens and closes the log, says what was on screen,
//! samples where the app's CPU and GPU time and memory go (its threads and the WebView2 processes that draw its
//! windows) and how busy the whole machine is, and takes in what the windows time themselves
//! (src/perf.ts), which they send at each [`EVENT`].
//! `bun scripts/perf.ts` sums a log up.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};
use std::thread::Thread;
use std::time::{Duration, Instant};

use buddy_gamestate::matches::Cause;
use buddy_gamestate::{GameState, Region};
use buddy_perf::{Busy, Gpus};
use serde::Deserialize;
use serde_json::{Value, json};
#[cfg(windows)]
use tauri::Manager;
use tauri::{AppHandle, Emitter, WebviewWindow};

use crate::dev::usage;
use crate::settings::Settings;
use crate::status::{GameStatus, Shared};
use crate::threads;

/// Only dev builds time themselves.
pub const ENABLED: bool = crate::live::gamestate::DEV;
pub const FOLDER: &str = "perf";
/// To every window: `true` every window of the log, for what it timed since the last; `false`
/// when the log closes.
pub const EVENT: &str = "perf://beat";
/// Logs kept: months of games, at about 15 MB an hour.
const KEEP: usize = 300;
/// How often the setting and the game are looked at.
const TICK: Duration = Duration::from_secs(1);
/// How long the log sums calls up for, and the least before a change of round or scene ends that.
/// CPU, GPU and memory are sampled as each window ends, so no sample is of two scenes: one takes
/// some 20 ms of CPU, most of what logging costs.
const WINDOW: Duration = Duration::from_secs(10);
const LEAST_WINDOW_S: f64 = 3.0;

static MAIN_THREAD: AtomicU32 = AtomicU32::new(0);
/// The commit the app was built from: the source's when it started, as dev starts what it builds.
static COMMIT: OnceLock<Option<String>> = OnceLock::new();
/// The epoch of the last state seen, to tell when it changes.
static EPOCH: AtomicU64 = AtomicU64::new(u64::MAX);
/// The logger's thread, and whether a window has ended that it hasn't sampled.
static LOGGER: OnceLock<Thread> = OnceLock::new();
static ENDED: AtomicBool = AtomicBool::new(false);

/// Starts the logger's thread for the life of the app. Called on the main thread.
pub fn start(app: AppHandle, shared: Arc<Shared>, dir: PathBuf) {
    if !ENABLED {
        return;
    }
    MAIN_THREAD.store(current_thread(), Ordering::Relaxed);
    threads::spawn("buddy-perf", "the performance log", move || {
        run(&app, &shared, &dir)
    });
}

/// Closes the log, writing what it still holds, at exit.
pub fn stop() {
    buddy_perf::stop();
}

/// The log under way.
struct Running {
    pid: u32,
    /// When the window under way began.
    window: Instant,
    sampler: Sampler,
    conditions: Value,
}

fn run(app: &AppHandle, shared: &Shared, dir: &Path) {
    COMMIT.get_or_init(commit);
    LOGGER.get_or_init(std::thread::current);
    let mut running: Option<Running> = None;
    let mut refused = None;
    loop {
        // A window's end cuts it short.
        std::thread::park_timeout(TICK);
        let mut ended = ENDED.swap(false, Ordering::Relaxed);
        let game = shared
            .settings()
            .log_performance
            .then(|| shared.game())
            .flatten();
        let pid = game.as_ref().map(|g| g.pid);
        if running.as_ref().map(|r| r.pid) != pid {
            if let Some(mut last) = running.take() {
                last.sampler.sample(app);
                buddy_perf::stop();
                let _ = app.emit(EVENT, false);
                log::info!("performance log closed");
            }
            if let Some(game) = &game
                && refused != pid
            {
                let conditions = conditions(&shared.settings(), game);
                match open(dir, &conditions) {
                    Ok(path) => {
                        log::info!("logging performance to {}", path.display());
                        let _ = app.emit(EVENT, true);
                        running = Some(Running {
                            pid: game.pid,
                            window: Instant::now(),
                            sampler: Sampler::new(app),
                            conditions,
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
        let Some(r) = &mut running else { continue };
        if let Some(game) = &game {
            let now = conditions(&shared.settings(), game);
            if now != r.conditions {
                // What ran under the old ones goes before the line that says so.
                let _ = buddy_perf::flush();
                let _ = buddy_perf::write("changed", &now);
                r.conditions = now;
                ended = true;
            }
        }
        let over = r.window.elapsed() >= WINDOW;
        if over
            && !ended
            && let Err(e) = buddy_perf::flush()
        {
            log::warn!("couldn't write the performance log: {e}");
        }
        if over || ended {
            r.window = Instant::now();
            r.sampler.sample(app);
            // What the windows send of the one that ended goes into the one that starts now.
            let _ = app.emit(EVENT, true);
        }
    }
}

/// What the player can change while a log is open, and costs hang on.
fn conditions(settings: &Settings, game: &GameStatus) -> Value {
    json!({
        "frame": (game.client.width, game.client.height),
        "shop_fps": settings.shop_fps,
        "read_extras": settings.read_extras,
        "shop_marks": settings.shop_marks,
        "stats_window": settings.show_stats_window,
    })
}

fn open(dir: &Path, conditions: &Value) -> std::io::Result<PathBuf> {
    let mut now = flexi_logger::DeferredNow::new();
    let mut about = json!({
        "started": now.format("%Y-%m-%d %H:%M:%S").to_string(),
        "version": env!("CARGO_PKG_VERSION"),
        "commit": COMMIT.get_or_init(commit),
        "network": buddy_gamestate::sight::Sight::shipped(),
        "profile": if cfg!(debug_assertions) { "dev" } else { "release" },
        "cores": std::thread::available_parallelism().map_or(1, usize::from),
        "cpu": std::env::var("PROCESSOR_IDENTIFIER").ok(),
        "reader_fps": crate::live::gamestate::FPS,
        "reader_fight_fps": crate::live::gamestate::FIGHT_FPS,
    });
    if let (Some(about), Some(conditions)) = (about.as_object_mut(), conditions.as_object()) {
        about.extend(conditions.clone());
    }
    EPOCH.store(u64::MAX, Ordering::Relaxed);
    let name = now.format("%Y-%m-%dT%H-%M-%S").to_string();
    buddy_perf::start(dir, &name, KEEP, &about)
}

/// The commit the source is at, `+` when it has changes: dev builds run from the source.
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
    if !buddy_perf::on() {
        return;
    }
    let scene = serde_json::to_value(state.scene).ok();
    let now = buddy_perf::Context {
        round: state
            .stage
            .value
            .map(|s| format!("{}-{}", s.stage, s.round)),
        scene: scene.and_then(|s| s.as_str().map(str::to_owned)),
        panel: crate::windows::panel::is_open(),
    };
    if buddy_perf::context(now, LEAST_WINDOW_S).unwrap_or_default() {
        ENDED.store(true, Ordering::Relaxed);
        if let Some(logger) = LOGGER.get() {
            logger.unpark();
        }
    }
    let epoch = state.epoch.generation;
    if EPOCH.swap(epoch, Ordering::Relaxed) != epoch {
        // A new match is only told from the old a while into it.
        let late_s = match state.epoch.cause {
            Cause::NewMatch(m) => m.at_ms.saturating_sub(m.since_ms) as f64 / 1000.0,
            Cause::Start | Cause::Restart => 0.0,
        };
        let _ = buddy_perf::write(
            "epoch",
            &json!({
                "new_match": matches!(state.epoch.cause, Cause::NewMatch(_)),
                "late_s": late_s,
            }),
        );
    }
}

/// Times how long what changed on screen takes to reach the features.
#[derive(Default)]
pub struct News {
    /// When each region's value last changed, as the features were last told; none while no log is
    /// open.
    last: HashMap<Region, u64>,
}

impl News {
    /// The features have just been told `state`.
    pub fn told(&mut self, state: &GameState) {
        if !buddy_perf::on() {
            return self.last.clear();
        }
        for region in Region::ALL {
            let changed_ms = state.since(region).iter().map(|f| f.changed_ms).max();
            if !changed_ms.is_some_and(|at| self.is_new(region, at)) {
                continue;
            }
            buddy_perf::took_since("state.told", region.name(), changed_ms.unwrap_or(0));
            // Of that, how long it lay in the state before they looked.
            let landed = state.lanes.get(region.name()).and_then(|l| l.landed);
            if let Some(landed) = landed {
                buddy_perf::took("state.waited", region.name(), landed.elapsed());
            }
        }
    }

    /// Whether they hadn't heard of it. What was there before the log is no news.
    fn is_new(&mut self, region: Region, changed_ms: u64) -> bool {
        let last = self.last.insert(region, changed_ms);
        changed_ms > 0 && last.is_some_and(|last| last != changed_ms)
    }
}

// ---------------------------------------------------------------------------------------------
// Samples

/// Samples what the app's processes and threads, and the whole machine, spent since the sample
/// before.
struct Sampler {
    at: Instant,
    /// Cycles by process.
    processes: HashMap<u32, u64>,
    /// Cycles by thread of the app's own process.
    threads: HashMap<u32, u64>,
    /// What each WebView2 process does.
    kinds: HashMap<u32, String>,
    /// All the cores' busy time, and all their time.
    machine: Option<(u64, u64)>,
    gpus: Option<Gpus>,
    /// Of the whole machine, and by process.
    gpu: (Busy, HashMap<u32, Busy>),
}

impl Sampler {
    fn new(app: &AppHandle) -> Self {
        let memory = usage::memory().unwrap_or_default();
        let gpus = Gpus::find();
        Self {
            at: Instant::now(),
            processes: process_cycles(&memory),
            threads: buddy_perf::threads()
                .into_iter()
                .map(|t| (t.id, t.cycles))
                .collect(),
            kinds: webview_kinds(app).unwrap_or_default(),
            machine: buddy_perf::machine_times(),
            gpu: gpu_busy(gpus.as_ref(), &memory),
            gpus,
        }
    }

    fn sample(&mut self, app: &AppHandle) {
        let _span = buddy_perf::span("perf.sample");
        let (Some(memory), Some(per_ms)) = (usage::memory(), buddy_perf::cycles_per_ms()) else {
            return;
        };
        let own = std::process::id();
        if memory
            .keys()
            .any(|pid| *pid != own && !self.kinds.contains_key(pid))
        {
            self.kinds.extend(webview_kinds(app).unwrap_or_default());
            // Asked for once: one the browser doesn't list stays unknown.
            for pid in memory.keys().filter(|pid| **pid != own) {
                self.kinds.entry(*pid).or_insert_with(|| "other".into());
            }
        }

        let threads = buddy_perf::threads();
        let processes = process_cycles(&memory);
        let machine = buddy_perf::machine_times();
        let gpu = gpu_busy(self.gpus.as_ref(), &memory);
        let s = self.at.elapsed().as_secs_f64();
        self.at = Instant::now();
        // Percent of one core.
        let percent = |cycles: u64| cycles as f64 / per_ms / (s * 1000.0) * 100.0;
        let round = |v: f64| (v * 100.0).round() / 100.0;

        let mut total = 0.0;
        let mut cpu: BTreeMap<String, f64> = BTreeMap::new();
        let mut mb: BTreeMap<String, f64> = BTreeMap::new();
        for (pid, cycles) in &processes {
            let spent = percent(since(&self.processes, *pid, *cycles));
            let name = match self.kinds.get(pid) {
                _ if *pid == own => "app".to_owned(),
                Some(kind) => format!("webview {kind}"),
                None => "webview other".to_owned(),
            };
            total += spent;
            *cpu.entry(name.clone()).or_default() += spent;
            *mb.entry(name).or_default() += memory[pid] as f64 / 1_048_576.0;
        }
        let mut by_thread: BTreeMap<String, f64> = BTreeMap::new();
        for t in &threads {
            let name = match t.name.as_str() {
                _ if t.id == MAIN_THREAD.load(Ordering::Relaxed) => "main",
                "" => "unnamed",
                name => name,
            };
            let spent = percent(since(&self.threads, t.id, t.cycles));
            *by_thread.entry(name.to_owned()).or_default() += spent;
        }
        // What the process spent on threads that came or went between two samples.
        let listed: f64 = by_thread.values().sum();
        if let Some(app) = cpu.get("app") {
            by_thread.insert("ended".into(), (app - listed).max(0.0));
        }
        // Percent of all the cores.
        let machine_pct = self.machine.zip(machine).map(|(before, now)| {
            let of = now.1.saturating_sub(before.1).max(1);
            now.0.saturating_sub(before.0) as f64 / of as f64 * 100.0
        });
        // Percent of one engine.
        let engines = |before: Option<&Busy>, now: &Busy| -> BTreeMap<String, f64> {
            now.iter()
                .map(|(engine, &busy)| {
                    let before = before.and_then(|b| b.get(engine)).copied();
                    // Fewer than before: another process with an old id.
                    let spent = before.map_or(busy, |b| busy.checked_sub(b).unwrap_or(busy));
                    (engine.clone(), spent as f64 / (s * 1e7) * 100.0)
                })
                .collect()
        };
        let mut gpu_app: BTreeMap<String, f64> = BTreeMap::new();
        let mut gpu_windows: BTreeMap<String, f64> = BTreeMap::new();
        for (pid, busy) in &gpu.1 {
            let to = if *pid == own {
                &mut gpu_app
            } else {
                &mut gpu_windows
            };
            for (engine, spent) in engines(self.gpu.1.get(pid), busy) {
                *to.entry(engine).or_default() += spent;
            }
        }
        let rounded = |of: BTreeMap<String, f64>| -> BTreeMap<String, f64> {
            of.into_iter()
                .map(|(name, v)| (name, round(v)))
                .filter(|(_, v)| *v > 0.0)
                .collect()
        };
        let _ = buddy_perf::write(
            "cpu",
            &json!({
                "s": round(s),
                "core_pct": round(total),
                "processes": rounded(cpu),
                "threads": rounded(by_thread),
                "memory_mb": rounded(mb),
                "machine_pct": machine_pct.map(round),
                "gpu": self.gpus.is_some().then(|| json!({
                    "machine": rounded(engines(Some(&self.gpu.0), &gpu.0)),
                    "app": rounded(gpu_app),
                    "webview": rounded(gpu_windows),
                })),
            }),
        );
        self.processes = processes;
        self.machine = machine;
        self.gpu = gpu;
        self.threads = threads.into_iter().map(|t| (t.id, t.cycles)).collect();
    }
}

/// The cycles each of these processes has spent.
fn process_cycles(memory: &HashMap<u32, u64>) -> HashMap<u32, u64> {
    let cycles = |&pid| Some((pid, buddy_perf::process_cycles(pid)?));
    memory.keys().filter_map(cycles).collect()
}

/// What the GPUs have been busy with: everything, and each of these processes.
fn gpu_busy(gpus: Option<&Gpus>, memory: &HashMap<u32, u64>) -> (Busy, HashMap<u32, Busy>) {
    let Some(gpus) = gpus else {
        return Default::default();
    };
    let of = |&pid| Some((pid, gpus.process(pid)?));
    (gpus.all(), memory.keys().filter_map(of).collect())
}

/// What `id` spent since the last sample: everything, when it's new.
fn since(before: &HashMap<u32, u64>, id: u32, now: u64) -> u64 {
    // Fewer than before: another with an old id.
    match before.get(&id) {
        Some(before) if now >= *before => now - before,
        _ => now,
    }
}

#[cfg(windows)]
fn current_thread() -> u32 {
    // SAFETY: no arguments.
    unsafe { windows::Win32::System::Threading::GetCurrentThreadId() }
}

#[cfg(not(windows))]
fn current_thread() -> u32 {
    0
}

/// What each of the app's WebView2 processes does, as the browser itself says.
#[cfg(windows)]
fn webview_kinds(app: &AppHandle) -> Option<HashMap<u32, String>> {
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        COREWEBVIEW2_PROCESS_KIND, COREWEBVIEW2_PROCESS_KIND_BROWSER,
        COREWEBVIEW2_PROCESS_KIND_GPU, COREWEBVIEW2_PROCESS_KIND_RENDERER,
        COREWEBVIEW2_PROCESS_KIND_UTILITY, ICoreWebView2Environment8,
    };
    use windows::core::Interface;

    let window = app.get_webview_window(crate::windows::panel::LABEL)?;
    let (tx, rx) = std::sync::mpsc::channel();
    // Every window shares one browser, so any of them can say.
    window
        .with_webview(move |webview| {
            let list = || -> windows::core::Result<HashMap<u32, String>> {
                let env: ICoreWebView2Environment8 = webview.environment().cast()?;
                let mut kinds = HashMap::new();
                // SAFETY: on the main thread, where WebView2 is used; every out pointer is to a
                // local.
                unsafe {
                    let all = env.GetProcessInfos()?;
                    let mut n = 0;
                    all.Count(&mut n)?;
                    for i in 0..n {
                        let info = all.GetValueAtIndex(i)?;
                        let (mut pid, mut kind) = (0, COREWEBVIEW2_PROCESS_KIND::default());
                        info.ProcessId(&mut pid)?;
                        info.Kind(&mut kind)?;
                        let name = match kind {
                            COREWEBVIEW2_PROCESS_KIND_BROWSER => "browser".to_owned(),
                            COREWEBVIEW2_PROCESS_KIND_GPU => "gpu".to_owned(),
                            COREWEBVIEW2_PROCESS_KIND_RENDERER => format!("renderer {pid}"),
                            COREWEBVIEW2_PROCESS_KIND_UTILITY => "utility".to_owned(),
                            _ => "other".to_owned(),
                        };
                        kinds.insert(pid as u32, name);
                    }
                }
                Ok(kinds)
            };
            let _ = tx.send(list().ok());
        })
        .ok()?;
    rx.recv_timeout(Duration::from_secs(1)).ok()?
}

#[cfg(not(windows))]
fn webview_kinds(_: &AppHandle) -> Option<HashMap<u32, String>> {
    None
}

// ---------------------------------------------------------------------------------------------
// What the windows time (src/perf.ts)

/// One kind of thing a window timed since its last report.
#[derive(Debug, Deserialize)]
pub struct UiSpan {
    kind: UiKind,
    /// Which: a component, a command, an input event, the script behind a slow frame.
    what: String,
    /// How long each took and how long ago it began, ms.
    calls: Vec<(f64, f64)>,
}

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UiKind {
    Render,
    SlowFrame,
    Input,
    Call,
    /// Something Rust sent, from the frame of the game it's for.
    Paint,
}

impl UiKind {
    fn span(self) -> &'static str {
        match self {
            UiKind::Render => "ui.render",
            UiKind::SlowFrame => "ui.slow_frame",
            UiKind::Input => "ui.input",
            UiKind::Call => "ui.call",
            UiKind::Paint => "ui.paint",
        }
    }
}

/// Takes a window's timings. Async, so it never runs on the main thread.
#[tauri::command(rename_all = "snake_case")]
pub async fn perf_ui(window: WebviewWindow, spans: Vec<UiSpan>) {
    let now = Instant::now();
    let ms = |v: f64| Duration::try_from_secs_f64(v / 1000.0).unwrap_or_default();
    for span in spans {
        let tag = format!("{} {}", window.label(), span.what);
        for (took, ago) in span.calls {
            let started = now.checked_sub(ms(ago)).unwrap_or(now);
            buddy_perf::took_from(span.kind.span(), tag.clone(), started, ms(took));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_id_counts_from_its_start() {
        let before = HashMap::from([(1, 100), (2, 900)]);
        assert_eq!(since(&before, 1, 150), 50);
        assert_eq!(since(&before, 2, 40), 40, "another with an old id");
        assert_eq!(since(&before, 3, 70), 70);
    }

    #[test]
    fn a_value_is_news_once_and_not_when_the_log_opens() {
        let mut news = News::default();
        let mut hears = |at| news.is_new(Region::Level, at);
        assert!(!hears(500), "there before the log");
        assert!(!hears(500));
        assert!(hears(900));
        assert!(!hears(900));
        assert!(!hears(0), "forgotten");
        assert!(hears(1_200));
    }

    #[test]
    fn a_windows_report_reads() {
        let spans: Vec<UiSpan> = serde_json::from_str(
            r#"[{"kind":"slow_frame","what":"onDrag","calls":[[62.5,1200]]}]"#,
        )
        .unwrap();
        assert_eq!(spans[0].kind.span(), "ui.slow_frame");
        assert_eq!(spans[0].calls, [(62.5, 1200.0)]);
    }
}
