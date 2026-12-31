//! The shop worker: reads the shop on every frame and hands each read to the [`ShopSink`] (the
//! planner, which turns it into shop marks), and to the game-state reader. A panic in any of them
//! is reported and the reads go on.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;
use std::time::{Instant, SystemTime};

use buddy_capture::CapturedFrame;
use buddy_vision::VisionError;
use buddy_vision::layout::SHOP_SLOTS;
use buddy_vision::shop::{ShopRead, ShopReader};
use crossbeam_channel::Receiver;

use crate::live::gamestate::ScreenReader;
use crate::live::handoff::{Handoff, Run, Tagged};
use crate::live::turnover::Turnover;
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

pub enum WorkerMsg {
    /// A frame is waiting in the [`Handoff`].
    Frame,
    /// Capture stopped: the game window closed or the capture ended.
    CaptureEnded,
    Shutdown,
}

/// Reads the frames of `handoff` until it's told to shut down.
pub fn run(
    rx: Receiver<WorkerMsg>,
    handoff: Arc<Handoff>,
    shared: Arc<Shared>,
    sink: impl ShopSink,
    screen: Option<Arc<ScreenReader>>,
) {
    let Some(reader) = build_reader(&shared) else {
        // Without OCR there is nothing to read; drop frames so capture never blocks.
        for msg in rx {
            match msg {
                WorkerMsg::Frame => drop(handoff.take()),
                WorkerMsg::CaptureEnded => {}
                WorkerMsg::Shutdown => break,
            }
        }
        return;
    };
    let mut worker = Worker {
        handoff,
        sink: Guarded {
            sink,
            shared: shared.clone(),
            warned: false,
        },
        shared,
        reader,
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
    handoff: Arc<Handoff>,
    shared: Arc<Shared>,
    reader: ShopReader,
    sink: Guarded<S>,
    screen: Option<Arc<ScreenReader>>,
    turnover: Turnover,
    /// A panic of the reader's was reported: once is enough.
    warned_panic: bool,
}

impl<S: ShopSink> Worker<S> {
    /// Reads the frame waiting, if it's still wanted, and hands the read on. False when the read
    /// failed.
    fn read_frame(&mut self) -> bool {
        let Some(Tagged { frame, run }) = self.handoff.take() else {
            return true;
        };
        let _span = buddy_perf::span("shop");
        if let Ok(waited) = frame.captured_at.elapsed() {
            buddy_perf::took("shop.wait", "", waited);
        }
        match catch_unwind(AssertUnwindSafe(|| self.read_shop(&frame, run))) {
            Ok(Ok(read)) => {
                self.hand_on(&read, &frame, run);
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

    /// Reads the shop, telling the sink which cards changed before their names are read.
    fn read_shop(&mut self, frame: &CapturedFrame, run: Run) -> Result<ShopRead, VisionError> {
        let _span = buddy_perf::span("shop.read").size(frame.image.dimensions());
        let (t_ms, captured_at) = (frame.t_ms(), frame.captured_at);
        self.reader.read_band_at(
            &frame.image,
            frame.top,
            frame.full_height,
            Instant::now(),
            |changed| {
                self.handoff.if_current(run, || {
                    self.sink
                        .call("change", |sink| sink.changed(changed, t_ms, captured_at));
                });
            },
        )
    }

    /// Hands a read to the sink and the game-state reader, unless its run has ended meanwhile.
    fn hand_on(&mut self, read: &ShopRead, frame: &CapturedFrame, run: Run) {
        self.shared.frame_read(read.ms);
        self.turnover.log(read, frame.captured_at);
        let t_ms = frame.t_ms();
        self.handoff.if_current(run, || {
            let info = FrameInfo {
                run,
                t_ms,
                captured_at: frame.captured_at,
                size: (frame.image.width(), frame.full_height),
                superseded: self.handoff.has_frame(),
            };
            self.sink.call("read", |sink| sink.read(read, info));
            if let Some(screen) = &self.screen
                && catch_unwind(AssertUnwindSafe(|| screen.shop(read, t_ms))).is_err()
            {
                log::warn!("the game-state reader panicked on a shop");
            }
        });
        let mut traits = true;
        self.sink.call("traits", |s| traits = s.wants_traits());
        self.reader.set_traits(traits);
    }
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
    use std::sync::Mutex;
    use std::time::Duration;

    use super::*;
    use crate::locks::lock;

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

    /// A frame of a run that has ended is never read; one of the current run reaches the sink
    /// with its own run, time and size.
    #[test]
    fn the_worker_reads_only_the_current_runs_frames() {
        let shared = Arc::new(Shared::new(
            crate::settings::Settings::default(),
            std::env::temp_dir().join("tft-buddy-service-test.json"),
        ));
        let (handoff, sink) = (Arc::new(Handoff::default()), Sink::default());
        let (tx, rx) = crossbeam_channel::bounded(1);
        let worker = {
            let (handoff, sink) = (handoff.clone(), sink.clone());
            std::thread::spawn(move || run(rx, handoff, shared, sink, None))
        };
        let send = |run| {
            handoff.put(Tagged {
                frame: CapturedFrame {
                    seq: 1,
                    captured_at: SystemTime::UNIX_EPOCH + Duration::from_millis(5),
                    image: image::RgbaImage::new(64, 8).into(),
                    top: 92,
                    full_height: 100,
                },
                run,
            });
            tx.send(WorkerMsg::Frame).unwrap();
        };
        let old = handoff.advance();
        let generation = handoff.advance();
        let current = Run { generation, pid: 2 };
        send(Run {
            generation: old,
            pid: 1,
        });
        send(current);
        tx.send(WorkerMsg::Shutdown).unwrap();
        worker.join().unwrap();
        // Whether the worker came to the old frame or it was replaced first.
        let reads = lock(&sink.0).clone();
        assert_eq!(reads.len(), 1, "{reads:?}");
        assert_eq!(reads[0].run, current);
        assert_eq!((reads[0].t_ms, reads[0].size), (5, (64, 100)));
    }
}
