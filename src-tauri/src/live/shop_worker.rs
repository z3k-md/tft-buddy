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

use crate::live::handoff::{Handoff, Run, Tagged};
use crate::live::screen_reader::ScreenReader;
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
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
        for _ in rx.iter().take_while(|msg| *msg != WorkerMsg::Shutdown) {
            drop(handoff.take());
        }
        return;
    };
    let mut worker = Worker {
        handoff,
        reader: Guarded::new(reader, "the shop reader", &shared),
        sink: Guarded::new(sink, "the shop marks", &shared),
        screen: screen.map(|screen| Guarded::new(screen, "the game-state reader", &shared)),
        shared,
        turnover: Turnover::default(),
    };
    for msg in rx {
        match msg {
            WorkerMsg::Frame => {}
            WorkerMsg::CaptureEnded => worker.restart(),
            WorkerMsg::Shutdown => break,
        }
        // Whatever woke it: behind the word that a run ended there's no room for the next one's.
        if !worker.read_frame() {
            worker.restart();
        }
    }
}

/// Something whose panic mustn't stop the reads.
struct Guarded<T> {
    inner: T,
    /// What the player is told panicked. Where it did is in the log.
    name: &'static str,
    shared: Arc<Shared>,
    /// A panic was reported: once is enough.
    warned: bool,
}

impl<T> Guarded<T> {
    fn new(inner: T, name: &'static str, shared: &Arc<Shared>) -> Self {
        Self {
            inner,
            name,
            shared: shared.clone(),
            warned: false,
        }
    }

    /// `None` when it panicked.
    fn call<R>(&mut self, f: impl FnOnce(&mut T) -> R) -> Option<R> {
        let called = catch_unwind(AssertUnwindSafe(|| f(&mut self.inner))).ok();
        if called.is_none() && !std::mem::replace(&mut self.warned, true) {
            self.shared.error(format!("{} panicked", self.name));
        }
        called
    }
}

struct Worker<S> {
    handoff: Arc<Handoff>,
    shared: Arc<Shared>,
    reader: Guarded<ShopReader>,
    sink: Guarded<S>,
    screen: Option<Guarded<Arc<ScreenReader>>>,
    turnover: Turnover,
}

impl<S: ShopSink> Worker<S> {
    /// The next read is the first of a run, or follows one that failed.
    fn restart(&mut self) {
        self.reader.inner.reset();
        self.turnover = Turnover::default();
        self.sink.call(ShopSink::restart);
    }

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
        match self.read_shop(&frame, run) {
            Some(Ok(read)) => {
                self.hand_on(&read, &frame, run);
                true
            }
            Some(Err(e)) => {
                self.shared.error(format!("couldn't read the shop: {e}"));
                false
            }
            None => false,
        }
    }

    /// Reads the shop, telling the sink which cards changed before their names are read. `None` when
    /// the reader panicked.
    fn read_shop(
        &mut self,
        frame: &CapturedFrame,
        run: Run,
    ) -> Option<Result<ShopRead, VisionError>> {
        let _span = buddy_perf::span("shop.read").size(frame.image.dimensions());
        let (t_ms, captured_at) = (frame.t_ms(), frame.captured_at);
        let (handoff, sink) = (&self.handoff, &mut self.sink);
        let tell = |changed| {
            handoff.if_current(run, || {
                sink.call(|sink| sink.changed(changed, t_ms, captured_at));
            });
        };
        self.reader.call(|reader| {
            let (image, top, height) = (&frame.image, frame.top, frame.full_height);
            reader.read_band_at(image, top, height, Instant::now(), tell)
        })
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
            self.sink.call(|sink| sink.read(read, info));
            if let Some(screen) = &mut self.screen {
                screen.call(|screen| screen.shop(read, t_ms));
            }
        });
        let traits = self.sink.call(|sink| sink.wants_traits());
        self.reader.inner.set_traits(traits.unwrap_or(true));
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

    #[test]
    fn a_panic_is_told_once_and_the_next_call_still_goes_through() {
        let settings = crate::settings::SettingsStore::open("unsaved.json".into());
        let shared = Arc::new(Shared::new(settings));
        let mut guarded = Guarded::new(0, "the count", &shared);
        assert_eq!(guarded.call(|_| -> u8 { panic!("a bad read") }), None);
        let told = |shared: &Shared| shared.status().last_error.map(|e| e.message);
        assert_eq!(told(&shared).as_deref(), Some("the count panicked"));
        shared.error("something since");
        assert_eq!(guarded.call(|_| -> u8 { panic!("another") }), None);
        assert_eq!(told(&shared).as_deref(), Some("something since"));
        assert_eq!(guarded.call(|count| *count + 1), Some(1));
    }

    /// What a worker reads of the frames `send` puts and tells it of, before it's shut down.
    fn reads(send: impl FnOnce(&Handoff, &dyn Fn(WorkerMsg))) -> Vec<FrameInfo> {
        let settings = crate::settings::SettingsStore::open("unsaved.json".into());
        let shared = Arc::new(Shared::new(settings));
        let (handoff, sink) = (Arc::new(Handoff::default()), Sink::default());
        let (tx, rx) = crossbeam_channel::bounded(1);
        std::thread::scope(|s| {
            let (to, into) = (handoff.clone(), sink.clone());
            s.spawn(|| run(rx, to, shared, into, None));
            send(&handoff, &|msg| tx.send(msg).unwrap());
            tx.send(WorkerMsg::Shutdown).unwrap();
        });
        lock(&sink.0).clone()
    }

    fn frame(run: Run) -> Tagged {
        Tagged {
            frame: CapturedFrame {
                captured_at: SystemTime::UNIX_EPOCH + Duration::from_millis(5),
                image: image::RgbaImage::new(64, 8).into(),
                top: 92,
                full_height: 100,
            },
            run,
        }
    }

    /// A frame of a run that has ended is never read; one of the current run reaches the sink
    /// with its own run, time and size.
    #[test]
    fn the_worker_reads_only_the_current_runs_frames() {
        let mut current = Run {
            generation: 0,
            pid: 2,
        };
        let reads = reads(|handoff, send| {
            let old = handoff.advance();
            current.generation = handoff.advance();
            let old = Run {
                generation: old,
                pid: 1,
            };
            for run in [old, current] {
                handoff.put(frame(run));
                send(WorkerMsg::Frame);
            }
        });
        // Whether the worker came to the old frame or it was replaced first.
        assert_eq!(reads.len(), 1, "{reads:?}");
        assert_eq!(reads[0].run, current);
        assert_eq!((reads[0].t_ms, reads[0].size), (5, (64, 100)));
    }

    /// There was no room for a wake-up of its own behind the word that the last run ended.
    #[test]
    fn a_runs_first_frame_is_read_though_the_last_ones_end_was_still_waiting() {
        let reads = reads(|handoff, send| {
            let generation = handoff.advance();
            handoff.put(frame(Run { generation, pid: 1 }));
            send(WorkerMsg::CaptureEnded);
        });
        assert_eq!(reads.len(), 1);
    }
}
