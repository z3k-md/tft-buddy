//! The hub: the ingress and a thread per pipeline, for reading a live game.
//!
//! [`Hub::submit`] judges a frame ([`crate::gate`]), hands each cut worth reading to its region's
//! lane, and drops the frame. A region that wasn't let through is out of sight in the state.
//! Each lane holds only the newest cut: a pipeline still busy with the last one finds the newest
//! waiting when it's done, never a backlog, so a slow pipeline costs only its own freshness. A
//! cut that looks the same as the lane's last read one ([`crate::cut::similar`]) isn't read
//! again, except every [`REREAD_AFTER`] in case the difference was too small to see, and at once
//! while the last read left a field in doubt ([`GameState::apply`]): the second read that settles
//! it must not wait on the picture changing. Before each
//! read a pipeline sees the state as it stands ([`Pipeline::see`]): the board takes the round
//! from it.
//!
//! **Epochs.** The readings start over at each capture restart ([`Hub::restart`]) and each new
//! match, which the hub sees in the player list ([`MatchWatch`]): a new [`Epoch`] forgets the
//! state and every pipeline's memory, and moves the collector along. Each cut carries the epoch
//! it was captured in, and its reading is applied, and the cut kept, only while that epoch
//! lasts: a read that runs across a restart or a new match is dropped whole. One still running when
//! the gate closes its region is kept from the state too. `GameState::epoch` is the signal for
//! anything downstream; [`crate::Pipeline::new_match`] is each pipeline's.
//!
//! **Failures.** A read that panics is caught: the lane records it ([`crate::state::Lane`]),
//! makes its pipeline anew and carries on; after [`MAX_FAILURES`] in a row it stops reading
//! until the next capture restart, and says why.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use buddy_vision::ocr::TextReader;
use image::RgbaImage;

use crate::collector::Collector;
use crate::cut::{Cut, Region, similar};
use crate::ingress::Ingress;
use crate::matches::{Cause, Epoch, MatchWatch, NewMatch};
use crate::pipeline::Pipeline;
use crate::pipelines;
use crate::state::{GameState, Reading};

/// How long a lane trusts a cut that hasn't changed before it reads it again.
pub const REREAD_AFTER: Duration = Duration::from_secs(3);
/// Reads in a row that may panic before a lane stops reading.
pub const MAX_FAILURES: u32 = 3;

/// Makes a text reader for a lane's thread: each lane gets its own.
pub type MakeOcr = Arc<dyn Fn() -> Arc<dyn TextReader> + Send + Sync>;
/// Makes a region's pipeline, on its lane's thread.
type MakePipeline = Arc<dyn Fn(Region) -> Box<dyn Pipeline> + Send + Sync>;
/// Starts a named thread.
type Spawn<'a> = &'a dyn Fn(String, Box<dyn FnOnce() + Send>) -> std::io::Result<JoinHandle<()>>;

/// The game process a capture runs on: what the collector names the dataset after.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GameProcess {
    pub pid: u32,
    /// When the capture started, Unix ms.
    pub t_ms: u64,
}

pub struct Hub {
    /// Taken by [`Hub::submit`] and [`Hub::restart`] alike, so a frame's cuts are all handed out
    /// in one epoch.
    ingress: Mutex<Ingress>,
    shared: Arc<Shared>,
    threads: Vec<JoinHandle<()>>,
}

/// What the hub and its lanes share.
struct Shared {
    live: Mutex<Live>,
    collector: Option<Arc<Collector>>,
    /// Each lane's inbox, in [`Region::ALL`]'s order.
    slots: Vec<Slot>,
}

/// The state and what decides its epochs. Locked before the collector and the inboxes, never
/// after.
#[derive(Default)]
struct Live {
    state: GameState,
    /// The newest epoch that began with a capture restart: a lane catching up past it resets its
    /// pipeline outright, not just for a new match.
    restart_generation: u64,
    watch: MatchWatch,
    /// The game process of the current run.
    pid: Option<u32>,
    /// When the gate last closed each region in this run, Unix ms, in [`Region::ALL`]'s order: a
    /// cut from before is of something now out of sight.
    closed_ms: [Option<u64>; Region::ALL.len()],
}

impl Live {
    /// Whether a cut of `region` captured at `t_ms`, in epoch `generation`, still counts: that
    /// epoch lasts, and the gate hasn't closed the region since.
    fn counts(&self, generation: u64, region: Region, t_ms: u64) -> bool {
        let at = Region::ALL.iter().position(|&r| r == region);
        let closed = at.and_then(|i| self.closed_ms[i]);
        self.state.epoch.generation == generation && closed.is_none_or(|closed| t_ms > closed)
    }
}

/// What a lane's thread waits on.
#[derive(Default)]
struct Slot {
    inbox: Mutex<Inbox>,
    ready: Condvar,
}

#[derive(Default)]
struct Inbox {
    /// The newest cut, the epoch it was captured in, and when it was put here.
    cut: Option<(Cut, u64, Instant)>,
    /// The region was out of sight since the last cut taken: the next one must be read, changed
    /// or not, for the state to have it in sight again.
    reopened: bool,
    stop: bool,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Hub {
    /// Starts a lane for every region. `collector`, if any, keeps cuts for the labelled dataset.
    pub fn start(make_ocr: MakeOcr, collector: Option<Arc<Collector>>) -> std::io::Result<Self> {
        let make: MakePipeline = Arc::new(move |region| pipelines::make(region, make_ocr()));
        Self::launch(make, collector, &|name, f| {
            std::thread::Builder::new().name(name).spawn(f)
        })
    }

    /// Starts the lanes with `spawn`. If one won't start, those already started are stopped and
    /// joined before the error is returned.
    fn launch(
        make: MakePipeline,
        collector: Option<Arc<Collector>>,
        spawn: Spawn<'_>,
    ) -> std::io::Result<Self> {
        let shared = Arc::new(Shared {
            live: Mutex::new(Live::default()),
            collector,
            slots: Region::ALL.iter().map(|_| Slot::default()).collect(),
        });
        let mut hub = Self {
            ingress: Mutex::new(Ingress::new()),
            shared,
            threads: Vec::new(),
        };
        for (index, region) in Region::ALL.into_iter().enumerate() {
            let (shared, make) = (hub.shared.clone(), make.clone());
            let thread = spawn(
                format!("buddy-lane-{}", region.name()),
                Box::new(move || run_lane(region, index, &shared, make)),
            )?;
            hub.threads.push(thread);
        }
        Ok(hub)
    }

    /// Judges a frame captured at `t_ms` and hands what's worth reading of it to the lanes. Nothing
    /// keeps the frame.
    pub fn submit(&self, frame: &RgbaImage, t_ms: u64) {
        let _span = buddy_perf::span("frame").size(frame.dimensions());
        let mut ingress = lock(&self.ingress);
        let round = lock(&self.shared.live).state.stage.value;
        let (verdict, cuts) = ingress.admit(frame, t_ms, round);
        {
            let state = &mut lock(&self.shared.live).state;
            (state.scene, state.scene_ms) = (verdict.scene, t_ms);
        }
        for (index, (slot, region)) in self.shared.slots.iter().zip(Region::ALL).enumerate() {
            if !verdict.opens(region) {
                let mut inbox = lock(&slot.inbox);
                inbox.cut = None;
                inbox.reopened = true;
                drop(inbox);
                let mut live = lock(&self.shared.live);
                live.closed_ms[index] = Some(t_ms);
                live.state.out_of_sight(region);
            }
        }
        self.hand_out(cuts);
    }

    /// Hands each cut to its region's lane.
    fn hand_out(&self, cuts: Vec<Cut>) {
        let generation = lock(&self.shared.live).state.epoch.generation;
        for cut in cuts {
            if let Some(index) = Region::ALL.iter().position(|&r| r == cut.region()) {
                let slot = &self.shared.slots[index];
                let name = cut.region().name();
                let put = (cut, generation, Instant::now());
                if lock(&slot.inbox).cut.replace(put).is_some() {
                    buddy_perf::count("lane.overtaken", name);
                }
                slot.ready.notify_one();
            }
        }
    }

    /// The game state as it stands.
    pub fn state(&self) -> GameState {
        lock(&self.shared.live).state.clone()
    }

    /// The current epoch: its generation changes whenever the state starts over.
    pub fn epoch(&self) -> Epoch {
        lock(&self.shared.live).state.epoch
    }

    /// The frames that follow are a new run of the capture, of `game` if known: start a new
    /// epoch, forgetting the state and every pipeline's memory, and point the collector at the
    /// game's dataset folder. A failed lane gets another chance.
    pub fn restart(&self, game: Option<GameProcess>) {
        let mut ingress = lock(&self.ingress);
        ingress.reset();
        let mut live = lock(&self.shared.live);
        let generation = live.state.epoch.generation + 1;
        let same_game = game.is_some_and(|g| live.pid == Some(g.pid));
        // The same game after a gap keeps what it knew of the match; the dataset may know more.
        let mut hurt_ms = if same_game {
            live.watch.hurt_ms()
        } else {
            None
        };
        if let (Some(collector), Some(g)) = (&self.shared.collector, game) {
            hurt_ms = hurt_ms.max(collector.start_run(generation, g.pid, g.t_ms));
        }
        live.watch = MatchWatch::resume(hurt_ms);
        live.pid = game.map(|g| g.pid);
        live.restart_generation = generation;
        live.closed_ms = Default::default();
        live.state = GameState {
            epoch: Epoch {
                generation,
                cause: Cause::Restart,
            },
            ..GameState::default()
        };
        self.shared.clear_inboxes();
    }
}

#[cfg(test)]
impl Hub {
    /// Hands out every region of a frame, whatever it shows: a test's frames aren't the game's.
    fn submit_all(&self, frame: RgbaImage, t_ms: u64) {
        let mut ingress = lock(&self.ingress);
        self.hand_out(ingress.cut(&frame, t_ms));
    }
}

impl Drop for Hub {
    fn drop(&mut self) {
        for slot in &self.shared.slots {
            lock(&slot.inbox).stop = true;
            slot.ready.notify_one();
        }
        for thread in self.threads.drain(..) {
            let _ = thread.join();
        }
    }
}

impl Shared {
    fn clear_inboxes(&self) {
        for slot in &self.slots {
            lock(&slot.inbox).cut = None;
        }
    }

    /// Applies a lane's reading of a cut from epoch `generation`, if it still counts. A player list
    /// may settle a new match: the new epoch begins here, and the list is its first reading. Says
    /// whether the reading left a field in doubt.
    fn commit(&self, generation: u64, cut: &Cut, reading: Reading, ms: f32) -> bool {
        let mut live = lock(&self.live);
        let t_ms = cut.meta.t_ms;
        if !live.counts(generation, cut.region(), t_ms) {
            return false;
        }
        if let Reading::Players { players } = &reading
            && let Some(m) = live.watch.observe(players.as_deref(), t_ms)
        {
            self.new_match(&mut live, m);
        }
        let doubt = live.state.apply(reading, t_ms);
        let lane = live.state.lanes.entry(cut.region().name()).or_default();
        lane.took(t_ms, ms);
        lane.error = None;
        doubt
    }

    /// Lets a pipeline see the state ([`Pipeline::see`]) before it reads a cut of epoch
    /// `generation`, unless that epoch is over.
    fn show_state(&self, generation: u64, pipeline: &mut dyn Pipeline) {
        let live = lock(&self.live);
        if live.state.epoch.generation == generation {
            pipeline.see(&live.state);
        }
    }

    /// Notes a cut skipped as unchanged.
    fn skipped(&self, generation: u64, cut: &Cut) {
        let mut live = lock(&self.live);
        if !live.counts(generation, cut.region(), cut.meta.t_ms) {
            return;
        }
        live.state.still(cut.region(), cut.meta.t_ms);
        let lane = live.state.lanes.entry(cut.region().name()).or_default();
        lane.seen_ms = cut.meta.t_ms;
        lane.skipped += 1;
    }

    /// Notes a read of a cut captured at `t_ms`, in epoch `generation`, that panicked.
    fn failed(&self, generation: u64, region: Region, t_ms: u64, why: String) {
        let mut live = lock(&self.live);
        if live.counts(generation, region, t_ms) {
            live.state.failed(region);
        }
        let lane = live.state.lanes.entry(region.name()).or_default();
        lane.seen_ms = t_ms;
        lane.panics += 1;
        lane.error = Some(why);
    }

    /// Starts the epoch of a new match: forgets the old match's readings, moves the collector
    /// along, and drops the cuts waiting from before.
    fn new_match(&self, live: &mut Live, m: NewMatch) {
        live.state.new_match(m);
        if let Some(collector) = &self.collector
            && let Err(e) = collector.new_match(live.state.epoch.generation, m)
        {
            eprintln!("new match: {e}");
        }
        self.clear_inboxes();
    }

    /// Whether the epoch after `generation` began with a capture restart.
    fn restarted_since(&self, generation: u64) -> bool {
        lock(&self.live).restart_generation > generation
    }
}

/// One lane: waits for its region's newest cut, reads it unless it's unchanged, and puts the
/// reading into the state. A panic anywhere in that is caught here.
fn run_lane(region: Region, index: usize, shared: &Shared, make: MakePipeline) {
    let slot = &shared.slots[index];
    let mut worker = Worker::new(region, make);
    loop {
        let (cut, generation, put, reopened) = {
            let mut inbox = lock(&slot.inbox);
            loop {
                if inbox.stop {
                    return;
                }
                if let Some((cut, generation, put)) = inbox.cut.take() {
                    break (cut, generation, put, std::mem::take(&mut inbox.reopened));
                }
                inbox = slot
                    .ready
                    .wait(inbox)
                    .unwrap_or_else(PoisonError::into_inner);
            }
        };
        buddy_perf::took("lane.wait", region.name(), put.elapsed());
        let _span = buddy_perf::span_of("lane", region.name());
        if reopened {
            worker.last = None;
        }
        let handled = catch_unwind(AssertUnwindSafe(|| {
            worker.handle(shared, &cut, generation);
        }));
        if let Err(panic) = handled {
            worker.failed(shared, cut.meta.t_ms, panic_message(panic.as_ref()));
        }
    }
}

/// A lane's own memory: its pipeline, the epoch that pipeline is in, and its last read.
struct Worker {
    region: Region,
    make: MakePipeline,
    /// Made when first needed, and anew after a panic.
    pipeline: Option<Box<dyn Pipeline>>,
    generation: u64,
    /// `None` when the next cut must be read, changed or not.
    last: Option<(Vec<u8>, Instant)>,
    /// Reads in a row that panicked.
    failures: u32,
}

impl Worker {
    fn new(region: Region, make: MakePipeline) -> Self {
        Self {
            region,
            make,
            pipeline: None,
            generation: 0,
            last: None,
            failures: 0,
        }
    }

    fn handle(&mut self, shared: &Shared, cut: &Cut, generation: u64) {
        if generation < self.generation {
            // Handed out just before a newer epoch began.
            return;
        }
        if generation > self.generation {
            let restarted = shared.restarted_since(self.generation);
            if let Some(p) = &mut self.pipeline {
                if restarted { p.reset() } else { p.new_match() }
            }
            if restarted {
                self.failures = 0;
            }
            self.generation = generation;
            self.last = None;
        }
        if self.failures >= MAX_FAILURES {
            return;
        }

        let compare = buddy_perf::span("lane.compare");
        let print = cut.fingerprint();
        let unchanged = self
            .last
            .as_ref()
            .is_some_and(|(p, at)| similar(self.region, p, &print) && at.elapsed() < REREAD_AFTER);
        drop(compare);
        if unchanged {
            buddy_perf::count("lane.unchanged", self.region.name());
            shared.skipped(generation, cut);
            return;
        }

        let region = self.region;
        let make = &self.make;
        let pipeline = self.pipeline.get_or_insert_with(|| make(region));
        shared.show_state(generation, pipeline.as_mut());
        let started = Instant::now();
        let reading = {
            let _span =
                buddy_perf::span_of("lane.read", region.name()).size(cut.image.dimensions());
            pipeline.read(cut)
        };
        let ms = started.elapsed().as_secs_f32() * 1000.0;
        self.failures = 0;

        let collect = buddy_perf::span("lane.collect");
        // The loading screen is nothing but players' names, and nothing labels it.
        if region != Region::Loading
            && let Some(collector) = &shared.collector
            && let Err(e) = collector.offer(generation, cut, &print, &reading)
        {
            eprintln!("couldn't keep a {} cut: {e}", region.name());
        }
        drop(collect);
        let doubt = {
            let _span = buddy_perf::span("lane.commit");
            shared.commit(generation, cut, reading, ms)
        };
        // In doubt, the next cut is read whatever it looks like.
        self.last = (!doubt).then(|| (print, Instant::now()));
    }

    /// A read panicked: drop the pipeline (it's made anew for the next cut) and say so; stop
    /// reading once it keeps happening.
    fn failed(&mut self, shared: &Shared, t_ms: u64, why: String) {
        self.pipeline = None;
        self.last = None;
        self.failures += 1;
        let name = self.region.name();
        let why = if self.failures >= MAX_FAILURES {
            format!("stopped after {MAX_FAILURES} failed reads in a row: {why}")
        } else {
            why
        };
        eprintln!("the {name} lane failed: {why}");
        shared.failed(self.generation, self.region, t_ms, why);
    }
}

fn panic_message(panic: &(dyn std::any::Any + Send)) -> String {
    panic
        .downcast_ref::<&str>()
        .map(|s| (*s).to_string())
        .or_else(|| panic.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "a panic".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::known::Sight;
    use crate::state::{BoardRead, Field, Player};
    use buddy_vision::VisionError;
    use buddy_vision::ocr::{NoOcr, OcrLine, OcrWord};
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicUsize, Ordering};

    /// The regions cut from a frame that shows only what's always there.
    fn in_match() -> impl Iterator<Item = Region> {
        let always = |r: &Region| !Region::PASSING.contains(r);
        Region::ALL.into_iter().filter(always)
    }

    fn wait_for(what: &str, mut done: impl FnMut() -> bool) {
        let deadline = Instant::now() + Duration::from_secs(20);
        while !done() {
            assert!(Instant::now() < deadline, "timed out waiting for {what}");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn temp_root(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("buddy-hub-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn every_lane_reads_its_cut_and_a_still_frame_is_skipped() {
        let make: MakeOcr = Arc::new(|| Arc::new(NoOcr) as Arc<dyn TextReader>);
        let hub = Hub::start(make, None).expect("start");
        let frame = RgbaImage::new(3440, 1440);
        hub.submit_all(frame.clone(), 1);
        wait_for("every lane to read", || {
            hub.state().lanes.len() == in_match().count()
        });
        hub.submit_all(frame, 2);
        wait_for("every lane to see the second frame", || {
            hub.state().lanes.values().all(|l| l.seen_ms == 2)
        });
        let s = hub.state();
        assert!(s.lanes.values().all(|l| l.reads == 1 && l.skipped == 1));
        // The reading is still the first frame's: the second was only seen.
        assert!(s.lanes.values().all(|l| l.t_ms == 1));
        hub.restart(None);
        assert!(hub.state().lanes.is_empty());
        assert_eq!(hub.epoch().generation, 1);
        assert_eq!(hub.epoch().cause, Cause::Restart);
    }

    /// A frame with the shape of a round label ("2-1") where the expanded round bar shows it,
    /// so the stage lane finds it and reads it.
    fn with_stage_label(mut frame: RgbaImage) -> RgbaImage {
        let cream = image::Rgba([230, 220, 200, 255]);
        // Two digits and a dash between them, centre-relative x and y, 3440×1440.
        for (x, y, w, h) in [(-254, 14, 13, 19), (-237, 25, 6, 3), (-228, 14, 13, 19)] {
            for yy in y..y + h {
                for xx in x..x + w {
                    frame.put_pixel((1720 + xx) as u32, yy as u32, cream);
                }
            }
        }
        frame
    }

    /// OCR that waits at a gate, then reads "2-1"; notes which lanes are waiting.
    #[derive(Default)]
    struct Gate {
        open: Mutex<bool>,
        opened: Condvar,
        waiting: Mutex<Vec<String>>,
    }

    struct GatedOcr(Arc<Gate>);

    impl TextReader for GatedOcr {
        fn read(&self, _: &RgbaImage) -> Result<Vec<OcrLine>, VisionError> {
            let name = std::thread::current().name().unwrap_or("").to_string();
            lock(&self.0.waiting).push(name);
            let mut open = lock(&self.0.open);
            while !*open {
                open = self
                    .0
                    .opened
                    .wait(open)
                    .unwrap_or_else(PoisonError::into_inner);
            }
            Ok(vec![OcrLine {
                words: vec![OcrWord {
                    text: "2-1".into(),
                    x: 0.0,
                    y: 0.0,
                    w: 10.0,
                    h: 10.0,
                }],
            }])
        }
    }

    #[test]
    fn a_read_that_runs_across_a_restart_is_dropped() {
        let root = temp_root("across-restart");
        let gate = Arc::new(Gate::default());
        let ocr_gate = gate.clone();
        let make: MakeOcr =
            Arc::new(move || Arc::new(GatedOcr(ocr_gate.clone())) as Arc<dyn TextReader>);
        let collector = Arc::new(Collector::new(root.clone()));
        let hub = Hub::start(make, Some(collector.clone())).expect("start");
        hub.restart(Some(GameProcess { pid: 1, t_ms: 0 }));
        let old_game = collector.game().expect("a game");
        let frame = with_stage_label(RgbaImage::new(3440, 1440));
        hub.submit_all(frame.clone(), 1_000);
        // The stage lane is mid-read of the old run's cut when the capture restarts.
        wait_for("the stage lane to start reading", || {
            lock(&gate.waiting).iter().any(|n| n == "buddy-lane-stage")
        });
        hub.restart(Some(GameProcess { pid: 2, t_ms: 0 }));
        let new_game = collector.game().expect("a game");
        *lock(&gate.open) = true;
        gate.opened.notify_all();
        hub.submit_all(frame, 2_000);
        wait_for("the stage lane to read the new run", || {
            hub.state()
                .lanes
                .get("stage")
                .is_some_and(|l| l.t_ms == 2_000)
        });
        let s = hub.state();
        // Only the new run's read counts, and only it was kept.
        assert_eq!(s.lanes["stage"].reads, 1);
        assert!(s.stage.now().is_some());
        let stage = |game: &str, t: u64| root.join(game).join("stage").join(format!("{t}.json"));
        assert!(!stage(&old_game, 1_000).exists());
        assert!(!stage(&new_game, 1_000).exists());
        assert!(stage(&new_game, 2_000).exists());
        drop(hub);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn a_read_still_running_when_its_region_closes_is_dropped() {
        let gate = Arc::new(Gate::default());
        let ocr_gate = gate.clone();
        let make: MakeOcr =
            Arc::new(move || Arc::new(GatedOcr(ocr_gate.clone())) as Arc<dyn TextReader>);
        let hub = Hub::start(make, None).expect("start");
        let label = with_stage_label(RgbaImage::new(3440, 1440));
        hub.submit_all(label.clone(), 1_000);
        wait_for("the stage lane to start reading", || {
            lock(&gate.waiting).iter().any(|n| n == "buddy-lane-stage")
        });
        // A plain grey frame is no match: every region but the loading screen closes.
        hub.submit(&frame(60), 2_000);
        *lock(&gate.open) = true;
        gate.opened.notify_all();
        hub.submit_all(label, 3_000);
        wait_for("the stage lane to read it again", || {
            let s = hub.state();
            s.lanes.get("stage").is_some_and(|l| l.t_ms == 3_000)
        });
        let s = hub.state();
        assert_eq!(s.lanes["stage"].reads, 1, "only the read since counts");
        assert!(s.stage.now().is_some());
    }

    /// A pipeline that reads a fixed reading, notes its resets, and panics on cuts captured at
    /// a time ending in 13.
    struct Fake {
        region: Region,
        log: Arc<Mutex<Vec<String>>>,
        reading: Arc<dyn Fn(u64) -> Reading + Send + Sync>,
    }

    impl Pipeline for Fake {
        fn region(&self) -> Region {
            self.region
        }
        fn read(&mut self, cut: &Cut) -> Reading {
            assert!(cut.meta.t_ms % 100 != 13, "a broken cut");
            (self.reading)(cut.meta.t_ms)
        }
        fn reset(&mut self) {
            lock(&self.log).push(format!("{} reset", self.region.name()));
        }
        fn new_match(&mut self) {
            lock(&self.log).push(format!("{} new match", self.region.name()));
        }
    }

    fn row_hps(t_ms: u64) -> Vec<Option<u32>> {
        // A match under way until 3s in, then two lists at full HP: a new match.
        if t_ms < 3_000 {
            vec![
                Some(90),
                Some(80),
                Some(70),
                Some(60),
                Some(100),
                Some(100),
                Some(100),
                Some(100),
            ]
        } else {
            vec![Some(100); 8]
        }
    }

    fn fake_reading(region: Region, t_ms: u64) -> Reading {
        match region {
            Region::Players => Reading::Players {
                players: Some(
                    row_hps(t_ms)
                        .into_iter()
                        .enumerate()
                        .map(|(slot, hp)| Player {
                            slot,
                            name: None,
                            hp,
                            you: false,
                            id: None,
                        })
                        .collect(),
                ),
            },
            Region::Board => Reading::Board {
                board: Some(BoardRead {
                    t_ms,
                    enemies: false,
                    covered: false,
                    units: Vec::new(),
                    instruments: None,
                }),
                phase: crate::pipelines::board::Phase::Planning,
                round: crate::pipelines::board::RoundKind::Unknown,
            },
            _ => Reading::Gold {
                gold: Some(Field::new("7", Some(7))),
            },
        }
    }

    fn fake_hub(collector: Option<Arc<Collector>>) -> (Hub, Arc<Mutex<Vec<String>>>) {
        fake_hub_reading(collector, fake_reading)
    }

    fn fake_hub_reading(
        collector: Option<Arc<Collector>>,
        reading: fn(Region, u64) -> Reading,
    ) -> (Hub, Arc<Mutex<Vec<String>>>) {
        let log = Arc::new(Mutex::new(Vec::new()));
        let pipeline_log = log.clone();
        let make: MakePipeline = Arc::new(move |region| {
            Box::new(Fake {
                region,
                log: pipeline_log.clone(),
                reading: Arc::new(move |t| reading(region, t)),
            }) as Box<dyn Pipeline>
        });
        let hub = Hub::launch(make, collector, &|name, f| {
            std::thread::Builder::new().name(name).spawn(f)
        })
        .expect("start");
        (hub, log)
    }

    /// A frame each lane sees as changed from the last: a new shade.
    fn frame(shade: u8) -> RgbaImage {
        RgbaImage::from_pixel(3440, 1440, image::Rgba([shade, shade, shade, 255]))
    }

    fn submit_and_wait(hub: &Hub, shade: u8, t_ms: u64) {
        hub.submit_all(frame(shade), t_ms);
        wait_for("every lane to read", || {
            let s = hub.state();
            in_match().all(|r| s.lanes.get(r.name()).is_some_and(|l| l.seen_ms == t_ms))
        });
    }

    #[test]
    fn a_region_the_gate_closes_is_out_of_sight_and_is_read_again_when_it_opens() {
        let (hub, _) = fake_hub(None);
        submit_and_wait(&hub, 60, 3_000);
        let reads = || hub.state().lanes[Region::Gold.name()].reads;
        let before = reads();
        assert!(hub.state().gold.now().is_some());
        // A plain grey frame is no match.
        hub.submit(&frame(60), 3_100);
        let s = hub.state();
        assert_eq!((s.scene, s.scene_ms), (crate::gate::Scene::Off, 3_100));
        assert!(s.gold.now().is_none());
        assert!(s.gold.value.is_some(), "the last value is held");
        // The same picture is read again, though nothing in it changed.
        submit_and_wait(&hub, 60, 3_200);
        assert_eq!(reads(), before + 1);
        assert!(hub.state().gold.now().is_some());
    }

    #[test]
    fn a_new_match_starts_a_new_epoch_for_the_state_every_pipeline_and_the_dataset() {
        let root = temp_root("new-match");
        let collector = Arc::new(Collector::new(root.clone()));
        let (hub, log) = fake_hub(Some(collector.clone()));
        hub.restart(Some(GameProcess { pid: 1, t_ms: 0 }));
        let base = collector.game().expect("a game");
        submit_and_wait(&hub, 10, 1_000);
        assert!(hub.state().board.value.is_some());
        lock(&log).clear();
        // Two lists at full HP after a hurt one: the second settles a new match.
        submit_and_wait(&hub, 60, 3_000);
        assert_eq!(hub.epoch().generation, 1);
        hub.submit_all(frame(110), 4_000);
        wait_for("the new match", || hub.epoch().generation == 2);
        let s = hub.state();
        assert_eq!(
            s.epoch.cause,
            Cause::NewMatch(NewMatch {
                since_ms: 1_000,
                at_ms: 4_000
            })
        );
        // The list that settled it is the new match's first reading; the old board is gone.
        assert!(s.players.iter().all(|p| p.now().is_some()));
        assert!(s.board.value.as_ref().is_none_or(|b| b.t_ms > 4_000));
        assert!(!s.lanes.is_empty(), "lane counts carry over");
        assert_eq!(collector.game(), Some(format!("{base}-m4")));
        // Every pipeline starts the new match when its next cut comes.
        submit_and_wait(&hub, 160, 5_000);
        let mut calls = lock(&log).clone();
        calls.sort();
        let mut want: Vec<String> = in_match()
            .map(|r| format!("{} new match", r.name()))
            .collect();
        want.sort();
        assert_eq!(calls, want);
        drop(hub);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn a_value_in_doubt_is_read_again_though_the_cut_is_unchanged() {
        let (hub, _) = fake_hub_reading(None, |region, t_ms| match region {
            Region::Level => {
                let level = if t_ms < 2_000 { 4 } else { 7 };
                Reading::Level {
                    level: Some(Field::new("", Some(level))),
                }
            }
            _ => fake_reading(region, 0),
        });
        let level = || {
            let s = hub.state();
            let lane = &s.lanes["level"];
            (
                s.level.value,
                s.level.confirmed_ms,
                lane.reads,
                lane.skipped,
            )
        };
        submit_and_wait(&hub, 10, 1_000);
        // Nothing changed: skipped, and the level is confirmed all the same.
        submit_and_wait(&hub, 10, 1_100);
        assert_eq!(level(), (Some(4), 1_100, 1, 1));
        // Three levels up at once: doubted.
        submit_and_wait(&hub, 60, 2_000);
        assert_eq!(level(), (Some(4), 1_100, 2, 1));
        assert_eq!(hub.state().level.sight, Sight::Doubted);
        // The same picture is read again at once, not in REREAD_AFTER, and settles it.
        submit_and_wait(&hub, 60, 2_100);
        assert_eq!(level(), (Some(7), 2_100, 3, 1));
        // Settled, the lane skips again.
        submit_and_wait(&hub, 60, 2_200);
        assert_eq!(level(), (Some(7), 2_200, 3, 2));
    }

    #[test]
    fn a_lane_that_panics_recovers_then_stops_and_says_why() {
        let (hub, _) = fake_hub(None);
        submit_and_wait(&hub, 10, 1_000);
        // One bad cut: the lane says so, makes its pipeline anew and reads the next.
        submit_and_wait(&hub, 20, 1_013);
        let gold = || hub.state().lanes["gold"].clone();
        assert_eq!(gold().panics, 1);
        assert_eq!(hub.state().gold.sight, Sight::Unreadable);
        assert_eq!(hub.state().gold.value, Some(7), "the last good read stands");
        assert!(
            gold()
                .error
                .as_deref()
                .is_some_and(|e| e.contains("a broken cut"))
        );
        submit_and_wait(&hub, 30, 2_000);
        assert_eq!((gold().reads, gold().error), (2, None));
        // Bad cuts again and again: it stops reading.
        for (i, t) in [3_013, 4_013, 5_013].into_iter().enumerate() {
            submit_and_wait(&hub, 40 + i as u8 * 10, t);
        }
        assert!(
            gold()
                .error
                .as_deref()
                .is_some_and(|e| e.starts_with("stopped"))
        );
        hub.submit_all(frame(200), 6_000);
        std::thread::sleep(Duration::from_millis(200));
        assert_eq!(gold().reads, 2);
        // A capture restart gives it another chance.
        hub.restart(None);
        submit_and_wait(&hub, 210, 7_000);
        assert_eq!((gold().reads, gold().error), (1, None));
    }

    #[test]
    fn a_lane_that_wont_start_stops_those_that_did() {
        let started = Arc::new(AtomicUsize::new(0));
        let running = Arc::new(AtomicUsize::new(0));
        let make: MakePipeline = Arc::new(|region| pipelines::make(region, Arc::new(NoOcr)));
        let (s, r) = (started.clone(), running.clone());
        let spawn = move |name: String, f: Box<dyn FnOnce() + Send>| {
            if s.fetch_add(1, Ordering::SeqCst) == 3 {
                return Err(std::io::Error::other("no more threads"));
            }
            let r = r.clone();
            r.fetch_add(1, Ordering::SeqCst);
            std::thread::Builder::new().name(name).spawn(move || {
                f();
                r.fetch_sub(1, Ordering::SeqCst);
            })
        };
        let result = Hub::launch(make, None, &spawn);
        assert!(result.is_err());
        // The three lanes that started were stopped and joined before the error came back.
        assert_eq!(running.load(Ordering::SeqCst), 0);
    }
}
