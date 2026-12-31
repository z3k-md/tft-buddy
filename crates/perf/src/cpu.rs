//! CPU time, counted in cycles: Windows' other thread times move in steps of 15.6 ms, longer than
//! most of what's timed here. Off Windows there are none, and the logs hold clock times only.
//!
//! Only the app's own threads are listed and opened (docs/compliance.md). Toolhelp's list would
//! hold every thread on the machine: thousands, and 40 times the cost.

use std::sync::OnceLock;
use std::time::{Duration, Instant};

/// One of the app's threads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ThreadCpu {
    pub id: u32,
    /// Empty when it was given none: most of the system's pool.
    pub name: String,
    /// Since it began.
    pub cycles: u64,
}

pub use sys::{machine_times, process_cycles, thread_cycles, threads};

/// How many cycles a millisecond of CPU time is; `None` where they aren't counted. They tick at
/// one rate whatever the core's clock, so it's measured once, on this thread.
pub fn cycles_per_ms() -> Option<f64> {
    static RATE: OnceLock<Option<f64>> = OnceLock::new();
    *RATE.get_or_init(|| {
        // A spin that loses its core counts too few, never too many.
        let rate = (0..5).map(|_| spin()).fold(0.0, f64::max);
        (rate > 0.0).then_some(rate)
    })
}

fn spin() -> f64 {
    let (started, before) = (Instant::now(), thread_cycles());
    while started.elapsed() < Duration::from_millis(2) {
        std::hint::spin_loop();
    }
    let spent = thread_cycles().saturating_sub(before);
    spent as f64 / (started.elapsed().as_secs_f64() * 1000.0)
}

#[cfg(windows)]
mod sys {
    use windows::Win32::Foundation::{FILETIME, HANDLE, HLOCAL, LocalFree};
    use windows::Win32::System::Diagnostics::ProcessSnapshotting::{
        HPSS, HPSSWALK, PSS_CAPTURE_THREADS, PSS_THREAD_ENTRY, PSS_WALK_THREADS,
        PssCaptureSnapshot, PssFreeSnapshot, PssWalkMarkerCreate, PssWalkMarkerFree,
        PssWalkSnapshot,
    };
    use windows::Win32::System::Threading::{
        GetCurrentProcess, GetCurrentThread, GetSystemTimes, GetThreadDescription, OpenProcess,
        OpenThread, PROCESS_QUERY_LIMITED_INFORMATION, THREAD_QUERY_LIMITED_INFORMATION,
    };
    use windows::Win32::System::WindowsProgramming::{QueryProcessCycleTime, QueryThreadCycleTime};
    use windows::core::Owned;

    use super::ThreadCpu;

    fn cycles_of(thread: HANDLE) -> u64 {
        let mut cycles = 0;
        // SAFETY: the out pointer is to a local, and the handle is the caller's.
        let _ = unsafe { QueryThreadCycleTime(thread, &mut cycles) };
        cycles
    }

    /// The cycles this thread has run for.
    pub fn thread_cycles() -> u64 {
        // SAFETY: a pseudo-handle, never closed.
        cycles_of(unsafe { GetCurrentThread() })
    }

    /// The cycles all of a process's threads have run for, those that ended included. Only for
    /// the app's own processes.
    pub fn process_cycles(pid: u32) -> Option<u64> {
        let mut cycles = 0;
        // SAFETY: the handle is closed by `Owned`, and the out pointer is to a local.
        unsafe {
            let process =
                Owned::new(OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?);
            QueryProcessCycleTime(*process, &mut cycles).ok()?;
        }
        Some(cycles)
    }

    /// How long all of the machine's cores together have been busy, and how long there was, in
    /// 100 ns, whatever ran on them.
    pub fn machine_times() -> Option<(u64, u64)> {
        let ticks = |t: FILETIME| (u64::from(t.dwHighDateTime) << 32) | u64::from(t.dwLowDateTime);
        let (mut idle, mut kernel, mut user) = Default::default();
        // SAFETY: every out pointer is to a local.
        unsafe { GetSystemTimes(Some(&mut idle), Some(&mut kernel), Some(&mut user)) }.ok()?;
        // The kernel's time holds the idle time.
        let all = ticks(kernel) + ticks(user);
        Some((all.saturating_sub(ticks(idle)), all))
    }

    /// The threads of this process.
    pub fn threads() -> Vec<ThreadCpu> {
        let mut all = Vec::new();
        let mut snapshot = HPSS::default();
        let mut marker = HPSSWALK::default();
        // SAFETY: the pseudo-handle is this process's own, every out pointer is to a local, and
        // what's made here is freed here.
        unsafe {
            let own = GetCurrentProcess();
            if PssCaptureSnapshot(own, PSS_CAPTURE_THREADS, None, &mut snapshot) != 0 {
                return all;
            }
            if PssWalkMarkerCreate(None, &mut marker) == 0 {
                let mut entry = PSS_THREAD_ENTRY::default();
                loop {
                    let bytes = std::slice::from_raw_parts_mut(
                        (&raw mut entry).cast::<u8>(),
                        size_of::<PSS_THREAD_ENTRY>(),
                    );
                    if PssWalkSnapshot(snapshot, PSS_WALK_THREADS, marker, Some(bytes)) != 0 {
                        break;
                    }
                    all.extend(open(entry.ThreadId));
                }
                PssWalkMarkerFree(marker);
            }
            PssFreeSnapshot(own, snapshot);
        }
        all
    }

    /// One of this process's threads, by its id.
    fn open(id: u32) -> Option<ThreadCpu> {
        // SAFETY: the handle is closed by `Owned`; the description is freed as its call asks.
        unsafe {
            let thread = Owned::new(OpenThread(THREAD_QUERY_LIMITED_INFORMATION, false, id).ok()?);
            let name = GetThreadDescription(*thread).map_or(String::new(), |text| {
                let name = text.to_string().unwrap_or_default();
                LocalFree(Some(HLOCAL(text.0.cast())));
                name
            });
            Some(ThreadCpu {
                id,
                name,
                cycles: cycles_of(*thread),
            })
        }
    }
}

#[cfg(not(windows))]
mod sys {
    use super::ThreadCpu;

    pub fn thread_cycles() -> u64 {
        0
    }

    pub fn process_cycles(_pid: u32) -> Option<u64> {
        None
    }

    pub fn machine_times() -> Option<(u64, u64)> {
        None
    }

    pub fn threads() -> Vec<ThreadCpu> {
        Vec::new()
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn a_threads_cycles_count_its_work_and_not_its_sleep() {
        let per_ms = cycles_per_ms().expect("a rate");
        let ms_since = |before| (thread_cycles() - before) as f64 / per_ms;

        let before = thread_cycles();
        std::thread::sleep(Duration::from_millis(60));
        let slept = ms_since(before);
        assert!(slept < 20.0, "{slept}");

        // However long a busy machine takes over it, work never costs more than the clock shows.
        let (started, before) = (Instant::now(), thread_cycles());
        while ms_since(before) < 40.0 {
            assert!(started.elapsed() < Duration::from_secs(10), "not counted");
            std::hint::spin_loop();
        }
        assert!(started.elapsed() > Duration::from_millis(20));
    }

    #[test]
    fn the_machine_is_as_busy_as_its_cores_allow() {
        let before = machine_times().expect("the system's times");
        let started = Instant::now();
        while started.elapsed() < Duration::from_millis(100) {
            std::hint::spin_loop();
        }
        let now = machine_times().unwrap();
        let (busy, all) = (now.0 - before.0, now.1 - before.1);
        assert!(busy > 0 && busy <= all, "{busy} of {all}");
    }

    #[test]
    fn this_processs_threads_are_listed_by_name() {
        let (stop, stopped) = std::sync::mpsc::channel::<()>();
        let (ready, is_ready) = std::sync::mpsc::channel();
        let thread = std::thread::Builder::new()
            .name("perf-test-thread".into())
            .spawn(move || {
                let _ = ready.send(());
                let _ = stopped.recv();
            })
            .unwrap();
        is_ready.recv().unwrap();
        let all = threads();
        drop(stop);
        thread.join().unwrap();
        let named = all.iter().find(|t| t.name == "perf-test-thread");
        assert!(named.is_some_and(|t| t.cycles > 0), "{all:?}");
        let total: u64 = all.iter().map(|t| t.cycles).sum();
        assert!(process_cycles(std::process::id()).is_some_and(|p| p >= total / 2));
    }
}
