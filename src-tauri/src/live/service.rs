//! The capture service.
//!
//! Two threads:
//! - the **supervisor** polls for the game window, starts and stops capture, and passes frames
//!   on, all through `buddy_capture` (docs/compliance.md);
//! - the **shop worker** owns the [`ShopReader`]: it reads the shop on every frame and hands
//!   each read to the [`ShopSink`] (the planner, which turns it into shop marks), and to the
//!   game-state reader.
//!
//! This is the app's only capture. It copies the shop's rows of each frame
//! (`buddy_vision::shop::rows`), and after them shows the game-state reader
//! ([`ScreenReader`]) the whole frame in place, as often as that wants one. While that sees no match,
//! no shop is copied or read at all.
//!
//! Each run of capture has its own generation, and every frame carries its run's generation and
//! game process ([`Run`]). Ending or restarting a run moves the generation on before anything
//! else learns of the change, waiting out a read already handing its result to the sink; the
//! worker drops every frame and read of an older run. So a slow read of the last game never
//! reaches the planner tagged as the next one, and the reader starts afresh on every restart.
//!
//! Neither thread panics the app: failures land in the status's `last_error`.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant, SystemTime};

use buddy_capture::{
    CaptureConfig, CaptureError, CaptureHandle, CapturedFrame, GameWindow, RowPicker,
    find_game_window, find_game_window_again, start_capture,
};
use buddy_vision::layout::SHOP_SLOTS;
use buddy_vision::shop::{ShopRead, ShopReader};
use crossbeam_channel::{Receiver, Sender, TrySendError, select};

use crate::live::gamestate::ScreenReader;
use crate::locks::lock;
use crate::status::Shared;

/// Where the shop worker sends its reads.
pub trait ShopSink: Send + 'static {
    /// Slots whose old marks must come down before the new names are read, in a frame
    /// captured at `captured_at`.
    fn changed(&mut self, changed: [bool; SHOP_SLOTS], t_ms: u64, captured_at: SystemTime);
    /// One read of a frame, and where it came from.
    fn read(&mut self, read: &ShopRead, frame: FrameInfo);
    /// Whether the cards' trait lines are of use now.
    fn wants_traits(&self) -> bool;
    /// Capture stopped or restarted: the next read starts a new run of frames.
    fn restart(&mut self);
}

/// One run of capture: a capture session of one game window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Run {
    /// Goes up by one for every run; a frame of an older run is never read.
    pub generation: u64,
    /// The game process the run captures.
    pub pid: u32,
}

/// Where a read's frame came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FrameInfo {
    pub run: Run,
    /// When the frame was captured, Unix ms.
    pub t_ms: u64,
    /// The same, whole.
    pub captured_at: SystemTime,
    /// The client area's width and height.
    pub size: (u32, u32),
    /// A newer frame was already waiting when this read finished.
    pub superseded: bool,
}

/// The current run's generation, shared by the supervisor and the worker. The worker holds it
/// while it hands a read to the sink, so moving it on ([`Gate::advance`]) waits for that read
/// to land, and every read after it sees the new generation.
#[derive(Default)]
struct Gate(Mutex<u64>);

impl Gate {
    /// Starts a new generation (no frame of the old one is read after this returns), and
    /// returns it.
    fn advance(&self) -> u64 {
        let mut g = lock(&self.0);
        *g += 1;
        *g
    }

    /// Runs `f` if `generation` is still the current one, holding it current meanwhile.
    fn if_current(&self, generation: u64, f: impl FnOnce()) -> bool {
        let g = lock(&self.0);
        if *g != generation {
            return false;
        }
        f();
        drop(g);
        true
    }

    fn current(&self) -> u64 {
        *lock(&self.0)
    }
}

/// A frame and the run it belongs to.
struct Tagged {
    frame: CapturedFrame,
    run: Run,
}

/// How often to look for the game while it isn't being captured.
const IDLE_POLL: Duration = Duration::from_secs(2);
/// How often to refresh the window (position, focus, still open) while capturing.
const CAPTURE_POLL: Duration = Duration::from_secs(1);
/// After capture fails to start, wait this long before trying again.
const START_RETRY: Duration = Duration::from_secs(10);

/// What a Mac's player has to do for the shop marks, when they haven't yet.
const NOT_ALLOWED: &str = "Shop highlights are off. Allow TFT Buddy in System Settings › Privacy & \
    Security › Screen Recording, then open it again.";

enum Control {
    SettingsChanged,
    Shutdown,
}

enum WorkerMsg {
    /// A frame is waiting in the [`FrameSlot`].
    Frame,
    /// Capture stopped: the game window closed or the capture ended.
    CaptureEnded,
    Shutdown,
}

/// The newest frame waiting for the worker. A newer one replaces it: a frame that waits behind
/// another is already stale, so the worker always gets the newest and never works through a
/// backlog.
#[derive(Default)]
struct FrameSlot(Mutex<Option<Tagged>>);

impl FrameSlot {
    fn lock(&self) -> MutexGuard<'_, Option<Tagged>> {
        lock(&self.0)
    }
}

/// Handle to the running service, kept in Tauri's state.
pub struct Service {
    control: Sender<Control>,
    done: Mutex<Option<Receiver<()>>>,
}

impl Service {
    /// `reader` sees the same frames, if it could be started.
    pub fn start(
        shared: Arc<Shared>,
        sink: impl ShopSink,
        reader: Option<Arc<ScreenReader>>,
    ) -> std::io::Result<Self> {
        let (control_tx, control_rx) = crossbeam_channel::unbounded();
        // One wake-up waiting is enough: the slot holds the frame.
        let (worker_tx, worker_rx) = crossbeam_channel::bounded(1);
        let (done_tx, done_rx) = crossbeam_channel::bounded(1);
        let slot = Arc::new(FrameSlot::default());
        let gate = Arc::new(Gate::default());
        let rows = RowPicker::new(buddy_vision::shop::rows);

        let worker = {
            let shared = shared.clone();
            let slot = slot.clone();
            let gate = gate.clone();
            let reader = reader.clone();
            std::thread::Builder::new()
                .name("buddy-shop".into())
                .spawn(move || worker_main(worker_rx, slot, gate, shared, sink, reader))?
        };
        std::thread::Builder::new()
            .name("buddy-capture".into())
            .spawn(move || {
                let screen = reader.clone();
                Supervisor::new(shared, worker_tx, slot, gate, rows, reader).run(control_rx);
                if worker.join().is_err() {
                    log::error!("the shop thread panicked");
                }
                if let Some(screen) = screen {
                    screen.flush();
                }
                let _ = done_tx.send(());
            })?;
        Ok(Self {
            control: control_tx,
            done: Mutex::new(Some(done_rx)),
        })
    }

    /// Picks up changed settings now rather than at the next poll.
    pub fn settings_changed(&self) {
        let _ = self.control.send(Control::SettingsChanged);
    }

    /// Stops capture, waiting up to `timeout` for it to finish.
    pub fn shutdown(&self, timeout: Duration) {
        let _ = self.control.send(Control::Shutdown);
        let done = lock(&self.done).take();
        if let Some(done) = done
            && done.recv_timeout(timeout).is_err()
        {
            log::warn!("capture service didn't stop within {timeout:?}");
        }
    }
}

struct ActiveCapture {
    handle: CaptureHandle,
    hwnd: isize,
    /// The game process and this capture's generation: a new process is a new match, never
    /// the same one in a new window.
    run: Run,
    fps: f64,
}

struct Supervisor {
    shared: Arc<Shared>,
    worker: Sender<WorkerMsg>,
    slot: Arc<FrameSlot>,
    gate: Arc<Gate>,
    rows: RowPicker,
    reader: Option<Arc<ScreenReader>>,
    capture: Option<ActiveCapture>,
    next_poll: Instant,
    retry_at: Option<Instant>,
    /// The notice up is [`NOT_ALLOWED`].
    not_allowed: bool,
}

enum Event {
    Frame(Option<CapturedFrame>),
    Control(Control),
    Tick,
}

impl Supervisor {
    fn new(
        shared: Arc<Shared>,
        worker: Sender<WorkerMsg>,
        slot: Arc<FrameSlot>,
        gate: Arc<Gate>,
        rows: RowPicker,
        reader: Option<Arc<ScreenReader>>,
    ) -> Self {
        Self {
            shared,
            worker,
            slot,
            gate,
            rows,
            reader,
            capture: None,
            next_poll: Instant::now(),
            retry_at: None,
            not_allowed: false,
        }
    }

    fn run(mut self, control: Receiver<Control>) {
        log::info!("capture service started");
        loop {
            let wait = self.next_poll.saturating_duration_since(Instant::now());
            let event = match &self.capture {
                Some(active) => select! {
                    recv(active.handle.frames()) -> frame => Event::Frame(frame.ok()),
                    recv(control) -> msg => Event::Control(msg.unwrap_or(Control::Shutdown)),
                    default(wait) => Event::Tick,
                },
                None => select! {
                    recv(control) -> msg => Event::Control(msg.unwrap_or(Control::Shutdown)),
                    default(wait) => Event::Tick,
                },
            };
            match event {
                Event::Frame(Some(frame)) => self.forward(frame),
                Event::Frame(None) => {
                    // The capture's frame channel closed: treat it as the window going away.
                    self.end_capture("capture stopped delivering frames");
                    self.next_poll = Instant::now();
                }
                Event::Control(Control::SettingsChanged) => {
                    self.retry_at = None;
                    self.next_poll = Instant::now();
                }
                Event::Control(Control::Shutdown) => break,
                Event::Tick => {}
            }
            if Instant::now() >= self.next_poll {
                self.poll();
                let interval = if self.capture.is_some() {
                    CAPTURE_POLL
                } else {
                    IDLE_POLL
                };
                self.next_poll = Instant::now() + interval;
            }
        }
        if self.capture.is_some() {
            self.end_capture("shutting down");
        }
        self.shared.set_capturing(false);
        let _ = self.worker.send(WorkerMsg::Shutdown);
        log::info!("capture service stopped");
    }

    /// Puts the frame in the slot, tagged with its run, dropping an older one the worker
    /// hasn't taken.
    fn forward(&self, frame: CapturedFrame) {
        let Some(active) = &self.capture else { return };
        let tagged = Tagged {
            frame,
            run: active.run,
        };
        if self.slot.lock().replace(tagged).is_some() {
            buddy_perf::count("shop.overtaken", "");
        }
        match self.worker.try_send(WorkerMsg::Frame) {
            // Full: a wake-up is already waiting, and it will find this frame.
            Ok(()) | Err(TrySendError::Full(_)) => {}
            Err(TrySendError::Disconnected(_)) => {
                self.shared.error("the shop thread stopped");
            }
        }
    }

    fn poll(&mut self) {
        let _span = buddy_perf::span("shop.poll");
        let window = {
            let _span = buddy_perf::span("find_window");
            match self.shared.window() {
                Some(last) => find_game_window_again(&last),
                None => find_game_window(),
            }
        };
        let settings = self.shared.settings();

        enum Action {
            Keep,
            End(&'static str),
            Restart,
        }
        let action = match (&self.capture, &window) {
            (None, _) => Action::Keep,
            (Some(_), None) => Action::End("game window closed"),
            (Some(a), Some(_)) if a.handle.is_finished() => Action::End("capture ended"),
            (Some(a), Some(w)) if w.pid != a.run.pid => Action::End("a new game started"),
            (Some(a), Some(w)) if w.hwnd != a.hwnd || fps_changed(a.fps, settings.shop_fps) => {
                Action::Restart
            }
            (Some(_), Some(_)) => Action::Keep,
        };
        // The run ends before the window is published: whatever learns of a new game from it
        // finds the last game's reads already stopped.
        match action {
            Action::Keep => {}
            Action::End(why) => self.end_capture(why),
            Action::Restart => {
                // Same game with a new window handle or rate: restart capture, keep the match.
                log::info!("restarting capture at {} fps", settings.shop_fps);
                self.end_capture("restarting capture");
            }
        }
        self.shared.set_window(window.clone());

        // Capture runs with the marks off too; the marks feed checks `shop_marks` itself.
        if self.capture.is_none()
            && let Some(window) = &window
            && self.retry_at.is_none_or(|at| Instant::now() >= at)
        {
            self.begin_capture(window, settings.shop_fps, settings.frame_interval());
        }
        self.shared.set_capturing(self.capture.is_some());
        if let Some(reader) = &self.reader {
            let seen = window.filter(|w| self.capture.is_some() && !w.minimized);
            reader.watch(seen, settings.read_extras);
        }
    }

    fn begin_capture(&mut self, window: &GameWindow, fps: f64, interval: Duration) {
        let config = CaptureConfig {
            name: "shop",
            min_interval: interval,
            rows: self.rows.clone(),
            watcher: self.reader.clone().map(|r| r as _),
        };
        match start_capture(window, config) {
            Ok(handle) => {
                let run = Run {
                    generation: self.gate.advance(),
                    pid: window.pid,
                };
                log::info!(
                    "capturing TFT (pid {}, {}x{}) at {fps} fps, run {}",
                    window.pid,
                    window.client.width,
                    window.client.height,
                    run.generation
                );
                if std::mem::take(&mut self.not_allowed) {
                    self.shared.set_notice(None);
                }
                self.retry_at = None;
                self.capture = Some(ActiveCapture {
                    handle,
                    hwnd: window.hwnd,
                    run,
                    fps,
                });
            }
            Err(e) => {
                if matches!(e, CaptureError::NotAllowed) {
                    self.not_allowed = true;
                    self.shared.set_notice(Some(NOT_ALLOWED.into()));
                }
                self.shared.error(format!("couldn't capture the game: {e}"));
                self.retry_at = Some(Instant::now() + START_RETRY);
            }
        }
    }

    /// Ends the run: no frame of it is read after this, and the worker starts the next afresh.
    fn end_capture(&mut self, why: &str) {
        if let Some(active) = self.capture.take() {
            log::info!("{why}; capture stopped");
            active.handle.stop();
        }
        // Waits for a read of this run that is landing in the sink now; drops the rest.
        self.gate.advance();
        self.shared.set_capturing(false);
        // A frame of the run that ended is no use to the next.
        self.slot.lock().take();
        // Blocking: the worker must see this to start the next run afresh.
        let _ = self.worker.send(WorkerMsg::CaptureEnded);
    }
}

fn fps_changed(running: f64, wanted: f64) -> bool {
    (running - wanted).abs() > 1e-6
}

fn worker_main(
    rx: Receiver<WorkerMsg>,
    slot: Arc<FrameSlot>,
    gate: Arc<Gate>,
    shared: Arc<Shared>,
    sink: impl ShopSink,
    screen: Option<Arc<ScreenReader>>,
) {
    let Some(reader) = build_reader(&shared) else {
        // Without OCR there is nothing to read; drop frames so capture never blocks.
        for msg in rx {
            match msg {
                WorkerMsg::Frame => drop(slot.lock().take()),
                WorkerMsg::CaptureEnded => {}
                WorkerMsg::Shutdown => break,
            }
        }
        return;
    };
    let sink = Guarded {
        sink,
        shared: shared.clone(),
        warned: false,
    };
    let mut worker = Worker {
        slot,
        gate,
        shared,
        reader,
        sink,
        screen,
        turnover: Turnover::default(),
        warned_panic: false,
    };
    for msg in rx {
        // A read that failed, or capture ending, starts the next run afresh.
        let restart = match msg {
            WorkerMsg::Frame => !worker.read_frame(),
            WorkerMsg::CaptureEnded => true,
            WorkerMsg::Shutdown => break,
        };
        if restart {
            worker.reader.reset();
            worker.turnover = Turnover::default();
            worker.sink.call("restart", |sink| sink.restart());
        }
    }
}

/// The sink is the planner's code: a panic there mustn't stop the reads either.
struct Guarded<S> {
    sink: S,
    shared: Arc<Shared>,
    /// A panic there was reported: once is enough.
    warned: bool,
}

impl<S: ShopSink> Guarded<S> {
    fn call(&mut self, what: &str, f: impl FnOnce(&mut S)) {
        let called = catch_unwind(AssertUnwindSafe(|| f(&mut self.sink)));
        if called.is_err() && !self.warned {
            self.shared
                .error(format!("the shop marks panicked ({what})"));
            self.warned = true;
        }
    }
}

struct Worker<S> {
    slot: Arc<FrameSlot>,
    gate: Arc<Gate>,
    shared: Arc<Shared>,
    reader: ShopReader,
    sink: Guarded<S>,
    screen: Option<Arc<ScreenReader>>,
    turnover: Turnover,
    /// A panic of the reader's was reported: once is enough.
    warned_panic: bool,
}

impl<S: ShopSink> Worker<S> {
    /// Reads the frame waiting in the slot, if it's still wanted, and hands the read to the sink.
    /// False when the read failed.
    fn read_frame(&mut self) -> bool {
        let Some(Tagged { frame, run }) = self.slot.lock().take() else {
            return true;
        };
        if run.generation != self.gate.current() {
            // A frame of a run that has ended.
            return true;
        }
        let (t_ms, captured_at) = (frame.t_ms(), frame.captured_at);
        let _span = buddy_perf::span("shop");
        if let Ok(waited) = frame.captured_at.elapsed() {
            buddy_perf::took("shop.wait", "", waited);
        }
        let read = catch_unwind(AssertUnwindSafe(|| {
            let _span = buddy_perf::span("shop.read").size(frame.image.dimensions());
            self.reader.read_band_at(
                &frame.image,
                frame.top,
                frame.full_height,
                Instant::now(),
                |changed| {
                    self.gate.if_current(run.generation, || {
                        self.sink
                            .call("change", |sink| sink.changed(changed, t_ms, captured_at));
                    });
                },
            )
        }));
        match read {
            Ok(Ok(read)) => {
                self.shared.frame_read(read.ms);
                self.turnover.log(&read, captured_at);
                // Only while the run is current: a read that outlived it is dropped.
                self.gate.if_current(run.generation, || {
                    let info = FrameInfo {
                        run,
                        t_ms,
                        captured_at,
                        size: (frame.image.width(), frame.full_height),
                        superseded: self.slot.lock().is_some(),
                    };
                    self.sink.call("read", |sink| sink.read(&read, info));
                    if let Some(screen) = &self.screen {
                        // A fault of its own mustn't stop the marks.
                        let taken = catch_unwind(AssertUnwindSafe(|| screen.shop(&read, t_ms)));
                        if taken.is_err() {
                            log::warn!("the game-state reader panicked on a shop");
                        }
                    }
                });
                let mut traits = true;
                self.sink.call("traits", |s| traits = s.wants_traits());
                self.reader.set_traits(traits);
                true
            }
            Ok(Err(e)) => {
                self.shared.error(format!("couldn't read the shop: {e}"));
                false
            }
            Err(_) => {
                if !self.warned_panic {
                    self.shared
                        .error(format!("the shop reader panicked on frame {}", frame.seq));
                    self.warned_panic = true;
                }
                false
            }
        }
    }
}

/// Times how long after a change in the shop its names are out, for the performance log.
#[derive(Default)]
struct Turnover {
    names: [String; SHOP_SLOTS],
    turning: Option<Turning>,
}

/// Cards changing, until they've been still for [`Turnover::STILL`] reads.
struct Turning {
    /// The first frame of it was captured then.
    began: SystemTime,
    cards: [bool; SHOP_SLOTS],
    /// When the last name to change was out.
    named: Option<SystemTime>,
    still: u32,
}

impl Turnover {
    const STILL: u32 = 3;

    fn log(&mut self, read: &ShopRead, captured_at: SystemTime) {
        if !buddy_perf::on() {
            *self = Self::default();
            return;
        }
        if let Some((cards, took)) = self.see(read, captured_at, SystemTime::now()) {
            // A roll changes them all, and a card bought only its own.
            let tag = if cards > 1 { "roll" } else { "card" };
            buddy_perf::took("shop.change_to_names", tag, took);
        }
    }

    /// Takes in a read that was done at `now`. How many cards changed, and how long it took to name
    /// them, once that's over.
    fn see(
        &mut self,
        read: &ShopRead,
        captured_at: SystemTime,
        now: SystemTime,
    ) -> Option<(usize, Duration)> {
        if !read.visible {
            self.turning = None;
            self.names = Default::default();
            return None;
        }
        let changed = read.cards.each_ref().map(|c| c.changed);
        if changed.contains(&true) {
            let turning = self.turning.get_or_insert(Turning {
                began: captured_at,
                cards: changed,
                named: None,
                still: 0,
            });
            turning.still = 0;
            for (all, new) in turning.cards.iter_mut().zip(changed) {
                *all |= new;
            }
        }
        let mut new_names = false;
        for (name, card) in self.names.iter_mut().zip(&read.cards) {
            if *name != card.name {
                name.clone_from(&card.name);
                new_names = true;
            }
        }
        let turning = self.turning.as_mut()?;
        if new_names {
            turning.named = Some(now);
        }
        if !changed.contains(&true) {
            turning.still += 1;
        }
        if turning.still < Self::STILL {
            return None;
        }
        let over = self.turning.take()?;
        let cards = over.cards.iter().filter(|c| **c).count();
        Some((cards, between(over.began, over.named?)))
    }
}

/// Nothing when the system's clock was set back between them.
fn between(from: SystemTime, to: SystemTime) -> Duration {
    to.duration_since(from).unwrap_or_default()
}

/// The shop reader with the OS's English OCR, or `None` (with a notice) without one.
fn build_reader(shared: &Shared) -> Option<ShopReader> {
    #[cfg(any(windows, target_os = "macos"))]
    match buddy_vision::ocr::OsOcr::new() {
        Ok(ocr) => {
            #[cfg(target_os = "macos")]
            warm(&ocr);
            Some(ShopReader::new(Box::new(ocr)))
        }
        Err(e) => {
            shared.set_notice(Some(format!(
                "Shop highlights are off. They need Windows’ English text recognition ({e})."
            )));
            None
        }
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        let _ = shared;
        Some(ShopReader::new(Box::new(buddy_vision::ocr::NoOcr)))
    }
}

/// Gets a Mac's text recognition ready while there's no game yet, so the first shop doesn't wait.
#[cfg(target_os = "macos")]
fn warm(ocr: &buddy_vision::ocr::OsOcr) {
    let started = Instant::now();
    match ocr.warm() {
        Ok(()) => log::info!("text recognition ready in {:.1?}", started.elapsed()),
        Err(e) => log::warn!("couldn't get text recognition ready: {e}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};

    /// Moving the generation on waits for a read landing in the sink, and none of the old run
    /// lands after.
    #[test]
    fn advancing_waits_for_a_read_landing_and_stops_the_rest() {
        let gate = Arc::new(Gate::default());
        let run = gate.advance();
        let landed = Arc::new(AtomicBool::new(false));
        let (entered_tx, entered_rx) = crossbeam_channel::bounded(1);
        let reader = {
            let (gate, landed) = (gate.clone(), landed.clone());
            std::thread::spawn(move || {
                gate.if_current(run, || {
                    entered_tx.send(()).unwrap();
                    std::thread::sleep(Duration::from_millis(100));
                    landed.store(true, Ordering::SeqCst);
                })
            })
        };
        entered_rx.recv().unwrap();
        gate.advance();
        assert!(landed.load(Ordering::SeqCst), "advance waited for it");
        assert!(reader.join().unwrap());
        assert!(!gate.if_current(run, || panic!("a read of an ended run landed")));
    }

    #[derive(Clone, Default)]
    struct Sink(Arc<Mutex<Vec<FrameInfo>>>);

    impl ShopSink for Sink {
        fn changed(&mut self, _: [bool; SHOP_SLOTS], _: u64, _: SystemTime) {}
        fn read(&mut self, _: &ShopRead, frame: FrameInfo) {
            lock(&self.0).push(frame);
        }
        fn wants_traits(&self) -> bool {
            true
        }
        fn restart(&mut self) {}
    }

    fn tagged(generation: u64, pid: u32) -> Tagged {
        Tagged {
            frame: CapturedFrame {
                seq: 1,
                captured_at: std::time::UNIX_EPOCH + Duration::from_millis(5),
                image: image::RgbaImage::new(64, 8).into(),
                top: 92,
                full_height: 100,
            },
            run: Run { generation, pid },
        }
    }

    /// A roll is timed from its first frame to its last new name, and a card that only lit up isn't.
    #[test]
    fn a_roll_is_timed_to_its_last_name() {
        let at = |ms| SystemTime::UNIX_EPOCH + Duration::from_millis(ms);
        let shop = |names: [&str; SHOP_SLOTS], changed: [bool; SHOP_SLOTS]| ShopRead {
            visible: true,
            cards: std::array::from_fn(|i| buddy_vision::shop::CardRead {
                name: names[i].into(),
                changed: changed[i],
                ..Default::default()
            }),
            ..Default::default()
        };
        let (old, new) = (["Jinx"; SHOP_SLOTS], ["Lux"; SHOP_SLOTS]);
        let (all, none) = ([true; SHOP_SLOTS], [false; SHOP_SLOTS]);
        let mut half = new;
        half[4] = "";
        let mut turnover = Turnover::default();
        let mut see = |names, changed, ms| turnover.see(&shop(names, changed), at(ms), at(ms + 5));
        for (names, changed, ms) in [
            (old, none, 0),
            (old, all, 100),
            (half, all, 116),
            (new, none, 133),
            (new, none, 150),
        ] {
            assert_eq!(see(names, changed, ms), None, "at {ms}");
        }
        // Captured at 100, and the last name out 5 ms after 133.
        let took = Duration::from_millis(38);
        assert_eq!(see(new, none, 166), Some((SHOP_SLOTS, took)));
        assert_eq!(see(new, all, 200), None);
        for ms in [216, 233, 250] {
            assert_eq!(see(new, none, ms), None, "the same names");
        }
    }

    /// A frame of a run that has ended is never read; one of the current run reaches the sink
    /// with its own run, time and size.
    #[test]
    fn the_worker_reads_only_the_current_runs_frames() {
        let shared = Arc::new(Shared::new(
            crate::settings::Settings::default(),
            std::env::temp_dir().join("tft-buddy-service-test.json"),
        ));
        let (slot, gate, sink) = (
            Arc::new(FrameSlot::default()),
            Arc::new(Gate::default()),
            Sink::default(),
        );
        let (tx, rx) = crossbeam_channel::bounded(1);
        let worker = {
            let (slot, gate, sink) = (slot.clone(), gate.clone(), sink.clone());
            std::thread::spawn(move || worker_main(rx, slot, gate, shared, sink, None))
        };
        let old = gate.advance();
        let new = gate.advance();
        *slot.lock() = Some(tagged(old, 1));
        tx.send(WorkerMsg::Frame).unwrap();
        *slot.lock() = Some(tagged(new, 2));
        tx.send(WorkerMsg::Frame).unwrap();
        tx.send(WorkerMsg::Shutdown).unwrap();
        worker.join().unwrap();
        let reads = lock(&sink.0).clone();
        // The old frame may have been replaced in the slot before the worker took it; either
        // way only the new run's reaches the sink, once.
        assert_eq!(reads.len(), 1, "{reads:?}");
        assert_eq!(
            reads[0].run,
            Run {
                generation: new,
                pid: 2
            }
        );
        assert_eq!((reads[0].t_ms, reads[0].size), (5, (64, 100)));
    }
}
