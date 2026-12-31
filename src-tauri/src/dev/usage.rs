//! Dev builds: what TFT Buddy itself costs the machine, for the stats window. It counts the app's
//! process and the WebView2 processes under it, which draw its windows and hold much of its
//! memory. CPU is a share of the whole machine and memory is the private working set, as Task
//! Manager counts them.
//!
//! Only the app's own processes are opened (docs/compliance.md): the rest of the process list is
//! names and ids from a snapshot, and nothing not named [`WEBVIEW`] is taken for a child.

use std::collections::HashMap;
use std::sync::mpsc::{SyncSender, sync_channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::Serialize;
use ts_rs::TS;

use crate::locks::lock;
use crate::threads;

/// The executable WebView2 runs its processes from.
#[cfg_attr(not(windows), allow(dead_code))]
const WEBVIEW: &str = "msedgewebview2.exe";

#[derive(Clone, Copy, Debug, PartialEq, Serialize, TS)]
pub struct Usage {
    /// Percent of the whole machine's CPU since the sample before; null for the first in a while.
    pub cpu: Option<f32>,
    /// Bytes.
    pub memory: u64,
}

/// A process in the system's list.
struct Entry {
    pid: u32,
    parent: u32,
    webview: bool,
}

/// One process's counters. Times are in 100 ns units.
#[derive(Clone, Copy)]
struct Reading {
    /// When it started: tells it from an earlier process with the same id.
    created: u64,
    cpu: u64,
    memory: u64,
}

/// Samples further apart than this don't make a CPU figure: nobody was looking in between.
const TOO_FAR_APART: Duration = Duration::from_secs(5);

/// Samples the app's usage when asked, on a thread of its own: each takes some 15 ms.
pub struct Sampler {
    ask: SyncSender<()>,
    latest: Arc<Mutex<Option<Usage>>>,
}

impl Sampler {
    pub fn start() -> Self {
        let (ask, asked) = sync_channel(1);
        let latest = Arc::new(Mutex::new(None));
        let to = latest.clone();
        threads::spawn("buddy-usage", "the usage meter", move || {
            let mut meter = Meter::default();
            for () in asked {
                let _span = buddy_perf::span("usage.sample");
                let usage = meter.sample();
                *lock(&to) = usage;
            }
        });
        Self { ask, latest }
    }

    /// Has a sample taken, unless one is asked for already.
    pub fn ask(&self) {
        let _ = self.ask.try_send(());
    }

    pub fn latest(&self) -> Option<Usage> {
        *lock(&self.latest)
    }
}

/// CPU is counted from one sample to the next.
#[derive(Default)]
struct Meter {
    last: Option<(Instant, HashMap<u32, Reading>)>,
}

impl Meter {
    /// The usage now, or `None` when the system won't say.
    fn sample(&mut self) -> Option<Usage> {
        let own = std::process::id();
        let now = family(own, &sys::processes()?, sys::read);
        if !now.contains_key(&own) {
            return None;
        }
        let at = Instant::now();
        let cores = std::thread::available_parallelism().map_or(1, usize::from);
        let cpu = self
            .last
            .as_ref()
            .filter(|(then, _)| at - *then <= TOO_FAR_APART)
            .map(|(then, before)| cpu_percent(before, &now, at - *then, cores));
        let memory = now.values().map(|r| r.memory).sum();
        self.last = Some((at, now));
        Some(Usage { cpu, memory })
    }
}

/// The memory each of the app's processes holds, bytes, by process id.
pub fn memory() -> Option<HashMap<u32, u64>> {
    let all = family(std::process::id(), &sys::processes()?, sys::read);
    Some(all.into_iter().map(|(pid, r)| (pid, r.memory)).collect())
}

/// The app's process and the WebView2 processes under it, read. One that ended since the list was
/// taken, or that is older than its parent (whose id was used before), is left out.
fn family(own: u32, all: &[Entry], read: impl Fn(u32) -> Option<Reading>) -> HashMap<u32, Reading> {
    let mut found = HashMap::new();
    let Some(root) = read(own) else {
        return found;
    };
    found.insert(own, root);
    let mut parents = vec![(own, root.created)];
    while let Some((parent, created)) = parents.pop() {
        for e in all.iter().filter(|e| e.webview && e.parent == parent) {
            if found.contains_key(&e.pid) {
                continue;
            }
            if let Some(r) = read(e.pid).filter(|r| r.created >= created) {
                found.insert(e.pid, r);
                parents.push((e.pid, r.created));
            }
        }
    }
    found
}

/// The CPU time spent between two samples, as a percent of all cores. A process new since the
/// first counts from its start; one gone by the second doesn't count.
fn cpu_percent(
    before: &HashMap<u32, Reading>,
    now: &HashMap<u32, Reading>,
    elapsed: Duration,
    cores: usize,
) -> f32 {
    let spent: u64 = now
        .iter()
        .map(|(pid, r)| {
            let since = before
                .get(pid)
                .filter(|b| b.created == r.created)
                .map_or(0, |b| b.cpu);
            r.cpu.saturating_sub(since)
        })
        .sum();
    let available = elapsed.as_secs_f64() * 1e7 * cores as f64;
    if available <= 0.0 {
        return 0.0;
    }
    (spent as f64 / available * 100.0).min(100.0) as f32
}

#[cfg(windows)]
mod sys {
    use windows::Win32::Foundation::FILETIME;
    use windows::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
        TH32CS_SNAPPROCESS,
    };
    use windows::Win32::System::ProcessStatus::{
        GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS_EX2,
    };
    use windows::Win32::System::Threading::{
        GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
    };
    use windows::core::Owned;

    use super::{Entry, Reading, WEBVIEW};

    /// Every process on the machine, from a snapshot that opens none of them.
    pub fn processes() -> Option<Vec<Entry>> {
        // SAFETY: the snapshot is ours, closed by `Owned`, and `entry` outlives the calls that
        // fill it, with its size set as they ask.
        unsafe {
            let snapshot = Owned::new(CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0).ok()?);
            let mut entry = PROCESSENTRY32W {
                dwSize: size_of::<PROCESSENTRY32W>() as u32,
                ..Default::default()
            };
            let mut all = Vec::new();
            let mut more = Process32FirstW(*snapshot, &mut entry);
            while more.is_ok() {
                let name = &entry.szExeFile;
                let end = name.iter().position(|&c| c == 0).unwrap_or(name.len());
                all.push(Entry {
                    pid: entry.th32ProcessID,
                    parent: entry.th32ParentProcessID,
                    webview: String::from_utf16_lossy(&name[..end]).eq_ignore_ascii_case(WEBVIEW),
                });
                more = Process32NextW(*snapshot, &mut entry);
            }
            Some(all)
        }
    }

    /// A process's counters. Only for the app's own processes.
    pub fn read(pid: u32) -> Option<Reading> {
        let ticks = |t: FILETIME| (u64::from(t.dwHighDateTime) << 32) | u64::from(t.dwLowDateTime);
        // SAFETY: the process handle is ours, closed by `Owned`, and every out pointer is to a
        // local of the size passed.
        unsafe {
            let process =
                Owned::new(OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?);
            let (mut created, mut exited, mut kernel, mut user) = Default::default();
            GetProcessTimes(*process, &mut created, &mut exited, &mut kernel, &mut user).ok()?;
            let mut memory = PROCESS_MEMORY_COUNTERS_EX2::default();
            let size = size_of::<PROCESS_MEMORY_COUNTERS_EX2>() as u32;
            GetProcessMemoryInfo(*process, (&raw mut memory).cast(), size).ok()?;
            Some(Reading {
                created: ticks(created),
                cpu: ticks(kernel) + ticks(user),
                memory: memory.PrivateWorkingSetSize as u64,
            })
        }
    }
}

#[cfg(not(windows))]
mod sys {
    use super::{Entry, Reading};

    pub fn processes() -> Option<Vec<Entry>> {
        None
    }

    pub fn read(_pid: u32) -> Option<Reading> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(pid: u32, parent: u32, webview: bool) -> Entry {
        Entry {
            pid,
            parent,
            webview,
        }
    }

    fn reading(created: u64, cpu: u64) -> Reading {
        Reading {
            created,
            cpu,
            memory: 1,
        }
    }

    #[test]
    fn the_family_is_the_app_and_the_webviews_under_it() {
        let all = [
            entry(1, 0, false),
            entry(2, 1, true),
            entry(3, 2, true),
            // Another app's webview, a child that isn't one, and one older than its parent.
            entry(4, 9, true),
            entry(5, 2, false),
            entry(6, 2, true),
        ];
        let read = |pid| match pid {
            4 | 5 => panic!("opened a process that isn't the app's"),
            6 => Some(reading(5, 0)),
            _ => Some(reading(10 + u64::from(pid), 0)),
        };
        let mut found: Vec<u32> = family(1, &all, read).into_keys().collect();
        found.sort_unstable();
        assert_eq!(found, [1, 2, 3]);
    }

    #[test]
    fn cpu_is_a_share_of_every_core() {
        let second = 10_000_000;
        let before = HashMap::from([(1, reading(1, 5 * second)), (2, reading(1, second))]);
        // 1 spent half a second; 2 is another process with an old id, a second and a half in.
        let now = HashMap::from([
            (1, reading(1, 5 * second + second / 2)),
            (2, reading(9, second * 3 / 2)),
        ]);
        let percent = cpu_percent(&before, &now, Duration::from_secs(2), 4);
        assert!((percent - 25.0).abs() < 0.01, "{percent}");
    }

    #[cfg(windows)]
    #[test]
    fn samples_this_process() {
        let mut meter = Meter::default();
        let first = meter.sample().expect("a first sample");
        assert_eq!(first.cpu, None);
        assert!(first.memory > 100_000, "{first:?}");
        // Work for a while, so there is CPU time to count.
        let start = Instant::now();
        while start.elapsed() < Duration::from_millis(200) {
            std::hint::black_box(start);
        }
        let cpu = meter.sample().and_then(|u| u.cpu).expect("a second sample");
        assert!(cpu > 0.0 && cpu <= 100.0, "{cpu}");
    }
}
