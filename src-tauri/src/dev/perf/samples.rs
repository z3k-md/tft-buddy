//! Where the app's CPU and GPU time and memory go, its threads and the WebView2 processes that draw
//! its windows apart, and how busy the whole machine is: a `cpu` line in the log for each stretch.

use std::collections::{BTreeMap, HashMap};
#[cfg(windows)]
use std::time::Duration;
use std::time::Instant;

use buddy_perf::{Busy, Gpus, ThreadCpu};
use serde::Serialize;
use tauri::AppHandle;
#[cfg(windows)]
use tauri::Manager;

use crate::dev::usage::{self, Process, Readings};

/// Logs what was spent since the sample before.
pub struct Sampler {
    main_thread: u32,
    /// What each WebView2 process does.
    kinds: HashMap<Process, &'static str>,
    gpus: Option<Gpus>,
    last: Counters,
}

impl Sampler {
    pub fn new(main_thread: u32) -> Self {
        let gpus = Gpus::find();
        let readings = usage::readings().unwrap_or_default();
        Self {
            main_thread,
            kinds: HashMap::new(),
            last: Counters::read(&readings, gpus.as_ref()),
            gpus,
        }
    }

    pub fn sample(&mut self, app: &AppHandle) {
        let _span = buddy_perf::span("perf.sample");
        let (Some(readings), Some(cycles_per_ms)) =
            (usage::readings(), buddy_perf::cycles_per_ms())
        else {
            return;
        };
        let named = learn(&mut self.kinds, &readings, || webview_kinds(app));
        let now = Counters::read(&readings, self.gpus.as_ref());
        let names = Names {
            app: std::process::id(),
            main_thread: self.main_thread,
            kinds: &self.kinds,
        };
        let sample = now.since(&self.last, cycles_per_ms, &names);
        self.last = now;
        match named {
            Some(()) => super::warn_unwritten(buddy_perf::write("cpu", &sample)),
            None => log::warn!("the browser didn't say what its processes do: a sample left out"),
        }
    }
}

/// Learns what the processes that came since do. `None` when the browser, asked, didn't say.
fn learn(
    known: &mut HashMap<Process, &'static str>,
    readings: &Readings,
    ask: impl FnOnce() -> Option<HashMap<u32, &'static str>>,
) -> Option<()> {
    if readings.keys().all(|p| known.contains_key(p)) {
        return Some(());
    }
    let kinds = ask()?;
    // One the browser doesn't list stays unknown.
    for &process in readings.keys() {
        let kind = kinds.get(&process.id).copied().unwrap_or(OTHER);
        known.entry(process).or_insert(kind);
    }
    Some(())
}

/// What the app's processes and the machine have spent up to now, and the memory they hold.
struct Counters {
    at: Instant,
    processes: HashMap<Process, Spent>,
    /// Of the app's own process.
    threads: HashMap<u32, ThreadCpu>,
    /// All the cores' busy time, and all their time.
    machine: Option<(u64, u64)>,
    /// The whole machine's, when the GPU says.
    gpu: Option<Busy>,
}

/// One process's.
struct Spent {
    cycles: u64,
    gpu: Option<Busy>,
    /// Bytes, now.
    memory: u64,
}

/// How the log names processes and threads.
struct Names<'a> {
    /// The app's own process.
    app: u32,
    main_thread: u32,
    kinds: &'a HashMap<Process, &'static str>,
}

/// Percent, or MB, by name.
type Shares = BTreeMap<String, f64>;

/// The log's `cpu` line. Each number is rounded, and a share too small to show left out.
#[derive(Debug, PartialEq, Serialize)]
struct Sample {
    s: f64,
    /// Percent of one core, as are the processes' and the threads'.
    core_pct: f64,
    processes: Shares,
    threads: Shares,
    memory_mb: Shares,
    /// Percent of all the cores.
    machine_pct: Option<f64>,
    gpu: Option<GpuSample>,
}

/// Percent of one engine, by its kind.
#[derive(Debug, PartialEq, Serialize)]
struct GpuSample {
    machine: Shares,
    app: Shares,
    webview: Shares,
}

impl Counters {
    fn read(readings: &Readings, gpus: Option<&Gpus>) -> Self {
        let processes = readings.iter().filter_map(|(&process, reading)| {
            let spent = Spent {
                cycles: buddy_perf::process_cycles(process.id)?,
                gpu: gpus.and_then(|g| g.process(process.id)),
                memory: reading.memory,
            };
            Some((process, spent))
        });
        let threads = buddy_perf::threads().into_iter().map(|t| (t.id, t));
        Self {
            processes: processes.collect(),
            threads: threads.collect(),
            machine: buddy_perf::machine_times(),
            gpu: gpus.and_then(Gpus::all),
            at: Instant::now(),
        }
    }

    /// What was spent since `before`.
    fn since(&self, before: &Counters, cycles_per_ms: f64, names: &Names) -> Sample {
        let s = (self.at - before.at).as_secs_f64();
        let core_pct = |cycles: u64| cycles as f64 / cycles_per_ms / (s * 1000.0) * 100.0;

        let mut processes = Shares::new();
        let mut memory_mb = Shares::new();
        let (mut app_gpu, mut webview_gpu) = <(Shares, Shares)>::default();
        for (process, now) in &self.processes {
            let (name, gpu) = match process.id == names.app {
                true => (APP.to_owned(), &mut app_gpu),
                false => (names.webview(process), &mut webview_gpu),
            };
            let before = before.processes.get(process);
            let none_yet = Some(Busy::new());
            let gpu_before = before.map_or(&none_yet, |b| &b.gpu);
            if let (Some(before), Some(now)) = (gpu_before, &now.gpu) {
                add_gpu(gpu, before, now, s);
            }
            *memory_mb.entry(name.clone()).or_default() += now.memory as f64 / 1_048_576.0;
            let spent = spent(before.map(|b| b.cycles), now.cycles);
            *processes.entry(name).or_default() += core_pct(spent);
        }
        let mut threads = Shares::new();
        for (id, thread) in &self.threads {
            let spent = spent(before.threads.get(id).map(|t| t.cycles), thread.cycles);
            *threads.entry(names.thread(thread)).or_default() += core_pct(spent);
        }
        // What the process spent on threads that came or went between two samples.
        let listed: f64 = threads.values().sum();
        if let Some(app) = processes.get(APP) {
            threads.insert("ended".into(), (app - listed).max(0.0));
        }
        let machine_pct = before.machine.zip(self.machine).map(|(before, now)| {
            let all = now.1.saturating_sub(before.1).max(1);
            now.0.saturating_sub(before.0) as f64 / all as f64 * 100.0
        });
        let both = before.gpu.as_ref().zip(self.gpu.as_ref());
        let gpu = both.map(|(before, now)| {
            let mut machine = Shares::new();
            add_gpu(&mut machine, before, now, s);
            GpuSample {
                machine: rounded(machine),
                app: rounded(app_gpu),
                webview: rounded(webview_gpu),
            }
        });
        Sample {
            s: round(s),
            core_pct: round(processes.values().sum()),
            processes: rounded(processes),
            threads: rounded(threads),
            memory_mb: rounded(memory_mb),
            machine_pct: machine_pct.map(round),
            gpu,
        }
    }
}

/// Adds what each engine was busy with in the `s` seconds since `before`.
fn add_gpu(to: &mut Shares, before: &Busy, now: &Busy, s: f64) {
    for (engine, &busy) in now {
        let spent = spent(before.get(engine).copied(), busy);
        *to.entry(engine.clone()).or_default() += spent as f64 / (s * 1e7) * 100.0;
    }
}

const APP: &str = "app";
const OTHER: &str = "other";

impl Names<'_> {
    fn webview(&self, process: &Process) -> String {
        let kind = self.kinds.get(process).copied().unwrap_or(OTHER);
        format!("webview {kind}")
    }

    fn thread(&self, thread: &ThreadCpu) -> String {
        match thread.name.as_str() {
            _ if thread.id == self.main_thread => "main",
            "" => "unnamed",
            name => name,
        }
        .into()
    }
}

/// How far a counter has gone up: all of it, for one that's new.
fn spent(before: Option<u64>, now: u64) -> u64 {
    // Lower than before: another thread with an old id.
    let before = before.filter(|&before| before <= now);
    now - before.unwrap_or(0)
}

fn round(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

fn rounded(shares: Shares) -> Shares {
    let shares = shares.into_iter().map(|(name, v)| (name, round(v)));
    shares.filter(|(_, v)| *v > 0.0).collect()
}

/// The calling thread's id; 0 off Windows, where none are listed.
pub fn current_thread() -> u32 {
    #[cfg(windows)]
    // SAFETY: no arguments.
    return unsafe { windows::Win32::System::Threading::GetCurrentThreadId() };
    #[cfg(not(windows))]
    0
}

/// What each of the app's WebView2 processes does, by id, as the browser itself says.
#[cfg(windows)]
fn webview_kinds(app: &AppHandle) -> Option<HashMap<u32, &'static str>> {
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
            let list = || -> windows::core::Result<HashMap<u32, &'static str>> {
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
                            COREWEBVIEW2_PROCESS_KIND_BROWSER => "browser",
                            COREWEBVIEW2_PROCESS_KIND_GPU => "gpu",
                            COREWEBVIEW2_PROCESS_KIND_RENDERER => "renderer",
                            COREWEBVIEW2_PROCESS_KIND_UTILITY => "utility",
                            _ => OTHER,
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
fn webview_kinds(_: &AppHandle) -> Option<HashMap<u32, &'static str>> {
    None
}

#[cfg(test)]
mod tests {
    #[cfg(not(windows))]
    use std::time::Duration;

    use serde_json::json;

    use super::*;
    use crate::dev::usage::Reading;

    const APP_PID: u32 = 1;
    const MAIN: u32 = 10;

    fn thread(id: u32, name: &str, cycles: u64) -> (u32, ThreadCpu) {
        let name = name.to_owned();
        (id, ThreadCpu { id, name, cycles })
    }

    fn process(id: u32, created: u64, cycles: u64, mb: u64, gpu: Busy) -> (Process, Spent) {
        let spent = Spent {
            cycles,
            gpu: Some(gpu),
            memory: mb * 1_048_576,
        };
        (Process { id, created }, spent)
    }

    fn busy(engines: &[(&str, u64)]) -> Busy {
        let named = engines.iter().map(|&(engine, busy)| (engine.into(), busy));
        named.collect()
    }

    #[test]
    fn a_process_the_browser_didnt_name_in_time_is_asked_about_again() {
        let renderer = Process { id: 2, created: 5 };
        let readings = Readings::from([(renderer, Reading::default())]);
        let mut known = HashMap::new();
        assert_eq!(learn(&mut known, &readings, || None), None);
        let kinds = || Some(HashMap::from([(renderer.id, "renderer")]));
        assert_eq!(learn(&mut known, &readings, kinds), Some(()));
        assert_eq!(known[&renderer], "renderer");
        let again = || panic!("asked about one it has named");
        assert_eq!(learn(&mut known, &readings, again), Some(()));
    }

    /// The app alone, then two seconds on with a WebView2 process beside it. A millisecond is 1000
    /// cycles, so 20,000 are 1% of a core.
    #[test]
    fn a_sample_says_what_was_spent_since_the_one_before() {
        let at = Instant::now();
        let before = Counters {
            at,
            processes: HashMap::from([
                process(APP_PID, 1, 500_000, 5, busy(&[("3d", 500_000)])),
                process(3, 1, 10_000, 1, busy(&[("3d", 100_000)])),
            ]),
            threads: HashMap::from([thread(MAIN, "", 100_000), thread(12, "old", 700_000)]),
            machine: Some((1_000, 10_000)),
            gpu: Some(busy(&[("3d", 1_000_000)])),
        };
        let now = Counters {
            at: at + Duration::from_secs(2),
            processes: HashMap::from([
                process(APP_PID, 1, 900_000, 6, busy(&[("3d", 700_000)])),
                process(2, 5, 40_000, 2, busy(&[("3d", 400_000)])),
                process(3, 5, 60_000, 3, busy(&[("3d", 200_000), ("copy", 0)])),
            ]),
            threads: HashMap::from([
                thread(MAIN, "", 200_000),
                thread(11, "", 20_000),
                thread(12, "new", 40_000),
                thread(13, "idle", 0),
            ]),
            machine: Some((3_000, 14_000)),
            gpu: Some(busy(&[("3d", 3_000_000), ("copy", 200_000)])),
        };
        let drawing = Process { id: 2, created: 5 };
        let names = Names {
            app: APP_PID,
            main_thread: MAIN,
            kinds: &HashMap::from([(drawing, "gpu")]),
        };
        assert_eq!(
            serde_json::to_value(now.since(&before, 1_000.0, &names)).unwrap(),
            json!({
                "s": 2.0,
                "core_pct": 25.0,
                // 3 is another process with an old id, so all it spent is new, though
                // it's more than the old one had.
                "processes": { "app": 20.0, "webview gpu": 2.0, "webview other": 3.0 },
                // "ended": what none of the app's threads there now spent.
                "threads": { "main": 5.0, "unnamed": 1.0, "new": 2.0, "ended": 12.0 },
                "memory_mb": { "app": 6.0, "webview gpu": 2.0, "webview other": 3.0 },
                "machine_pct": 50.0,
                "gpu": {
                    "machine": { "3d": 10.0, "copy": 1.0 },
                    "app": { "3d": 1.0 },
                    "webview": { "3d": 3.0 },
                },
            })
        );
    }
    /// What a GPU has done since it came on isn't the work of the stretch after it didn't answer.
    #[test]
    fn a_gpu_that_didnt_answer_has_no_share() {
        let counters = |s, app, webview, all| {
            let spent = |id, gpu| {
                let (process, spent) = process(id, 1, 0, 0, Busy::new());
                (process, Spent { gpu, ..spent })
            };
            Counters {
                at: Instant::now() + Duration::from_secs(s),
                processes: HashMap::from([spent(APP_PID, app), spent(2, webview)]),
                threads: HashMap::new(),
                machine: None,
                gpu: all,
            }
        };
        let some = |busy_for| Some(busy(&[("3d", busy_for)]));
        let names = Names {
            app: APP_PID,
            main_thread: MAIN,
            kinds: &HashMap::new(),
        };
        let now = counters(2, some(900_000), some(900_000), some(9_000_000));
        let since = |before: Counters| now.since(&before, 1_000.0, &names).gpu;
        let told = since(counters(0, None, some(0), some(0))).expect("the machine's");
        assert!(told.app.is_empty() && !told.webview.is_empty() && !told.machine.is_empty());
        assert_eq!(since(counters(0, some(0), some(0), None)), None);
    }
}
