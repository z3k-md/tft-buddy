//! When a server is asked: as soon as there's something to ask, again soon when that failed, and,
//! for what it has newer of now and then, every so often.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use crate::locks::{lock, wait};
use crate::threads;

/// How long to wait before asking again: sooner when the last time failed, so an app started before
/// the network was there has its data soon after it is.
#[derive(Debug, Clone, Copy)]
pub struct Pace {
    /// After it has all; `None` to leave it at that.
    every: Option<Duration>,
    /// After a first failure. Each one more in a row doubles it, up to `longest`.
    retry: Duration,
    longest: Duration,
    failures: u32,
}

impl Pace {
    /// Once it has all, never again.
    pub const ONCE: Self = Self {
        every: None,
        retry: Duration::from_secs(15),
        longest: Duration::from_secs(60 * 60),
        failures: 0,
    };

    pub const fn every(every: Duration) -> Self {
        Self {
            every: Some(every),
            longest: every,
            ..Self::ONCE
        }
    }

    #[cfg(test)]
    pub fn retrying_after(self, retry: Duration) -> Self {
        Self { retry, ..self }
    }

    /// How long to wait, now that it `has_all` or something failed; `None` for good.
    fn next(&mut self, has_all: bool) -> Option<Duration> {
        if has_all {
            self.failures = 0;
            return self.every;
        }
        let times = 2u32.saturating_pow(self.failures);
        self.failures += 1;
        Some(self.retry.saturating_mul(times).min(self.longest))
    }
}

/// Work on a thread of its own that runs when it's woken, then at a [`Pace`]. Clones are the same one.
#[derive(Clone, Default)]
pub struct Refresher(Arc<Alarm>);

#[derive(Default)]
struct Alarm {
    rung: Mutex<bool>,
    heard: Condvar,
}

impl Refresher {
    /// Starts the thread, called `name`, for what `what` says in the log. `refresh` returns whether it
    /// has all it asks for.
    pub fn start(
        &self,
        name: &str,
        what: &str,
        mut pace: Pace,
        refresh: impl Fn() -> bool + Send + 'static,
    ) {
        let this = self.clone();
        threads::spawn(name, what, move || {
            let mut pause = None;
            loop {
                if this.sleep(pause) {
                    pace.failures = 0;
                }
                // One that panics, which the log has, failed as any other.
                let has_all = catch_unwind(AssertUnwindSafe(&refresh)).unwrap_or(false);
                pause = pace.next(has_all);
            }
        });
    }

    /// There's something new to ask: now, or once what is being asked is done.
    pub fn wake(&self) {
        *lock(&self.0.rung) = true;
        self.0.heard.notify_one();
    }

    /// Waits for so long, or with `None` for good, unless it's woken: whether it was.
    fn sleep(&self, pause: Option<Duration>) -> bool {
        /// A wait for good is this over and over.
        const LONG: Duration = Duration::from_secs(60 * 60);
        let until = pause.map(|pause| Instant::now() + pause);
        let mut rung = lock(&self.0.rung);
        while !*rung {
            let left = until.map_or(LONG, |t| t.saturating_duration_since(Instant::now()));
            if left.is_zero() {
                return false;
            }
            rung = wait(&self.0.heard, rung, left);
        }
        *rung = false;
        true
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;

    use super::*;

    #[test]
    fn a_failure_is_tried_again_soon_and_later_each_time() {
        let waits = |mut pace: Pace, answers: &[bool]| -> Vec<Option<u64>> {
            let next = answers.iter().map(|&a| pace.next(a).map(|d| d.as_secs()));
            next.collect()
        };
        let failed = [15, 30, 60, 120, 240, 480, 600, 600].map(Some);
        let often = Pace::every(Duration::from_secs(600));
        assert_eq!(waits(often, &[false; 8]), failed);
        assert_eq!(waits(often, &[true, false, false]), [600, 15, 30].map(Some));
        // What is asked for once is let be when it's here, and never given up before.
        assert_eq!(waits(Pace::ONCE, &[false, true]), [Some(15), None]);
        assert_eq!(waits(Pace::ONCE, &[false; 40])[39], Some(3600));
    }

    /// One whose work says when it runs, and goes as it's told.
    fn told(pace: Pace) -> (Refresher, mpsc::Receiver<()>, mpsc::Sender<bool>) {
        let (ran, runs) = mpsc::channel();
        let (go, goes) = mpsc::channel();
        let refresher = Refresher::default();
        refresher.start("test", "the test", pace, move || {
            ran.send(()).unwrap();
            goes.recv().expect("a panic is a failure too")
        });
        (refresher, runs, go)
    }

    fn next(runs: &mpsc::Receiver<()>) {
        runs.recv_timeout(Duration::from_secs(10)).unwrap();
    }

    #[test]
    fn it_runs_until_it_has_all_then_only_when_woken() {
        let (refresher, runs, go) = told(Pace::ONCE.retrying_after(Duration::ZERO));
        refresher.wake();
        for has_all in [false, false, true] {
            next(&runs);
            go.send(has_all).unwrap();
        }
        // Of those that come while it's at it, one is enough.
        refresher.wake();
        next(&runs);
        refresher.wake();
        refresher.wake();
        go.send(true).unwrap();
        next(&runs);
        go.send(true).unwrap();
        assert!(runs.try_recv().is_err());
    }

    #[test]
    fn a_wake_ends_the_wait_after_a_failure_and_a_panic_is_one() {
        let (refresher, runs, go) = told(Pace::ONCE);
        refresher.wake();
        next(&runs);
        go.send(false).unwrap();
        refresher.wake();
        next(&runs);
        drop(go);
        refresher.wake();
        next(&runs);
    }
}
