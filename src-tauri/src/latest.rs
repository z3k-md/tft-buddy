//! Background work where only the newest request matters: one job runs at a time, and of those that
//! come meanwhile the last runs next.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Arc, Mutex};

use crate::locks::lock;
use crate::threads;

pub struct Latest<T>(Mutex<Work<T>>);

struct Work<T> {
    running: bool,
    next: Option<T>,
}

impl<T> Default for Latest<T> {
    fn default() -> Self {
        Self(Mutex::new(Work {
            running: false,
            next: None,
        }))
    }
}

impl<T: Send + 'static> Latest<T> {
    /// Runs `work` on `job` on a thread of this name, or once the job running now is done.
    pub fn run(self: &Arc<Self>, name: &str, job: T, work: impl Fn(T) + Send + 'static) {
        {
            let mut state = lock(&self.0);
            state.next = Some(job);
            if std::mem::replace(&mut state.running, true) {
                return;
            }
        }
        let latest = self.clone();
        let started = threads::spawn(name, name, move || {
            while let Some(job) = latest.take() {
                // One that panics, which the log has, is over too: the next still runs.
                let _ = catch_unwind(AssertUnwindSafe(|| work(job)));
            }
        });
        if !started {
            lock(&self.0).running = false;
        }
    }

    /// The next job. With none left the work is over, in the same breath, so that no job comes in
    /// between and is forgotten.
    fn take(&self) -> Option<T> {
        let mut state = lock(&self.0);
        let next = state.next.take();
        state.running = next.is_some();
        next
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;

    use super::*;

    #[test]
    fn of_the_jobs_that_come_meanwhile_the_last_runs_next() {
        let latest = Arc::new(Latest::default());
        let (started, starts) = mpsc::channel();
        let (go, wait) = mpsc::channel::<()>();
        let work = move |job: u32| {
            started.send(job).unwrap();
            let _ = wait.recv();
        };
        latest.run("test", 1, work);
        assert_eq!(starts.recv(), Ok(1));
        latest.run("test", 2, |_| panic!("the thread running does it"));
        latest.run("test", 3, |_| panic!("the thread running does it"));
        go.send(()).unwrap();
        assert_eq!(starts.recv(), Ok(3));
        go.send(()).unwrap();
        assert!(starts.recv().is_err(), "nothing left, so its thread ended");
        // And it can start again.
        let (done, dones) = mpsc::channel();
        latest.run("test", 4, move |job| done.send(job).unwrap());
        assert_eq!(dones.recv(), Ok(4));
    }

    #[test]
    fn a_job_that_panics_leaves_the_next_to_run() {
        let latest = Arc::new(Latest::default());
        let (started, starts) = mpsc::channel();
        let (go, wait) = mpsc::channel::<()>();
        let work = move |job: u32| {
            started.send(job).unwrap();
            let _ = wait.recv();
            assert_ne!(job, 1);
        };
        latest.run("test", 1, work);
        assert_eq!(starts.recv(), Ok(1));
        latest.run("test", 2, |_| panic!("the thread running does it"));
        go.send(()).unwrap();
        assert_eq!(starts.recv(), Ok(2));
    }
}
