//! The collector's disk work, on a thread of its own: a disk that hangs for a second must not hold up
//! the lanes, which decide what to keep.
//!
//! The jobs are done one at a time in the order they were given, so a cut is in its match's folder
//! before that folder's cuts are moved, and one kept after is written where they went.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{Sender, channel};

type Job = Box<dyn FnOnce() + Send>;

/// Dropped, it finishes what it was given first.
pub(super) struct Writer {
    jobs: Sender<Job>,
    waiting: Arc<AtomicUsize>,
}

impl Writer {
    pub fn start() -> Self {
        let (jobs, given) = channel::<Job>();
        let work = move || given.into_iter().for_each(|job| job());
        let thread = std::thread::Builder::new().name("collector".into());
        if let Err(e) = thread.spawn(work) {
            eprintln!("no cuts are kept: {e}");
        }
        Self {
            jobs,
            waiting: Arc::default(),
        }
    }

    /// The jobs not done yet. Whoever gives it pictures stops at some number of them: they are held in
    /// memory until they're written.
    pub fn waiting(&self) -> usize {
        self.waiting.load(Ordering::Relaxed)
    }

    pub fn give(&self, job: impl FnOnce() + Send + 'static) {
        self.waiting.fetch_add(1, Ordering::Relaxed);
        let waiting = self.waiting.clone();
        self.send(move || {
            job();
            waiting.fetch_sub(1, Ordering::Relaxed);
        });
    }

    /// Waits until every job given so far is done.
    pub fn flush(&self) {
        let (done, wait) = channel::<()>();
        self.send(move || drop(done));
        let _ = wait.recv();
    }

    fn send(&self, job: impl FnOnce() + Send + 'static) {
        // It fails only without a thread, which was said when it didn't start.
        let _ = self.jobs.send(Box::new(job));
    }
}

impl Drop for Writer {
    fn drop(&mut self) {
        self.flush();
    }
}
