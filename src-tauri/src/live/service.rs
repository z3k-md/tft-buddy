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

use crate::live::gamestate::ScreenReader;
use crate::live::handoff::{Handoff, Run, Tagged};
use crate::live::shop_worker::{self, ShopSink, WorkerMsg};
use crate::settings::Settings;
use crate::status::Shared;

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
            shared,
            worker: worker_tx,
            handoff,
            reader: reader.clone(),
            capture: None,
            next_poll: Instant::now(),
            retry_at: None,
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

struct ActiveCapture {
    handle: CaptureHandle,
    hwnd: isize,
    /// The game process and this capture's generation: a new process is a new match, never
    /// the same one in a new window.
    run: Run,
    fps: f64,
}

impl ActiveCapture {
    /// Why it can't go on with the game's window as it is now, if it can't.
    fn over(&self, window: Option<&GameWindow>, fps: f64) -> Option<&'static str> {
        let Some(window) = window else {
            return Some("game window closed");
        };
        if self.handle.is_finished() {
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

struct Supervisor {
    shared: Arc<Shared>,
    worker: Sender<WorkerMsg>,
    handoff: Arc<Handoff>,
    reader: Option<Arc<ScreenReader>>,
    capture: Option<ActiveCapture>,
    next_poll: Instant,
    retry_at: Option<Instant>,
    /// The notice up is [`NOT_ALLOWED`].
    not_allowed: bool,
}

impl Supervisor {
    fn run(mut self, control: Receiver<Control>) {
        log::info!("capture service started");
        loop {
            let capture = self.capture.as_ref();
            let frames = capture.map_or_else(never, |active| active.handle.frames().clone());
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
                        self.retry_at = None;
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
    fn forward(&self, frame: CapturedFrame) {
        let Some(active) = &self.capture else { return };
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
            match self.shared.window() {
                Some(last) => find_game_window_again(&last),
                None => find_game_window(),
            }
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
            && self.retry_at.is_none_or(|at| Instant::now() >= at)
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
        match start_capture(window, config) {
            Ok(handle) => {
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
        self.handoff.advance();
        self.shared.set_capturing(false);
        // Blocking: the worker must see this to start the next run afresh.
        let _ = self.worker.send(WorkerMsg::CaptureEnded);
    }
}
