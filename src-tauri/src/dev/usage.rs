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

/// One of the app's processes, told from an earlier one with the same id by when it started. Times
/// are in 100 ns units.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Process {
    pub id: u32,
    pub created: u64,
}

#[derive(Clone, Copy, Default)]
pub struct Reading {
    cpu: u64,
    /// Bytes.
    pub memory: u64,
}

pub type Readings = HashMap<Process, Reading>;

/// Samples further apart than this don't make a CPU figure: nobody was looking in between.
const TOO_FAR_APART: Duration = Duration::from_secs(5);

/// Reads the app's usage when asked, on a thread of its own: each time takes some 15 ms.
pub struct Meter {
    ask: SyncSender<()>,
    latest: Arc<Mutex<Option<Usage>>>,
}

impl Meter {
    pub fn start() -> Self {
        let (ask, asked) = sync_channel(1);
        let latest = Arc::new(Mutex::new(None));
        let to = latest.clone();
        threads::spawn("buddy-usage", "the usage meter", move || {
            let mut last = None;
            for () in asked {
                let _span = buddy_perf::span("usage.sample");
                let usage = sample(&mut last);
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

/// The usage now, its CPU counted from the `last` sample, which this one takes the place of. `None`
/// when the system won't say.
fn sample(last: &mut Option<(Instant, Readings)>) -> Option<Usage> {
    let now = readings()?;
    let at = Instant::now();
    let cores = std::thread::available_parallelism().map_or(1, usize::from);
    let cpu = last
        .as_ref()
        .filter(|(then, _)| at - *then <= TOO_FAR_APART)
        .map(|(then, before)| cpu_percent(before, &now, at - *then, cores));
    let memory = now.values().map(|r| r.memory).sum();
    *last = Some((at, now));
    Some(Usage { cpu, memory })
}

/// The app's processes, read now.
pub fn readings() -> Option<Readings> {
    family(std::process::id(), &sys::processes()?, sys::read)
}

/// The app's process and the WebView2 processes under it, read. One that ended since the list was
/// taken, or that is older than its parent (whose id was used before), is left out.
fn family(
    own: u32,
    all: &[Entry],
    read: impl Fn(u32) -> Option<(Process, Reading)>,
) -> Option<Readings> {
    let (root, reading) = read(own)?;
    let mut found = HashMap::from([(root, reading)]);
    let mut parents = vec![root];
    while let Some(parent) = parents.pop() {
        for e in all.iter().filter(|e| e.webview && e.parent == parent.id) {
            if let Some((child, reading)) = read(e.pid)
                && child.created >= parent.created
                && found.insert(child, reading).is_none()
            {
                parents.push(child);
            }
        }
    }
    Some(found)
}

/// The CPU time spent between two samples, as a percent of all cores. A process new since the
/// first counts from its start; one gone by the second doesn't count.
fn cpu_percent(before: &Readings, now: &Readings, elapsed: Duration, cores: usize) -> f32 {
    let spent: u64 = now
        .iter()
        .map(|(process, r)| {
            r.cpu
                .saturating_sub(before.get(process).map_or(0, |b| b.cpu))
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

    use super::{Entry, Process, Reading, WEBVIEW};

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
    pub fn read(pid: u32) -> Option<(Process, Reading)> {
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
            Some((
                Process {
                    id: pid,
                    created: ticks(created),
                },
                Reading {
                    cpu: ticks(kernel) + ticks(user),
                    memory: memory.PrivateWorkingSetSize as u64,
                },
            ))
        }
    }
}

#[cfg(not(windows))]
mod sys {
    use super::{Entry, Process, Reading};

    pub fn processes() -> Option<Vec<Entry>> {
        None
    }

    pub fn read(_pid: u32) -> Option<(Process, Reading)> {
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

    fn reading(id: u32, created: u64, cpu: u64) -> (Process, Reading) {
        (Process { id, created }, Reading { cpu, memory: 1 })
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
            6 => Some(reading(pid, 5, 0)),
            _ => Some(reading(pid, 10 + u64::from(pid), 0)),
        };
        let found = family(1, &all, read).unwrap();
        let mut found: Vec<u32> = found.into_keys().map(|p| p.id).collect();
        found.sort_unstable();
        assert_eq!(found, [1, 2, 3]);
    }

    #[test]
    fn cpu_is_a_share_of_every_core() {
        let second = 10_000_000;
        let before = HashMap::from([reading(1, 1, 5 * second), reading(2, 1, second)]);
        // 1 spent half a second; 2 is another process with an old id, a second and a half in.
        let now = HashMap::from([
            reading(1, 1, 5 * second + second / 2),
            reading(2, 9, second * 3 / 2),
        ]);
        let percent = cpu_percent(&before, &now, Duration::from_secs(2), 4);
        assert!((percent - 25.0).abs() < 0.01, "{percent}");
    }

    #[cfg(windows)]
    #[test]
    fn samples_this_process() {
        let mut last = None;
        let first = sample(&mut last).expect("a first sample");
        assert_eq!(first.cpu, None);
        assert!(first.memory > 100_000, "{first:?}");
        // Work for a while, so there is CPU time to count.
        let start = Instant::now();
        while start.elapsed() < Duration::from_millis(200) {
            std::hint::black_box(start);
        }
        let cpu = sample(&mut last)
            .and_then(|u| u.cpu)
            .expect("a second sample");
        assert!(cpu > 0.0 && cpu <= 100.0, "{cpu}");
    }
}
