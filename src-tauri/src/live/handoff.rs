//! What passes from the capture to the shop worker: the newest frame, and which run of capture is
//! under way.
//!
//! Each run has a number, its generation, and the worker drops every frame and read of an older
//! one. So a slow read of the last game never reaches the planner as the next one's. Ending a run
//! first waits for a read that is just being handed on, then moves the generation on, and only then
//! tells anyone.

use std::sync::Mutex;

use buddy_capture::CapturedFrame;

use crate::locks::lock;

/// One run of capture: a capture session of one game window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Run {
    /// Goes up with every run.
    pub generation: u64,
    /// The game process the run captures.
    pub pid: u32,
}

/// A frame and the run it belongs to.
pub struct Tagged {
    pub frame: CapturedFrame,
    pub run: Run,
}

#[derive(Default)]
pub struct Handoff {
    /// Of the run under way. Held while a read lands.
    generation: Mutex<u64>,
    /// One frame, not a queue: one that waits behind another is already stale.
    waiting: Mutex<Option<Tagged>>,
}

impl Handoff {
    /// Starts a new generation and returns it: nothing of the old one is read once this returns.
    pub fn advance(&self) -> u64 {
        let generation = {
            let mut generation = lock(&self.generation);
            *generation += 1;
            *generation
        };
        *lock(&self.waiting) = None;
        generation
    }

    /// Leaves a frame for the worker. Returns whether it replaced one the worker hadn't taken.
    pub fn put(&self, frame: Tagged) -> bool {
        lock(&self.waiting).replace(frame).is_some()
    }

    /// The frame waiting, unless its run has ended.
    pub fn take(&self) -> Option<Tagged> {
        let tagged = lock(&self.waiting).take()?;
        let current = *lock(&self.generation);
        (tagged.run.generation == current).then_some(tagged)
    }

    pub fn has_frame(&self) -> bool {
        lock(&self.waiting).is_some()
    }

    /// Runs `land` if `run` is still under way, and keeps it so meanwhile.
    pub fn if_current(&self, run: Run, land: impl FnOnce()) {
        let generation = lock(&self.generation);
        if *generation == run.generation {
            land();
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Duration;

    use super::*;

    #[test]
    fn advancing_waits_for_a_read_landing_and_stops_the_rest() {
        let handoff = Handoff::default();
        let run = Run {
            generation: handoff.advance(),
            pid: 1,
        };
        let landed = AtomicBool::new(false);
        let (entered_tx, entered_rx) = crossbeam_channel::bounded(1);
        std::thread::scope(|s| {
            s.spawn(|| {
                handoff.if_current(run, || {
                    entered_tx.send(()).unwrap();
                    std::thread::sleep(Duration::from_millis(100));
                    landed.store(true, Ordering::SeqCst);
                });
            });
            entered_rx.recv().unwrap();
            handoff.advance();
            assert!(landed.load(Ordering::SeqCst), "advance waited for it");
        });
        handoff.if_current(run, || panic!("a read of an ended run landed"));
    }
}
