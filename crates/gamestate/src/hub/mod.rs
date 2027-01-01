//! The hub: the ingress and a lane per region, for reading a live game.
//!
//! [`Hub::submit`] judges a frame ([`crate::gate`]) and hands each cut worth reading to its region's
//! lane ([`lane`]). A region that wasn't let through is out of sight in the state, and what looks as it
//! did when its lane last read it isn't even copied out of the frame. Before each read a pipeline sees
//! the state as it stands ([`Pipeline::see`]): the board takes the round from it.
//!
//! The readings start over at each capture restart ([`Hub::restart`]) and each new match, which the hub
//! sees in the player list ([`MatchWatch`]): a new [`Epoch`] forgets the state and every pipeline's
//! memory, and moves the collector along. A reading is applied, and its cut kept, only in the epoch the
//! cut was captured in ([`live`]).

mod lane;
mod live;

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use buddy_vision::Frame;
use buddy_vision::ocr::TextReader;

use self::lane::{LastRead, Put, Slot};
use self::live::{Live, Taken};
use crate::collector::Collector;
use crate::cut::{Region, Seen};
use crate::gate::{Scene, Verdict};
use crate::ingress::{Ingress, Part};
use crate::matches::{Epoch, Generation, MatchWatch};
use crate::pipeline::Pipeline;
use crate::pipelines;
use crate::state::{Fresh, GameState, Reading, ShopSlot};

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

/// Which regions a hub reads by itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Lanes {
    /// Those no feature uses ([`Region::EXTRAS`]).
    pub extras: bool,
    /// The shop. Off, its reads come from outside ([`Hub::shop`]).
    pub shop: bool,
}

impl Lanes {
    pub const ALL: Lanes = Lanes {
        extras: true,
        shop: true,
    };

    fn read(self, region: Region) -> bool {
        match region {
            Region::Shop => self.shop,
            _ => self.extras || !Region::EXTRAS.contains(&region),
        }
    }
}

pub struct Hub {
    /// Taken by [`Hub::submit`] and [`Hub::restart`] alike, so a frame's cuts are all handed out
    /// in one epoch.
    ingress: Mutex<Ingress>,
    lanes: Mutex<Lanes>,
    shared: Arc<Shared>,
    threads: Vec<JoinHandle<()>>,
}

/// What the hub and its lanes share.
struct Shared {
    /// Locked before the collector and the slots, never after.
    live: Mutex<Live>,
    collector: Option<Arc<Collector>>,
    /// Each region's, by `region as usize`.
    slots: [Slot; Region::ALL.len()],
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
            live: Mutex::default(),
            collector,
            slots: Default::default(),
        });
        let mut hub = Self {
            ingress: Mutex::default(),
            lanes: Mutex::new(Lanes::ALL),
            shared,
            threads: Vec::new(),
        };
        for region in Region::ALL {
            let (shared, make) = (hub.shared.clone(), make.clone());
            let thread = spawn(
                format!("buddy-lane-{}", region.name()),
                Box::new(move || lane::run(region, &shared, make)),
            )?;
            hub.threads.push(thread);
        }
        Ok(hub)
    }

    /// Reads these regions from the next frame on: all of them until told otherwise.
    pub fn set_lanes(&self, lanes: Lanes) {
        *lock(&self.lanes) = lanes;
    }

    /// Judges a frame captured at `t_ms`, hands what's worth reading of it to the lanes, and says
    /// what it shows. Nothing keeps the frame.
    pub fn submit<'a>(&self, frame: impl Into<Frame<'a>>, t_ms: u64) -> Scene {
        let frame = frame.into();
        let _span = buddy_perf::span("frame").size(frame.dimensions());
        let mut ingress = lock(&self.ingress);
        let due = ingress.due(frame, t_ms);
        let known_new = match &due.part {
            Part::Nothing => return ingress.scene(),
            Part::Board(board) if self.has_read(board) => return ingress.scene(),
            Part::Board(_) => true,
            Part::Whole => false,
        };
        let round = lock(&self.shared.live).state.stage.value;
        let lanes = *lock(&self.lanes);
        let (verdict, seen) = ingress.admit(due, round, |r| lanes.read(r));
        self.shared.judged(verdict, lanes, t_ms);
        for seen in seen {
            if known_new || !self.has_read(&seen) {
                self.hand_out(&seen);
            }
        }
        verdict.scene
    }

    /// Whether a region looks the same as when its lane last read it, which then counts as another
    /// look at it.
    fn has_read(&self, seen: &Seen<'_>) -> bool {
        let (region, t_ms) = (seen.region(), seen.meta.t_ms);
        let generation = lock(&self.shared.live).generation();
        let slot = self.shared.slot(region);
        let read = slot.has_read(region, seen.fingerprint(), generation, t_ms);
        if read {
            self.shared.unchanged(generation, region, t_ms);
        }
        read
    }

    /// Hands a region to its lane.
    fn hand_out(&self, seen: &Seen<'_>) {
        let region = seen.region();
        let slot = self.shared.slot(region);
        let generation = lock(&self.shared.live).generation();
        let cut = {
            let size = seen.pixels.dimensions();
            let _span = buddy_perf::span_of("frame.cut", region.name()).size(size);
            seen.cut_in(slot.room())
        };
        buddy_perf::took_since("lane.given", region.name(), seen.meta.t_ms);
        let overtaken = slot.put(Put {
            cut: Arc::new(cut),
            print: seen.fingerprint().to_vec(),
            generation,
            at: Instant::now(),
        });
        if overtaken {
            buddy_perf::count("lane.overtaken", region.name());
        }
    }

    /// Takes the shop as something else read it in a frame captured at `t_ms`, its cards left to
    /// right; `None` when it wasn't there. It counts while the gate lets the shop through.
    pub fn shop(&self, cards: Option<Vec<ShopSlot>>, t_ms: u64, ms: f32) {
        let live = &mut *lock(&self.shared.live);
        if !live.shop_open || !live.counts(live.generation(), Region::Shop, t_ms) {
            return;
        }
        let last = live.shop_read.as_ref();
        // The same cards again are a still shop's, as when a lane finds its cut unchanged.
        if last.is_some_and(|(last, read)| cards.as_ref() == Some(last) && read.stands(t_ms)) {
            live.unchanged(Region::Shop, t_ms);
            return;
        }
        let moved = last.is_some_and(|(_, read)| read.saw_it_move(t_ms));
        let shop = cards.clone();
        let fresh = Fresh::new(Reading::Shop { shop }, t_ms, ms, &mut live.watch);
        let taken = live.take(fresh);
        taken.log(moved);
        let doubt = taken.doubt;
        live.shop_read = cards.map(|cards| (cards, LastRead { t_ms, doubt }));
    }

    /// Logs how long ago each region on screen was last seen as the state has it: what whoever
    /// takes the state now gets.
    pub fn log_ages(&self) {
        if !buddy_perf::on() {
            return;
        }
        for (region, seen_ms) in lock(&self.shared.live).on_screen() {
            buddy_perf::took_since("state.age", region.name(), seen_ms);
        }
    }

    /// The game state as it stands.
    pub fn state(&self) -> GameState {
        lock(&self.shared.live).state.clone()
    }

    /// Waits until the state says something new of the match since `news`, which an earlier call
    /// gave (0 at first), but no longer than `at_most`. Gives what to wait on next.
    pub fn wait(&self, news: u64, at_most: Duration) -> u64 {
        let live = lock(&self.shared.live);
        let told = live.news.told.clone();
        let waited = told.wait_timeout_while(live, at_most, |live| live.news.count == news);
        waited.unwrap_or_else(PoisonError::into_inner).0.news.count
    }

    /// The current epoch: its generation changes whenever the state starts over.
    pub fn epoch(&self) -> Epoch {
        lock(&self.shared.live).state.epoch
    }

    /// The frames that follow are a new run of the capture, of `game` if known: start a new
    /// epoch, forgetting the state and every pipeline's memory, and point the collector at the
    /// game's dataset folder. A failed lane gets another chance.
    pub fn restart(&self, game: Option<GameProcess>) {
        // Held throughout: a frame that comes meanwhile waits to be the new run's.
        let mut ingress = lock(&self.ingress);
        ingress.reset();
        // The disk is read first, and the state locked after: a disk that hangs holds up no lane.
        let run = (self.shared.collector.as_ref().zip(game))
            .map(|(collector, g)| (collector, collector.find(g.pid, g.t_ms)));
        let mut live = lock(&self.shared.live);
        let generation = live.generation().next();
        // The same game after a gap keeps what it knew of the match; the dataset may know more.
        let same_game = game.is_some_and(|g| live.pid == Some(g.pid));
        let known = live.watch.hurt_ms().filter(|_| same_game);
        let kept = run.and_then(|(collector, found)| collector.start_run(generation, found));
        let watch = MatchWatch::resume(known.max(kept));
        live.restart(generation, game.map(|g| g.pid), watch);
        self.shared.clear_slots();
    }

    /// Waits until what the collector has kept so far is written, at exit.
    pub fn flush(&self) {
        if let Some(collector) = &self.shared.collector {
            collector.flush();
        }
    }
}

#[cfg(test)]
impl Hub {
    /// Hands out every region of a frame, whatever it shows: a test's frames aren't the game's.
    fn submit_all(&self, frame: &image::RgbaImage, t_ms: u64) {
        let mut ingress = lock(&self.ingress);
        for seen in ingress.find(frame.into(), t_ms, |_| true) {
            if !self.has_read(&seen) {
                self.hand_out(&seen);
            }
        }
    }
}

impl Drop for Hub {
    fn drop(&mut self) {
        for slot in &self.shared.slots {
            slot.stop();
        }
        for thread in self.threads.drain(..) {
            let _ = thread.join();
        }
    }
}

impl Shared {
    fn slot(&self, region: Region) -> &Slot {
        &self.slots[region as usize]
    }

    fn clear_slots(&self) {
        self.slots.iter().for_each(Slot::clear);
    }

    /// Takes in what the gate said of a frame captured at `t_ms`, and closes the regions it holds back
    /// and those not in `lanes`. The shop stays open: what reads it instead asks the gate too.
    fn judged(&self, verdict: Verdict, lanes: Lanes, t_ms: u64) {
        let live = &mut *lock(&self.live);
        live.judged(verdict, t_ms);
        let read = |region| lanes.read(region) || region == Region::Shop;
        for region in Region::ALL {
            if !(read(region) && verdict.opens(region)) {
                self.slot(region).close();
                live.close(region, t_ms);
            }
        }
    }

    fn collect(&self, put: &Put, reading: &Reading) {
        let _span = buddy_perf::span("lane.collect");
        if let Some(collector) = &self.collector {
            collector.offer(put.generation, &put.cut, &put.print, reading);
        }
    }

    /// Applies a lane's reading of a cut, if it still counts. A player list may settle a new match: the
    /// new epoch begins here, and the list is its first reading. The collector moves along, and the
    /// cuts waiting from before are dropped.
    fn commit(&self, put: &Put, reading: Reading, ms: f32) -> Option<Taken> {
        let _span = buddy_perf::span("lane.commit");
        let live = &mut *lock(&self.live);
        let (region, t_ms) = (put.cut.region(), put.cut.meta.t_ms);
        if !live.counts(put.generation, region, t_ms) {
            return None;
        }
        let fresh = Fresh::new(reading, t_ms, ms, &mut live.watch);
        let new_match = fresh.new_match;
        let taken = live.take(fresh);
        if let Some(m) = new_match {
            if let Some(collector) = &self.collector {
                collector.new_match(live.generation(), m);
            }
            self.clear_slots();
        }
        Some(taken)
    }

    /// Lets a pipeline see the state ([`Pipeline::see`]) before it reads a cut of epoch
    /// `generation`, unless that epoch is over.
    fn show_state(&self, generation: Generation, pipeline: &mut dyn Pipeline) {
        let live = lock(&self.live);
        if live.generation() == generation {
            pipeline.see(&live.state);
        }
    }

    /// Shows the collector a board cut with its units as they were just named.
    fn show_collector(&self, put: &Put) {
        let Some(collector) = &self.collector else {
            return;
        };
        let _span = buddy_perf::span("lane.burst");
        let (named, fight_ms) = {
            let live = lock(&self.live);
            (live.state.board.value.clone(), live.fight_ms)
        };
        let named = named.filter(|board| board.t_ms == put.cut.meta.t_ms);
        collector.saw_board(put.generation, &put.cut, named, fight_ms);
    }

    fn unchanged(&self, generation: Generation, region: Region, t_ms: u64) {
        let mut live = lock(&self.live);
        if live.counts(generation, region, t_ms) {
            live.unchanged(region, t_ms);
        }
    }

    /// Notes a read of a cut captured at `t_ms`, in epoch `generation`, that panicked. The lanes' counts
    /// carry over to a new match, and start over with a new run.
    fn failed(&self, generation: Generation, region: Region, t_ms: u64, why: String) {
        let mut live = lock(&self.live);
        if live.restarted_since(generation) {
            return;
        }
        if live.counts(generation, region, t_ms) {
            live.state.failed(region);
        }
        let lane = live.state.lanes.entry(region).or_default();
        lane.seen_ms = t_ms;
        lane.panics += 1;
        lane.error = Some(why);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cut::Cut;
    use crate::dataset::{Burst, Why};
    use crate::known::Visibility;
    use crate::matches::{Cause, NewMatch};
    use crate::pipelines::board::{Phase, RoundKind};
    use crate::sight::{Look, Says, Sight, Sign};
    use crate::state::{BoardRead, BoardUnit, Player, Spot};
    use crate::testing::{TempDir, unit, with_round};
    use buddy_vision::VisionError;
    use buddy_vision::ocr::{NoOcr, OcrLine, OcrWord};
    use image::RgbaImage;
    use std::sync::Condvar;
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

    #[test]
    fn whoever_waits_hears_of_news_at_once_and_only_of_news() {
        let make: MakeOcr = Arc::new(|| Arc::new(NoOcr) as Arc<dyn TextReader>);
        let hub = Hub::start(make, None).expect("start");
        lock(&hub.shared.live).shop_open = true;
        let (moment, long) = (Duration::from_millis(1), Duration::from_secs(20));
        let card = |name: &str| ShopSlot {
            name: Some(name.into()),
            unread: false,
            changed: false,
        };
        let shop = |name, t_ms| hub.shop(Some(vec![card(name)]), t_ms, 0.0);
        assert_eq!(hub.wait(0, moment), 0);
        shop("Jinx", 1);
        let first = hub.wait(0, moment);
        assert_ne!(first, 0);
        // The same again is no news.
        shop("Jinx", 2);
        assert_eq!(hub.wait(first, moment), first);
        let hears_of = |last, happens: &dyn Fn()| {
            std::thread::scope(|s| {
                let waiting = s.spawn(|| (hub.wait(last, long), Instant::now()));
                std::thread::sleep(Duration::from_millis(50));
                let told = Instant::now();
                happens();
                let (news, heard) = waiting.join().expect("waited");
                assert_ne!(news, last);
                assert!(heard.duration_since(told) < long / 2);
                news
            })
        };
        let second = hears_of(first, &|| shop("Lux", 3));
        hears_of(second, &|| hub.restart(None));
    }

    #[test]
    fn every_lane_reads_its_cut_and_a_still_frame_is_skipped() {
        let make: MakeOcr = Arc::new(|| Arc::new(NoOcr) as Arc<dyn TextReader>);
        let hub = Hub::start(make, None).expect("start");
        let frame = RgbaImage::new(3440, 1440);
        hub.submit_all(&frame, 1);
        wait_for("every lane to read", || {
            hub.state().lanes.len() == in_match().count()
        });
        hub.submit_all(&frame, 2);
        wait_for("every lane to see the second frame", || {
            hub.state().lanes.values().all(|l| l.seen_ms == 2)
        });
        let s = hub.state();
        assert!(s.lanes.values().all(|l| l.reads == 1 && l.skipped == 1));
        // The reading is still the first frame's: the second was only seen.
        assert!(s.lanes.values().all(|l| l.t_ms == 1));
        hub.restart(None);
        assert!(hub.state().lanes.is_empty());
        assert_eq!(hub.epoch().generation.0, 1);
        assert_eq!(hub.epoch().cause, Cause::Restart);
    }

    #[test]
    fn a_region_left_out_is_never_cut_or_read() {
        let make: MakeOcr = Arc::new(|| Arc::new(NoOcr) as Arc<dyn TextReader>);
        let hub = Hub::start(make, None).expect("start");
        // The round alone: it's a match, and nothing says which part of it.
        let frame = with_round();
        let read = || hub.state().lanes.into_keys().collect::<Vec<_>>();
        hub.set_lanes(Lanes {
            extras: false,
            shop: false,
        });
        assert_eq!(hub.submit(&frame, 1_000), Scene::Unsure);
        wait_for("those not left out", || {
            read() == [Region::Stage, Region::Level, Region::Players]
        });
        hub.set_lanes(Lanes::ALL);
        hub.submit(&frame, 2_000);
        wait_for("the rest", || read().len() == 8);
        let state = hub.state();
        for region in [Region::Timer, Region::Xp, Region::Gold, Region::Shop] {
            // Had it been read before, the same picture wouldn't be now.
            assert_eq!(state.lanes[&region].t_ms, 2_000, "{}", region.name());
        }
    }

    #[test]
    fn a_shop_read_elsewhere_counts_only_while_the_gate_shows_one() {
        let make: MakeOcr = Arc::new(|| Arc::new(NoOcr) as Arc<dyn TextReader>);
        let hub = Hub::start(make, None).expect("start");
        let cards = || {
            let slot = ShopSlot {
                name: Some("Jinx".into()),
                unread: false,
                changed: false,
            };
            Some(vec![slot; 5])
        };
        hub.shop(cards(), 1, 0.5);
        assert!(hub.state().shop.value.is_none(), "no frame has shown one");
        lock(&hub.shared.live).shop_open = true;
        hub.shop(cards(), 2, 0.5);
        let state = hub.state();
        assert_eq!(state.shop.now().map(Vec::len), Some(5));
        assert_eq!(state.lanes[&Region::Shop].reads, 1);
        hub.shop(cards(), 3, 0.5);
        let state = hub.state();
        let lane = &state.lanes[&Region::Shop];
        assert_eq!((lane.reads, lane.skipped), (1, 1), "a still shop");
        assert_eq!(state.shop.confirmed_ms, 3);
        // The gate closes it at 4: a read of an older frame that lands after is dropped.
        hub.submit(&frame(60), 4);
        hub.shop(cards(), 3, 0.5);
        assert!(hub.state().shop.now().is_none());
        hub.restart(None);
        hub.shop(cards(), 5, 0.5);
        assert!(
            hub.state().shop.value.is_none(),
            "a new run has shown none yet"
        );
    }

    #[test]
    fn a_card_bought_from_a_shop_that_stood_still_names_its_unit() {
        let (hub, _) = fake_hub(None);
        lock(&hub.shared.live).shop_open = true;
        let shop = |names: [&str; 5], t_ms| {
            let card = |name: &str| ShopSlot {
                name: (!name.is_empty()).then(|| name.into()),
                unread: false,
                changed: false,
            };
            hub.shop(Some(names.map(card).into()), t_ms, 0.5);
        };
        let boards = |units: &[BoardUnit], from: u64, to: u64| {
            for t_ms in (from..=to).step_by(100) {
                let board = BoardRead {
                    t_ms,
                    units: units.to_vec(),
                    ..BoardRead::default()
                };
                let board = Reading::Board {
                    board: Some(board),
                    phase: Phase::Planning,
                    round: RoundKind::Unknown,
                };
                lock(&hub.shared.live).state.apply(board, t_ms);
            }
        };
        boards(&[], 1_000, 1_000);
        // The last card but one of a shop, looked at all along and never changing.
        for t_ms in (1_000..3_000).step_by(50) {
            shop(["", "", "", "Jinx", "Ashe"], t_ms);
        }
        boards(&[], 1_100, 3_000);
        shop(["", "", "", "", "Ashe"], 3_000);
        let bought = BoardUnit {
            look: Some(Look {
                sign: Sign::along(0),
                near: Sight::shared().toward(None),
                says: Says::Stranger,
            }),
            ..unit(Spot::Bench(0), 1)
        };
        boards(&[bought], 3_100, 5_000);
        let board = hub.state().board.value.expect("a board");
        assert_eq!(board.units[0].unit_id.as_deref(), Some("DA_Jinx19"));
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
        let root = TempDir::new();
        let gate = Arc::new(Gate::default());
        let ocr_gate = gate.clone();
        let make: MakeOcr =
            Arc::new(move || Arc::new(GatedOcr(ocr_gate.clone())) as Arc<dyn TextReader>);
        let collector = Arc::new(Collector::new(root.to_path_buf()));
        let hub = Hub::start(make, Some(collector.clone())).expect("start");
        hub.restart(Some(GameProcess { pid: 1, t_ms: 0 }));
        let old_game = collector.game().expect("a game");
        let frame = with_round();
        hub.submit_all(&frame, 1_000);
        // The stage lane is mid-read of the old run's cut when the capture restarts.
        wait_for("the stage lane to start reading", || {
            lock(&gate.waiting).iter().any(|n| n == "buddy-lane-stage")
        });
        hub.restart(Some(GameProcess { pid: 2, t_ms: 0 }));
        let new_game = collector.game().expect("a game");
        *lock(&gate.open) = true;
        gate.opened.notify_all();
        hub.submit_all(&frame, 2_000);
        wait_for("the stage lane to read the new run", || {
            hub.state()
                .lanes
                .get(&Region::Stage)
                .is_some_and(|l| l.t_ms == 2_000)
        });
        let s = hub.state();
        // Only the new run's read counts, and only it was kept.
        assert_eq!(s.lanes[&Region::Stage].reads, 1);
        assert!(s.stage.now().is_some());
        collector.flush();
        let stage = |game: &str, t: u64| root.join(game).join("stage").join(format!("{t}.json"));
        assert!(!stage(&old_game, 1_000).exists());
        assert!(!stage(&new_game, 1_000).exists());
        assert!(stage(&new_game, 2_000).exists());
        drop(hub);
    }

    #[test]
    fn a_read_still_running_when_its_region_closes_is_dropped() {
        let gate = Arc::new(Gate::default());
        let ocr_gate = gate.clone();
        let make: MakeOcr =
            Arc::new(move || Arc::new(GatedOcr(ocr_gate.clone())) as Arc<dyn TextReader>);
        let hub = Hub::start(make, None).expect("start");
        let label = with_round();
        hub.submit_all(&label, 1_000);
        wait_for("the stage lane to start reading", || {
            lock(&gate.waiting).iter().any(|n| n == "buddy-lane-stage")
        });
        // A plain grey frame is no match: every region but the loading screen closes.
        hub.submit(&frame(60), 2_000);
        *lock(&gate.open) = true;
        gate.opened.notify_all();
        hub.submit_all(&label, 3_000);
        wait_for("the stage lane to read it again", || {
            let s = hub.state();
            s.lanes.get(&Region::Stage).is_some_and(|l| l.t_ms == 3_000)
        });
        let s = hub.state();
        assert_eq!(
            s.lanes[&Region::Stage].reads,
            1,
            "only the read since counts"
        );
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
                    dragging: false,
                    in_hand: None,
                    units: Vec::new(),
                    instruments: None,
                }),
                phase: crate::pipelines::board::Phase::Planning,
                round: crate::pipelines::board::RoundKind::Unknown,
            },
            Region::Gold => Reading::Gold {
                gold: Some(7.into()),
            },
            Region::Stage => Reading::Stage { stage: None },
            Region::Timer => Reading::Timer { timer: None },
            Region::Level => Reading::Level { level: None },
            Region::Xp => Reading::Xp { xp: None },
            Region::Streak => Reading::Streak { streak: None },
            Region::Shop => Reading::Shop { shop: None },
            Region::Traits => Reading::Traits { traits: None },
            Region::Augments => Reading::Augments { augments: None },
            Region::Loading => Reading::Loading { loading: None },
            Region::TraitTip => Reading::TraitTip { portraits: None },
            Region::UnitTip => Reading::UnitTip { portraits: None },
            Region::UnitPanel => Reading::UnitPanel { unit: None },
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
        hub.submit_all(&frame(shade), t_ms);
        wait_for("every lane to read", || {
            let s = hub.state();
            in_match().all(|r| s.lanes.get(&r).is_some_and(|l| l.seen_ms == t_ms))
        });
    }

    #[test]
    fn a_region_the_gate_closes_is_out_of_sight_and_is_read_again_when_it_opens() {
        let (hub, _) = fake_hub(None);
        submit_and_wait(&hub, 60, 3_000);
        let reads = || hub.state().lanes[&Region::Gold].reads;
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
        let root = TempDir::new();
        let collector = Arc::new(Collector::new(root.to_path_buf()));
        let (hub, log) = fake_hub(Some(collector.clone()));
        hub.restart(Some(GameProcess { pid: 1, t_ms: 0 }));
        let base = collector.game().expect("a game");
        submit_and_wait(&hub, 10, 1_000);
        assert!(hub.state().board.value.is_some());
        lock(&log).clear();
        // Two lists at full HP after a hurt one: the second settles a new match.
        submit_and_wait(&hub, 60, 3_000);
        assert_eq!(hub.epoch().generation.0, 1);
        hub.submit_all(&frame(110), 4_000);
        wait_for("the new match", || hub.epoch().generation.0 == 2);
        let s = hub.state();
        assert_eq!(
            s.epoch.cause,
            Cause::NewMatch(NewMatch {
                since_ms: 1_000,
                at_ms: 4_000
            })
        );
        // The list that settled it is the new match's first reading; the old board is gone, though that
        // frame's own may be in already.
        assert!(s.players.iter().all(|p| p.now().is_some()));
        assert!(s.board.value.as_ref().is_none_or(|b| b.t_ms >= 4_000));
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
    }

    #[test]
    fn the_collector_sees_each_board_as_it_was_named() {
        let root = TempDir::new();
        let collector = Arc::new(Collector::new(root.to_path_buf()));
        let (hub, _) = fake_hub_reading(Some(collector.clone()), |region, t_ms| {
            let mut reading = fake_reading(region, t_ms.min(2_000));
            if let Reading::Board { board: Some(b), .. } = &mut reading {
                b.t_ms = t_ms;
                b.units = vec![unit(Spot::Bench(1), 1)];
                b.dragging = t_ms >= 2_000;
            }
            reading
        });
        hub.restart(Some(GameProcess { pid: 1, t_ms: 0 }));
        submit_and_wait(&hub, 10, 1_900);
        assert!(collector.bursts_taken().is_empty());
        // It's picked up.
        submit_and_wait(&hub, 60, 2_000);
        let held = Burst {
            t_ms: 2_000,
            why: Why::Held,
        };
        wait_for("the burst", || collector.bursts_taken() == [held]);
        drop(hub);
    }

    #[test]
    fn the_collector_hears_of_the_fight_a_board_is_back_from() {
        let root = TempDir::new();
        let collector = Arc::new(Collector::new(root.to_path_buf()));
        let (hub, _) = fake_hub_reading(Some(collector.clone()), |region, t_ms| {
            let mut reading = fake_reading(region, 0);
            if let Reading::Board { board: Some(b), .. } = &mut reading {
                b.t_ms = t_ms;
            }
            reading
        });
        hub.restart(Some(GameProcess { pid: 1, t_ms: 0 }));
        submit_and_wait(&hub, 10, 1_000);
        let fight = Verdict {
            scene: Scene::Fight,
            board: false,
        };
        hub.shared.judged(fight, Lanes::ALL, 20_000);
        submit_and_wait(&hub, 60, 31_000);
        let back = Burst {
            t_ms: 31_000,
            why: Why::Back,
        };
        wait_for("the burst", || collector.bursts_taken() == [back]);
    }

    #[test]
    fn a_value_in_doubt_is_read_again_though_the_cut_is_unchanged() {
        let (hub, _) = fake_hub_reading(None, |region, t_ms| match region {
            Region::Level => {
                let level = if t_ms < 2_000 { 4 } else { 7 };
                Reading::Level {
                    level: Some(level.into()),
                }
            }
            _ => fake_reading(region, 0),
        });
        let level = || {
            let s = hub.state();
            let lane = &s.lanes[&Region::Level];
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
        assert_eq!(hub.state().level.sight, Visibility::Doubted);
        // The next frame is too soon to say more of it.
        submit_and_wait(&hub, 60, 2_033);
        assert_eq!(level().2, 2);
        assert_eq!(hub.state().level.sight, Visibility::Doubted);
        // The same picture is read again soon after, not in REREAD_AFTER_MS, and settles it.
        submit_and_wait(&hub, 60, 2_100);
        assert_eq!(level(), (Some(7), 2_100, 3, 2));
        // Settled, the lane skips again.
        submit_and_wait(&hub, 60, 2_200);
        assert_eq!(level(), (Some(7), 2_200, 3, 3));
    }

    #[test]
    fn a_lane_that_panics_recovers_then_stops_and_says_why() {
        let (hub, _) = fake_hub(None);
        submit_and_wait(&hub, 10, 1_000);
        // One bad cut: the lane says so, makes its pipeline anew and reads the next.
        submit_and_wait(&hub, 20, 1_013);
        let gold = || hub.state().lanes[&Region::Gold].clone();
        assert_eq!(gold().panics, 1);
        assert_eq!(hub.state().gold.sight, Visibility::Unreadable);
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
        hub.submit_all(&frame(200), 6_000);
        wait_for("the lane to take it", || {
            hub.shared.slot(Region::Gold).is_idle()
        });
        assert_eq!(gold().reads, 2);
        // A capture restart gives it another chance.
        hub.restart(None);
        submit_and_wait(&hub, 210, 7_000);
        assert_eq!((gold().reads, gold().error), (1, None));
    }

    #[test]
    fn a_panic_is_noted_while_its_run_lasts() {
        let (hub, _) = fake_hub(None);
        let fail = |generation| {
            let why = "a broken cut".to_owned();
            hub.shared
                .failed(Generation(generation), Region::Gold, 1_000, why);
        };
        let panics = || hub.state().lanes.get(&Region::Gold).map(|lane| lane.panics);
        lock(&hub.shared.live).close(Region::Gold, 2_000);
        fail(0);
        assert_eq!(panics(), Some(1), "its region went out of sight meanwhile");
        assert_eq!(hub.state().gold.sight, Visibility::Hidden);
        let m = NewMatch {
            since_ms: 0,
            at_ms: 3_000,
        };
        lock(&hub.shared.live).state.new_match(m);
        fail(0);
        assert_eq!(panics(), Some(2), "a new match began meanwhile");
        hub.restart(None);
        fail(1);
        assert_eq!(panics(), None);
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
