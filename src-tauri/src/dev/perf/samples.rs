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

use crate::dev::usage;

/// Logs what was spent since the sample before.
pub struct Sampler {
    main_thread: u32,
    /// What each WebView2 process does.
    kinds: HashMap<u32, String>,
    gpus: Option<Gpus>,
    last: Counters,
}

impl Sampler {
    pub fn new(app: &AppHandle, main_thread: u32) -> Self {
        let gpus = Gpus::find();
        Self {
            main_thread,
            kinds: webview_kinds(app).unwrap_or_default(),
            last: Counters::read(usage::memory().unwrap_or_default(), gpus.as_ref()),
            gpus,
        }
    }

    pub fn sample(&mut self, app: &AppHandle) {
        let _span = buddy_perf::span("perf.sample");
        let (Some(memory), Some(cycles_per_ms)) = (usage::memory(), buddy_perf::cycles_per_ms())
        else {
            return;
        };
        self.name_new(app, &memory);
        let now = Counters::read(memory, self.gpus.as_ref());
        let names = Names {
            app: std::process::id(),
            main_thread: self.main_thread,
            kinds: &self.kinds,
        };
        let sample = now.since(&self.last, cycles_per_ms, &names);
        self.last = now;
        if let Ok(line) = serde_json::to_value(sample) {
            let _ = buddy_perf::write("cpu", &line);
        }
    }

    /// Learns what the processes that came since do.
    fn name_new(&mut self, app: &AppHandle, memory: &HashMap<u32, u64>) {
        let own = std::process::id();
        if (memory.keys()).all(|pid| *pid == own || self.kinds.contains_key(pid)) {
            return;
        }
        self.kinds.extend(webview_kinds(app).unwrap_or_default());
        // Asked for once: one the browser doesn't list stays unknown.
        for pid in memory.keys() {
            self.kinds.entry(*pid).or_insert_with(|| "other".into());
        }
    }
}

/// What the app's processes and the machine have spent up to now, and the memory they hold.
struct Counters {
    at: Instant,
    /// Cycles by process.
    processes: HashMap<u32, u64>,
    /// Of the app's own process.
    threads: HashMap<u32, ThreadCpu>,
    /// Bytes by process.
    memory: HashMap<u32, u64>,
    /// All the cores' busy time, and all their time.
    machine: Option<(u64, u64)>,
    gpu: Option<GpuCounters>,
}

struct GpuCounters {
    machine: Busy,
    processes: HashMap<u32, Busy>,
}

/// How the log names processes and threads.
struct Names<'a> {
    /// The app's own process.
    app: u32,
    main_thread: u32,
    kinds: &'a HashMap<u32, String>,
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
    /// Reads them for the processes in `memory`, the app's.
    fn read(memory: HashMap<u32, u64>, gpus: Option<&Gpus>) -> Self {
        fn each<T>(memory: &HashMap<u32, u64>, of: impl Fn(u32) -> Option<T>) -> HashMap<u32, T> {
            let read = memory.keys().filter_map(|&pid| Some((pid, of(pid)?)));
            read.collect()
        }
        Self {
            processes: each(&memory, buddy_perf::process_cycles),
            threads: buddy_perf::threads()
                .into_iter()
                .map(|t| (t.id, t))
                .collect(),
            machine: buddy_perf::machine_times(),
            gpu: gpus.map(|gpus| GpuCounters {
                machine: gpus.all(),
                processes: each(&memory, |pid| gpus.process(pid)),
            }),
            memory,
            at: Instant::now(),
        }
    }

    /// What was spent since `before`.
    fn since(&self, before: &Counters, cycles_per_ms: f64, names: &Names) -> Sample {
        let s = (self.at - before.at).as_secs_f64();
        let core_pct = |cycles: u64| cycles as f64 / cycles_per_ms / (s * 1000.0) * 100.0;

        let mut processes = Shares::new();
        let mut memory_mb = Shares::new();
        for (pid, &cycles) in &self.processes {
            let name = names.process(*pid);
            let spent = spent(before.processes.get(pid), cycles);
            *memory_mb.entry(name.clone()).or_default() += self.memory[pid] as f64 / 1_048_576.0;
            *processes.entry(name).or_default() += core_pct(spent);
        }
        let mut threads = Shares::new();
        for (id, thread) in &self.threads {
            let spent = spent(before.threads.get(id).map(|t| &t.cycles), thread.cycles);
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
        Sample {
            s: round(s),
            core_pct: round(processes.values().sum()),
            processes: rounded(processes),
            threads: rounded(threads),
            memory_mb: rounded(memory_mb),
            machine_pct: machine_pct.map(round),
            gpu: self
                .gpu
                .as_ref()
                .map(|gpu| gpu.since(before.gpu.as_ref(), s, names)),
        }
    }
}

impl GpuCounters {
    /// What was spent in the `s` seconds since `before`.
    fn since(&self, before: Option<&GpuCounters>, s: f64, names: &Names) -> GpuSample {
        let add = |to: &mut Shares, before: Option<&Busy>, now: &Busy| {
            for (engine, &busy) in now {
                let spent = spent(before.and_then(|b| b.get(engine)), busy);
                *to.entry(engine.clone()).or_default() += spent as f64 / (s * 1e7) * 100.0;
            }
        };
        let (mut machine, mut app, mut webview) = <(Shares, Shares, Shares)>::default();
        add(&mut machine, before.map(|b| &b.machine), &self.machine);
        for (pid, busy) in &self.processes {
            let to = if *pid == names.app {
                &mut app
            } else {
                &mut webview
            };
            add(to, before.and_then(|b| b.processes.get(pid)), busy);
        }
        GpuSample {
            machine: rounded(machine),
            app: rounded(app),
            webview: rounded(webview),
        }
    }
}

const APP: &str = "app";

impl Names<'_> {
    fn process(&self, pid: u32) -> String {
        if pid == self.app {
            return APP.into();
        }
        let kind = self.kinds.get(&pid).map_or("other", String::as_str);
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
fn spent(before: Option<&u64>, now: u64) -> u64 {
    // Lower than before: another process or thread with an old id.
    let before = before.copied().filter(|&before| before <= now);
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

#[cfg(test)]
mod tests {
    #[cfg(not(windows))]
    use std::time::Duration;

    use serde_json::json;

    use super::*;

    const APP_PID: u32 = 1;
    const MAIN: u32 = 10;
    const MB: u64 = 1_048_576;

    fn thread(id: u32, name: &str, cycles: u64) -> (u32, ThreadCpu) {
        let name = name.to_owned();
        (id, ThreadCpu { id, name, cycles })
    }

    fn busy(engines: &[(&str, u64)]) -> Busy {
        let named = engines.iter().map(|&(engine, busy)| (engine.into(), busy));
        named.collect()
    }

    /// The app alone, then two seconds on with a WebView2 process beside it. A millisecond is 1000
    /// cycles, so 20,000 are 1% of a core.
    #[test]
    fn a_sample_says_what_was_spent_since_the_one_before() {
        let at = Instant::now();
        let before = Counters {
            at,
            processes: HashMap::from([(APP_PID, 500_000), (3, 900_000)]),
            threads: HashMap::from([thread(MAIN, "", 100_000), thread(12, "old", 700_000)]),
            memory: HashMap::from([(APP_PID, 5 * MB), (3, MB)]),
            machine: Some((1_000, 10_000)),
            gpu: Some(GpuCounters {
                machine: busy(&[("3d", 1_000_000)]),
                processes: HashMap::from([(APP_PID, busy(&[("3d", 500_000)]))]),
            }),
        };
        let now = Counters {
            at: at + Duration::from_secs(2),
            processes: HashMap::from([(APP_PID, 900_000), (2, 40_000), (3, 60_000)]),
            threads: HashMap::from([
                thread(MAIN, "", 200_000),
                thread(11, "", 20_000),
                thread(12, "new", 40_000),
                thread(13, "idle", 0),
            ]),
            memory: HashMap::from([(APP_PID, 6 * MB), (2, 2 * MB), (3, 3 * MB)]),
            machine: Some((3_000, 14_000)),
            gpu: Some(GpuCounters {
                machine: busy(&[("3d", 3_000_000), ("copy", 200_000)]),
                processes: HashMap::from([
                    (APP_PID, busy(&[("3d", 700_000)])),
                    (2, busy(&[("3d", 400_000)])),
                    (3, busy(&[("3d", 200_000), ("copy", 0)])),
                ]),
            }),
        };
        let names = Names {
            app: APP_PID,
            main_thread: MAIN,
            kinds: &HashMap::from([(2, "gpu".into())]),
        };
        assert_eq!(
            serde_json::to_value(now.since(&before, 1_000.0, &names)).unwrap(),
            json!({
                "s": 2.0,
                "core_pct": 25.0,
                // 3 is another process with an old id, so all it spent is new.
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
}
