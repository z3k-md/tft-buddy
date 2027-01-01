//! A lane: the thread that reads one region.
//!
//! It holds only the newest cut: a pipeline still busy with the last one finds the newest waiting when
//! it's done, never a backlog, so a slow pipeline costs only its own freshness.
//!
//! What looks the same as the last cut it read ([`similar`]) isn't read again while that read stands
//! for it ([`LastRead`]).
//!
//! A read that panics is caught: the lane says so ([`crate::state::Lane`]), makes its pipeline anew and
//! carries on; after [`MAX_FAILURES`] in a row it stops reading until the next capture restart.

use std::any::Any;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::time::Instant;

use super::{MakePipeline, Shared, lock};
use crate::cut::{Cut, Region, similar};
use crate::matches::Generation;
use crate::pipeline::Pipeline;

/// How long what hasn't changed goes unread: the difference may be too small to see.
const REREAD_AFTER_MS: u64 = 3_000;
/// How long while a field is in doubt ([`crate::GameState::apply`]): the second read that settles it must
/// not wait on the picture changing, but sooner it would hardly be a second look. Frames looked at whole
/// are further apart.
const SECOND_AFTER_MS: u64 = 80;
/// Reads in a row that may panic before a lane stops reading.
const MAX_FAILURES: u32 = 3;

/// What a lane's thread waits on.
#[derive(Default)]
pub(super) struct Slot {
    inbox: Mutex<Inbox>,
    ready: Condvar,
}

#[derive(Default)]
struct Inbox {
    /// The newest cut.
    cut: Option<Put>,
    /// The lane's last read, while what looks like it needn't be read. Not while it reads: by the time
    /// it's done, its last read is another.
    last: Option<Last>,
    /// The region went out of sight while the lane was reading: that read is no longer one to go by, and
    /// the next cut must be read, changed or not, for the state to have the region in sight again.
    closed: bool,
    /// The memory of the last cut read, for the next one.
    room: Vec<u8>,
    stop: bool,
}

pub(super) struct Put {
    pub cut: Arc<Cut>,
    pub print: Vec<u8>,
    /// The epoch it was captured in.
    pub generation: Generation,
    pub at: Instant,
}

struct Last {
    print: Vec<u8>,
    generation: Generation,
    read: LastRead,
}

impl Last {
    /// Whether a cut captured at `t_ms`, with this print, needn't be read.
    fn stands_for(&self, region: Region, print: &[u8], generation: Generation, t_ms: u64) -> bool {
        self.generation == generation
            && self.read.stands(t_ms)
            && similar(region, &self.print, print)
    }
}

/// The last read of a region, whoever made it.
#[derive(Clone, Copy)]
pub(super) struct LastRead {
    /// When what it read was captured, Unix ms.
    pub t_ms: u64,
    /// It left a field in doubt.
    pub doubt: bool,
}

impl LastRead {
    /// Whether it goes for what looks the same at `t_ms`. Not for a time before it: the clock was set
    /// back.
    pub fn stands(self, t_ms: u64) -> bool {
        let for_ms = if self.doubt {
            SECOND_AFTER_MS
        } else {
            REREAD_AFTER_MS
        };
        t_ms.checked_sub(self.t_ms).is_some_and(|ms| ms < for_ms)
    }

    /// Whether another read at `t_ms` is for a change in the picture, as no other was due.
    pub fn saw_it_move(self, t_ms: u64) -> bool {
        !self.doubt && self.stands(t_ms)
    }
}

impl Slot {
    /// Whether a cut with this print shows nothing the lane hasn't read.
    pub fn has_read(
        &self,
        region: Region,
        print: &[u8],
        generation: Generation,
        t_ms: u64,
    ) -> bool {
        let inbox = lock(&self.inbox);
        let last = inbox.last.as_ref().filter(|_| inbox.cut.is_none());
        last.is_some_and(|l| l.stands_for(region, print, generation, t_ms))
    }

    /// Says whether the cut takes the place of one that was never read.
    pub fn put(&self, put: Put) -> bool {
        let overtaken = lock(&self.inbox).cut.replace(put).is_some();
        self.ready.notify_one();
        overtaken
    }

    pub fn room(&self) -> Vec<u8> {
        std::mem::take(&mut lock(&self.inbox).room)
    }

    /// The region is out of sight.
    pub fn close(&self) {
        let mut inbox = lock(&self.inbox);
        (inbox.cut, inbox.last, inbox.closed) = (None, None, true);
    }

    /// Another epoch began: what's waiting is from before.
    pub fn clear(&self) {
        let mut inbox = lock(&self.inbox);
        (inbox.cut, inbox.room) = (None, Vec::new());
    }

    pub fn stop(&self) {
        lock(&self.inbox).stop = true;
        self.ready.notify_one();
    }

    /// Whether its lane is done with every cut it was given: the last one's memory is back.
    #[cfg(test)]
    pub fn is_idle(&self) -> bool {
        let inbox = lock(&self.inbox);
        inbox.cut.is_none() && !inbox.room.is_empty()
    }

    /// Takes the newest cut once there is one, and what was read before it; `None` to stop.
    fn next(&self) -> Option<(Put, Option<Last>)> {
        let mut inbox = lock(&self.inbox);
        loop {
            if inbox.stop {
                return None;
            }
            if let Some(put) = inbox.cut.take() {
                inbox.closed = false;
                return Some((put, inbox.last.take()));
            }
            let woken = self.ready.wait(inbox);
            inbox = woken.unwrap_or_else(PoisonError::into_inner);
        }
    }

    /// The lane is done with the cut it took. Its memory is spare, unless the collector holds on to it.
    fn done(&self, cut: Arc<Cut>, last: Option<Last>) {
        let mut inbox = lock(&self.inbox);
        inbox.last = last.filter(|_| !inbox.closed);
        if let Some(cut) = Arc::into_inner(cut) {
            inbox.room = cut.image.into_raw();
        }
    }
}

/// Reads the cuts of `region` until the hub stops.
pub(super) fn run(region: Region, shared: &Shared, make: MakePipeline) {
    let slot = shared.slot(region);
    let mut worker = Worker {
        region,
        make,
        pipeline: None,
        generation: Generation::default(),
        failures: 0,
    };
    while let Some((put, last)) = slot.next() {
        buddy_perf::took("lane.wait", region.name(), put.at.elapsed());
        let _span = buddy_perf::span_of("lane", region.name());
        let handled = catch_unwind(AssertUnwindSafe(|| worker.handle(shared, &put, last)));
        let last = handled.unwrap_or_else(|panic| {
            worker.failed(shared, put.cut.meta.t_ms, panic_message(panic.as_ref()));
            None
        });
        slot.done(put.cut, last);
    }
}

struct Worker {
    region: Region,
    make: MakePipeline,
    /// Made when first needed, and anew after a panic.
    pipeline: Option<Box<dyn Pipeline>>,
    /// The epoch the pipeline is in.
    generation: Generation,
    /// Reads in a row that panicked.
    failures: u32,
}

impl Worker {
    /// Reads a cut, unless it shows what `last` did, and puts the reading into the state. Gives what was
    /// read last now.
    fn handle(&mut self, shared: &Shared, put: &Put, last: Option<Last>) -> Option<Last> {
        let (region, t_ms) = (self.region, put.cut.meta.t_ms);
        let last = last.filter(|_| put.generation == self.generation);
        self.turn_to(put.generation, shared);
        if self.failures >= MAX_FAILURES {
            return None;
        }
        // It was busy when this came, with one that looks the same.
        if last
            .as_ref()
            .is_some_and(|l| l.stands_for(region, &put.print, put.generation, t_ms))
        {
            shared.unchanged(put.generation, region, t_ms);
            return last;
        }
        let moved = last.is_some_and(|l| l.read.saw_it_move(t_ms));

        let pipeline = self.pipeline.get_or_insert_with(|| (self.make)(region));
        shared.show_state(put.generation, pipeline.as_mut());
        let started = Instant::now();
        let reading = {
            let size = put.cut.image.dimensions();
            let _span = buddy_perf::span_of("lane.read", region.name()).size(size);
            pipeline.read(&put.cut)
        };
        let ms = started.elapsed().as_secs_f32() * 1000.0;
        self.failures = 0;

        shared.collect(put, &reading);
        let taken = shared.commit(put, reading, ms);
        if let Some(taken) = &taken {
            taken.log(moved);
        }
        if region == Region::Board {
            shared.show_collector(put);
        }
        Some(Last {
            print: put.print.clone(),
            generation: put.generation,
            read: LastRead {
                t_ms,
                doubt: taken.is_some_and(|t| t.doubt),
            },
        })
    }

    /// Follows the hub into the epoch `generation`: the pipeline forgets what's over, and after a capture
    /// restart a lane that stopped gets another chance.
    fn turn_to(&mut self, generation: Generation, shared: &Shared) {
        if generation == self.generation {
            return;
        }
        let restarted = lock(&shared.live).restarted_since(self.generation);
        self.generation = generation;
        if let Some(pipeline) = &mut self.pipeline {
            if restarted {
                pipeline.reset();
            } else {
                pipeline.new_match();
            }
        }
        if restarted {
            self.failures = 0;
        }
    }

    /// A read panicked: drop the pipeline (it's made anew for the next cut) and say so; stop
    /// reading once it keeps happening.
    fn failed(&mut self, shared: &Shared, t_ms: u64, why: String) {
        self.pipeline = None;
        self.failures += 1;
        let name = self.region.name();
        // The log isn't told why: a panic may quote what was read.
        let why = if self.failures >= MAX_FAILURES {
            log::error!("the {name} lane stopped after {MAX_FAILURES} failed reads in a row");
            format!("stopped after {MAX_FAILURES} failed reads in a row: {why}")
        } else {
            log::warn!("a read of the {name} lane failed");
            why
        };
        shared.failed(self.generation, self.region, t_ms, why);
    }
}

fn panic_message(panic: &(dyn Any + Send)) -> String {
    panic
        .downcast_ref::<&str>()
        .map(|s| (*s).to_string())
        .or_else(|| panic.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "a panic".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::meta;
    use image::RgbaImage;

    #[test]
    fn a_read_stands_for_a_while_and_for_less_while_in_doubt() {
        let stands = |doubt| {
            let read = LastRead { t_ms: 9_000, doubt };
            [8_000, 9_050, 9_100, 11_900, 12_000].map(|t_ms| read.stands(t_ms))
        };
        // The first is from before: the clock was set back.
        assert_eq!(stands(false), [false, true, true, true, false]);
        assert_eq!(stands(true), [false, true, false, false, false]);
    }

    /// While a lane reads, what looks like its last read is still handed to it: the state will be
    /// of the cut it's reading now.
    #[test]
    fn nothing_is_skipped_while_its_lane_is_busy_or_after_its_region_closed() {
        let print = vec![100; 576];
        let slot = Slot::default();
        let put = || Put {
            cut: Arc::new(Cut {
                image: RgbaImage::new(1, 1),
                meta: meta(Region::Gold, 0),
            }),
            print: print.clone(),
            generation: Generation(3),
            at: Instant::now(),
        };
        let last = || {
            Some(Last {
                print: print.clone(),
                generation: Generation(3),
                read: LastRead {
                    t_ms: 1_000,
                    doubt: false,
                },
            })
        };
        let read = |print: &[u8], generation| {
            slot.has_read(Region::Gold, print, Generation(generation), 1_100)
        };
        slot.put(put());
        let (first, _) = slot.next().expect("a cut");
        slot.done(first.cut, last());
        assert!(read(&print, 3));
        assert!(!read(&print, 4), "another epoch");
        assert!(!read(&[140; 576], 3), "another picture");

        slot.put(put());
        assert!(!read(&print, 3), "a newer one waits");
        let (second, before) = slot.next().expect("a cut");
        assert!(before.is_some());
        assert!(!read(&print, 3), "it's busy");
        slot.close();
        slot.done(second.cut, last());
        assert!(!read(&print, 3), "it went out of sight meanwhile");

        slot.put(put());
        let (third, before) = slot.next().expect("a cut");
        assert!(before.is_none(), "it must be read again");
        slot.done(third.cut, last());
        assert!(read(&print, 3));
        slot.close();
        assert!(!read(&print, 3), "it's out of sight");
    }
}
