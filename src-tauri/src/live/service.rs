//! The capture service: the app's only capture, and the shop read off it.
//!
//! Two threads:
//! - the **supervisor**, here, polls for the game window, starts and stops capture, and passes
//!   frames on, all through `buddy_capture` (docs/compliance.md);
//! - the [`shop_worker`] reads the shop on every frame.
//!
//! The capture copies the shop's rows of each frame (`buddy_vision::shop::rows`), and after them shows
//! the game-state reader ([`ScreenReader`]) the whole frame in place, as often as that wants one.
//! While that sees no match, no shop is copied or read at all.
//!
//! Neither thread panics the app: failures land in the status's `last_error`.

use std::sync::Arc;
use std::time::{Duration, Instant};

use buddy_capture::{
    CaptureConfig, CaptureError, CaptureHandle, CapturedFrame, GameWindow, RowPicker,
    find_game_window, find_game_window_again, start_capture,
};
use crossbeam_channel::{Receiver, RecvTimeoutError, Sender, TrySendError, never, select};

use crate::live::handoff::{Handoff, Run, Tagged};
use crate::live::screen_reader::ScreenReader;
use crate::live::shop_worker::{self, ShopSink, WorkerMsg};
use crate::settings::Settings;
use crate::status::Shared;

/// How often to look for the game while it isn't being captured.
const IDLE_POLL: Duration = Duration::from_secs(2);
/// How often to refresh the window (position, focus, still open) while capturing.
const CAPTURE_POLL: Duration = Duration::from_secs(1);
/// After a capture that failed to start, or ended without a frame, wait this long before the next.
const START_RETRY: Duration = Duration::from_secs(10);

/// What a Mac's player has to do for the shop marks, when they haven't yet.
const NOT_ALLOWED: &str = "Shop highlights are off. Allow TFT Buddy in System Settings › Privacy & \
    Security › Screen Recording, then open it again.";

/// Where the game is found and captured.
trait System {
    type Capture: Capture;

    /// The game's window now: the `last` one, while it's still the game's.
    fn window(&self, last: Option<&GameWindow>) -> Option<GameWindow>;
    fn capture(
        &self,
        window: &GameWindow,
        config: CaptureConfig,
    ) -> Result<Self::Capture, CaptureError>;
}

/// A capture under way, until it's dropped.
trait Capture {
    fn frames(&self) -> &Receiver<CapturedFrame>;
    fn is_finished(&self) -> bool;
}

/// The one the app runs on.
struct Os;

impl System for Os {
    type Capture = CaptureHandle;

    fn window(&self, last: Option<&GameWindow>) -> Option<GameWindow> {
        last.map_or_else(find_game_window, find_game_window_again)
    }

    fn capture(
        &self,
        window: &GameWindow,
        config: CaptureConfig,
    ) -> Result<CaptureHandle, CaptureError> {
        start_capture(window, config)
    }
}

impl Capture for CaptureHandle {
    fn frames(&self) -> &Receiver<CapturedFrame> {
        self.frames()
    }

    fn is_finished(&self) -> bool {
        self.is_finished()
    }
}

enum Control {
    SettingsChanged,
    Shutdown,
}

/// Handle to the running service, kept in Tauri's state.
pub struct Service {
    control: Sender<Control>,
    /// Disconnects once the service has stopped.
    stopped: Receiver<()>,
}

impl Service {
    /// `reader` sees the same frames, if it could be started.
    pub fn start(
        shared: Arc<Shared>,
        sink: impl ShopSink,
        reader: Option<Arc<ScreenReader>>,
    ) -> std::io::Result<Self> {
        let (control, control_rx) = crossbeam_channel::unbounded();
        // One wake-up waiting is enough: the handoff holds the frame.
        let (worker_tx, worker_rx) = crossbeam_channel::bounded(1);
        let (stopping, stopped) = crossbeam_channel::bounded(0);
        let handoff = Arc::new(Handoff::default());

        let worker = {
            let (shared, handoff, reader) = (shared.clone(), handoff.clone(), reader.clone());
            std::thread::Builder::new()
                .name("buddy-shop".into())
                .spawn(move || shop_worker::run(worker_rx, handoff, shared, sink, reader))?
        };
        let supervisor = Supervisor {
            system: Os,
            shared,
            worker: worker_tx,
            handoff,
            reader: reader.clone(),
            capture: None,
            next_poll: Instant::now(),
            tried: None,
            not_allowed: false,
        };
        std::thread::Builder::new()
            .name("buddy-capture".into())
            .spawn(move || {
                let _stopping = stopping;
                supervisor.run(control_rx);
                if worker.join().is_err() {
                    log::error!("the shop thread panicked");
                }
                if let Some(reader) = reader {
                    reader.flush();
                }
            })?;
        Ok(Self { control, stopped })
    }

    /// Picks up changed settings now rather than at the next poll.
    pub fn settings_changed(&self) {
        let _ = self.control.send(Control::SettingsChanged);
    }

    /// Stops capture, waiting up to `timeout` for it to finish.
    pub fn shutdown(&self, timeout: Duration) {
        let _ = self.control.send(Control::Shutdown);
        if self.stopped.recv_timeout(timeout) == Err(RecvTimeoutError::Timeout) {
            log::warn!("capture service didn't stop within {timeout:?}");
        }
    }
}

struct ActiveCapture<C> {
    capture: C,
    hwnd: isize,
    /// The game process and this capture's generation: a new process is a new match, never
    /// the same one in a new window.
    run: Run,
    fps: f64,
}

impl<C: Capture> ActiveCapture<C> {
    /// Why it can't go on with the game's window as it is now, if it can't.
    fn over(&self, window: Option<&GameWindow>, fps: f64) -> Option<&'static str> {
        let Some(window) = window else {
            return Some("game window closed");
        };
        if self.capture.is_finished() {
            Some("capture ended")
        } else if window.pid != self.run.pid {
            Some("a new game started")
        } else if window.hwnd != self.hwnd {
            Some("the game has a new window")
        } else if fps != self.fps {
            Some("the frame rate was changed")
        } else {
            None
        }
    }
}

/// The game window last captured, from the try until a frame of it came.
struct Tried {
    hwnd: isize,
    pid: u32,
    again_at: Instant,
}

impl Tried {
    fn holds_off(&self, window: &GameWindow) -> bool {
        (window.hwnd, window.pid) == (self.hwnd, self.pid) && Instant::now() < self.again_at
    }
}

struct Supervisor<S: System> {
    system: S,
    shared: Arc<Shared>,
    worker: Sender<WorkerMsg>,
    handoff: Arc<Handoff>,
    reader: Option<Arc<ScreenReader>>,
    capture: Option<ActiveCapture<S::Capture>>,
    next_poll: Instant,
    tried: Option<Tried>,
    /// The notice up is [`NOT_ALLOWED`].
    not_allowed: bool,
}

impl<S: System> Supervisor<S> {
    fn run(mut self, control: Receiver<Control>) {
        log::info!("capture service started");
        loop {
            let capture = self.capture.as_ref();
            let frames = capture.map_or_else(never, |active| active.capture.frames().clone());
            let wait = self.next_poll.saturating_duration_since(Instant::now());
            select! {
                recv(frames) -> frame => match frame {
                    Ok(frame) => self.forward(frame),
                    // The capture closed its channel: treat it as the window going away.
                    Err(_) => {
                        self.end_capture("capture stopped delivering frames");
                        self.next_poll = Instant::now();
                    }
                },
                recv(control) -> msg => match msg {
                    Ok(Control::SettingsChanged) => {
                        self.tried = None;
                        self.next_poll = Instant::now();
                    }
                    Ok(Control::Shutdown) | Err(_) => break,
                },
                default(wait) => {}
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
        let _ = self.worker.send(WorkerMsg::Shutdown);
        log::info!("capture service stopped");
    }

    /// Hands the worker a frame of the run under way.
    fn forward(&mut self, frame: CapturedFrame) {
        let Some(active) = &self.capture else { return };
        self.tried = None;
        let run = active.run;
        if self.handoff.put(Tagged { frame, run }) {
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
            self.system.window(self.shared.window().as_ref())
        };
        let settings = self.shared.settings.get();

        // The run ends before the window is published: whatever learns of a new game from it
        // finds the last game's reads already stopped.
        let capture = self.capture.as_ref();
        if let Some(why) = capture.and_then(|c| c.over(window.as_ref(), settings.shop_fps)) {
            self.end_capture(why);
        }
        self.shared.set_window(window.clone());

        // Capture runs with the marks off too; the shop feed checks `shop_marks` itself.
        if self.capture.is_none()
            && let Some(window) = &window
            && !self.tried.as_ref().is_some_and(|t| t.holds_off(window))
        {
            self.begin_capture(window, &settings);
        }
        self.shared.set_capturing(self.capture.is_some());
        if let Some(reader) = &self.reader {
            let seen = window.filter(|w| self.capture.is_some() && !w.minimized);
            reader.watch(seen, settings.read_extras);
        }
    }

    fn begin_capture(&mut self, window: &GameWindow, settings: &Settings) {
        let config = CaptureConfig {
            name: "shop",
            min_interval: settings.frame_interval(),
            rows: RowPicker::new(buddy_vision::shop::rows),
            watcher: self.reader.clone().map(|r| r as _),
        };
        self.tried = Some(Tried {
            hwnd: window.hwnd,
            pid: window.pid,
            again_at: Instant::now() + START_RETRY,
        });
        match self.system.capture(window, config) {
            Ok(capture) => {
                let run = Run {
                    generation: self.handoff.advance(),
                    pid: window.pid,
                };
                let fps = settings.shop_fps;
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
                self.capture = Some(ActiveCapture {
                    capture,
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
            }
        }
    }

    /// Ends the run: no frame of it is read after this, and the worker starts the next afresh.
    fn end_capture(&mut self, why: &str) {
        if self.capture.take().is_some() {
            log::info!("{why}; capture stopped");
        }
        self.handoff.advance();
        self.shared.set_capturing(false);
        // Blocking: the worker must see this to start the next run afresh.
        let _ = self.worker.send(WorkerMsg::CaptureEnded);
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::SystemTime;

    use super::*;
    use crate::locks::lock;
    use crate::settings::SettingsStore;
    use crate::windows::native_window::rect_at;

    /// The process each capture was of, and the one published as it ended.
    type Ended = Arc<Mutex<Vec<(u32, Option<u32>)>>>;

    /// A game whose window and captures are the test's.
    struct Fake {
        shared: Arc<Shared>,
        window: Arc<Mutex<Option<GameWindow>>>,
        /// Its captures end as they start.
        broken: Arc<AtomicBool>,
        ended: Ended,
    }

    struct FakeCapture {
        pid: u32,
        frames: Receiver<CapturedFrame>,
        broken: Arc<AtomicBool>,
        shared: Arc<Shared>,
        ended: Ended,
    }

    impl System for Fake {
        type Capture = FakeCapture;

        fn window(&self, _: Option<&GameWindow>) -> Option<GameWindow> {
            lock(&self.window).clone()
        }

        fn capture(&self, of: &GameWindow, _: CaptureConfig) -> Result<FakeCapture, CaptureError> {
            Ok(FakeCapture {
                pid: of.pid,
                frames: never(),
                broken: self.broken.clone(),
                shared: self.shared.clone(),
                ended: self.ended.clone(),
            })
        }
    }

    impl Capture for FakeCapture {
        fn frames(&self) -> &Receiver<CapturedFrame> {
            &self.frames
        }

        fn is_finished(&self) -> bool {
            self.broken.load(Ordering::SeqCst)
        }
    }

    impl Drop for FakeCapture {
        fn drop(&mut self) {
            let published = self.shared.window().map(|w| w.pid);
            lock(&self.ended).push((self.pid, published));
        }
    }

    fn game(pid: u32) -> GameWindow {
        GameWindow {
            hwnd: 5,
            pid,
            client: rect_at(0, 0, 3440, 1440),
            scale: 1,
            minimized: false,
            foreground: true,
        }
    }

    /// Over game process 1; its worker's messages go to the receiver.
    fn supervisor() -> (Supervisor<Fake>, Receiver<WorkerMsg>) {
        let shared = Arc::new(Shared::new(SettingsStore::open("unsaved.json".into())));
        let (worker, messages) = crossbeam_channel::unbounded();
        let supervisor = Supervisor {
            system: Fake {
                shared: shared.clone(),
                window: Arc::new(Mutex::new(Some(game(1)))),
                broken: Arc::default(),
                ended: Arc::default(),
            },
            shared,
            worker,
            handoff: Arc::default(),
            reader: None,
            capture: None,
            next_poll: Instant::now(),
            tried: None,
            not_allowed: false,
        };
        (supervisor, messages)
    }

    /// What learns of a new game from the published window finds the last one's reads stopped.
    #[test]
    fn a_run_ends_before_the_next_games_window_is_published() {
        let (mut supervisor, _messages) = supervisor();
        supervisor.poll();
        *lock(&supervisor.system.window) = Some(game(2));
        supervisor.poll();
        assert_eq!(*lock(&supervisor.system.ended), [(1, Some(1))]);
        assert_eq!(supervisor.shared.window(), Some(game(2)));
        assert_eq!(supervisor.capture.as_ref().map(|c| c.run.pid), Some(2));
    }

    #[test]
    fn a_capture_that_ends_without_a_frame_isnt_started_again_at_once() {
        let (mut supervisor, _messages) = supervisor();
        supervisor.system.broken.store(true, Ordering::SeqCst);
        supervisor.poll();
        supervisor.poll();
        assert!(supervisor.capture.is_none());
        // Another game doesn't wait for the last one's pause.
        *lock(&supervisor.system.window) = Some(game(2));
        supervisor.poll();
        assert!(supervisor.capture.is_some());
        // One that gave a frame is followed by the next at once.
        supervisor.forward(CapturedFrame {
            seq: 1,
            captured_at: SystemTime::now(),
            image: image::RgbaImage::new(64, 8).into(),
            top: 92,
            full_height: 100,
        });
        supervisor.poll();
        assert!(supervisor.capture.is_some());
        assert_eq!(lock(&supervisor.system.ended).len(), 2);
    }

    #[test]
    fn a_capture_goes_on_only_with_the_same_window_game_and_frame_rate() {
        let (mut supervisor, _messages) = supervisor();
        supervisor.poll();
        let active = supervisor.capture.as_ref().unwrap();
        let (now, fps) = (game(1), active.fps);
        let over = |window: Option<&GameWindow>, fps| active.over(window, fps).is_some();
        assert!(!over(Some(&now), fps));
        let moved = GameWindow {
            client: rect_at(100, 50, 1920, 1080),
            minimized: true,
            ..now.clone()
        };
        assert!(!over(Some(&moved), fps));
        assert!(over(None, fps));
        assert!(over(Some(&game(2)), fps));
        let another = GameWindow {
            hwnd: 6,
            ..now.clone()
        };
        assert!(over(Some(&another), fps));
        assert!(over(Some(&now), fps + 1.0));
        supervisor.system.broken.store(true, Ordering::SeqCst);
        assert!(over(Some(&now), fps));
    }
}
