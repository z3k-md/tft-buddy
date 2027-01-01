//! Where a capture's frames go: the rows its consumer picked into a channel, and whole frames past
//! its [`Watcher`](crate::Watcher). Each system brings the frames, as [`Picture`]s.

use std::ops::{ControlFlow, Range};
use std::time::{Duration, Instant, SystemTime};

use crossbeam_channel::{Receiver, Sender, TrySendError, bounded};

use crate::buffers::{Buffers, Pixels};
use crate::pace::Pace;
use crate::watch::Watching;
use crate::{CaptureConfig, CapturedFrame, FrameImage, unix_ms};

/// The client area of one frame, where the system has it. Its reads time themselves, as
/// `capture.copy`: what getting at the pixels takes is each system's own.
pub(crate) trait Picture {
    type Error;

    fn size(&self) -> (u32, u32);

    /// Some of its rows, copied to one of `buffers`. `None` when this frame can't be read.
    fn copy(
        &mut self,
        rows: Range<u32>,
        buffers: &Buffers,
    ) -> Result<Option<FrameImage>, Self::Error>;

    /// Hands `see` all of it, by way of one of `buffers` where it can't be looked at in place. Not
    /// called when this frame can't be read.
    fn look(&mut self, buffers: &Buffers, see: impl FnOnce(Pixels<'_>)) -> Result<(), Self::Error>;
}

pub(crate) struct Due {
    wanted: bool,
    watched: bool,
    at: Instant,
    captured_at: SystemTime,
}

impl Due {
    /// It was captured this long before it came: the system held it back while the last one was read.
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    pub fn captured(mut self, ago: Duration) -> Self {
        self.captured_at = self
            .captured_at
            .checked_sub(ago)
            .unwrap_or(self.captured_at);
        self
    }
}

pub(crate) struct Outlet {
    name: &'static str,
    min_interval: Duration,
    rows: fn(u32, u32) -> Range<u32>,
    tx: Sender<CapturedFrame>,
    pace: Pace,
    buffers: Buffers,
    gaps: Gaps,
    watching: Option<Watching>,
    /// The watcher's copies.
    whole: Buffers,
}

impl Outlet {
    pub fn new(config: CaptureConfig) -> (Self, Receiver<CapturedFrame>) {
        let (tx, frames) = bounded(1);
        let outlet = Self {
            name: config.name,
            min_interval: config.min_interval,
            rows: config.rows,
            tx,
            pace: Pace::default(),
            buffers: Buffers::new(),
            gaps: Gaps::default(),
            watching: config.watcher.map(Watching::new),
            whole: Buffers::new(),
        };
        (outlet, frames)
    }

    pub fn thread_name(&self) -> String {
        format!("buddy-grab-{}", self.name)
    }

    /// How far apart the system's frames are to come for the consumer. Leaves headroom for frames
    /// quantized to the display refresh: only due ones are copied.
    pub fn spacing(&self) -> Duration {
        self.min_interval / 2
    }

    /// [`Outlet::spacing`], or the watcher's while only it gets any.
    #[cfg_attr(target_os = "macos", allow(dead_code))]
    pub fn spacing_now(&self) -> Duration {
        let wants = self.watching.as_ref().map(Watching::wants);
        let resting = wants.filter(|w| w.resting);
        resting.map_or(self.spacing(), |w| w.interval / 2)
    }

    pub fn came(&self) {
        buddy_perf::count("capture.callback", self.name);
        if self.tx.is_full() {
            buddy_perf::count("capture.reader_busy", self.name);
        }
    }

    /// Whether anybody is due the frame that has come at `now`.
    pub fn due(&mut self, now: Instant) -> Option<Due> {
        let watching = self.watching.as_mut().map(|w| (w.wants(), w));
        let resting = watching.as_ref().is_some_and(|(wants, _)| wants.resting);
        if resting {
            self.gaps.rested();
        }
        let wanted = !resting && !self.tx.is_full() && self.pace.due(now, self.min_interval);
        let watched = watching.is_some_and(|(wants, w)| w.due(now, wants));
        (wanted || watched).then(|| Due {
            wanted,
            watched,
            at: now,
            captured_at: SystemTime::now(),
        })
    }

    /// Hands a frame to those due it, the consumer first. Breaks once the consumer is gone.
    pub fn give<P: Picture>(
        &mut self,
        due: Due,
        picture: &mut P,
    ) -> Result<ControlFlow<()>, P::Error> {
        if due.wanted {
            self.gaps.handed_on(due.at);
            if self.hand_on(picture, due.captured_at)?.is_break() {
                return Ok(ControlFlow::Break(()));
            }
        }
        if due.watched {
            self.gaps.looked();
            self.show(picture, due.captured_at)?;
        }
        Ok(ControlFlow::Continue(()))
    }

    fn hand_on<P: Picture>(
        &mut self,
        picture: &mut P,
        captured_at: SystemTime,
    ) -> Result<ControlFlow<()>, P::Error> {
        let _span = buddy_perf::span_of("capture.frame", self.name);
        let (width, full_height) = picture.size();
        let picked = (self.rows)(width, full_height);
        let top = picked.start;
        let rows = top..picked.end.min(full_height);
        if rows.is_empty() {
            return Ok(ControlFlow::Continue(()));
        }
        let Some(image) = picture.copy(rows, &self.buffers)? else {
            return Ok(ControlFlow::Continue(()));
        };
        let sent = self.tx.try_send(CapturedFrame {
            captured_at,
            image,
            top,
            full_height,
        });
        Ok(match sent {
            Ok(()) | Err(TrySendError::Full(_)) => ControlFlow::Continue(()),
            Err(TrySendError::Disconnected(_)) => ControlFlow::Break(()),
        })
    }

    fn show<P: Picture>(
        &mut self,
        picture: &mut P,
        captured_at: SystemTime,
    ) -> Result<(), P::Error> {
        let Some(watching) = &mut self.watching else {
            return Ok(());
        };
        let _span = buddy_perf::span("capture.look");
        picture.look(&self.whole, |all| watching.show(all, unix_ms(captured_at)))
    }
}

/// How far apart the frames handed to the consumer are, for the performance log: those after a look
/// of the watcher's, which holds the capture up, apart from the rest.
#[derive(Default)]
struct Gaps {
    last: Option<Instant>,
    looked: bool,
}

impl Gaps {
    fn handed_on(&mut self, now: Instant) {
        let after = if std::mem::take(&mut self.looked) {
            "after a look"
        } else {
            "alone"
        };
        if let Some(last) = self.last.replace(now) {
            buddy_perf::took("capture.gap", after, now.saturating_duration_since(last));
        }
    }

    fn looked(&mut self) {
        self.looked = true;
    }

    /// None are being handed on: the time until the next says nothing.
    fn rested(&mut self) {
        *self = Self::default();
    }
}

#[cfg(test)]
mod tests {
    use std::convert::Infallible;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, Mutex};

    use super::*;
    use crate::{Wants, Watcher};

    /// A picture one pixel wide, each of its rows filled with the row's number.
    struct Column(u8);

    impl Column {
        fn bytes(&self) -> Vec<u8> {
            (0..self.0).flat_map(|row| [row; 4]).collect()
        }
    }

    fn pixels(bytes: &[u8]) -> Pixels<'_> {
        Pixels {
            bytes,
            pitch: 4,
            width: 1,
            height: bytes.len() as u32 / 4,
        }
    }

    impl Picture for Column {
        type Error = Infallible;

        fn size(&self) -> (u32, u32) {
            (1, self.0.into())
        }

        fn copy(
            &mut self,
            rows: Range<u32>,
            buffers: &Buffers,
        ) -> Result<Option<FrameImage>, Infallible> {
            let rows = rows.start as usize * 4..rows.end as usize * 4;
            Ok(buffers.unpadded(&pixels(&self.bytes()[rows])))
        }

        fn look(&mut self, _: &Buffers, see: impl FnOnce(Pixels<'_>)) -> Result<(), Infallible> {
            see(pixels(&self.bytes()));
            Ok(())
        }
    }

    /// Wants a frame every 100 ms, or while it rests every second; panics on one of a single row.
    #[derive(Default)]
    struct Eye {
        resting: AtomicBool,
        seen: Mutex<Vec<u32>>,
        /// The consumer's channel, to see what's in it by the time of a look.
        frames: Mutex<Option<Receiver<CapturedFrame>>>,
    }

    impl Watcher for Eye {
        fn wants(&self) -> Wants {
            let resting = self.resting.load(Ordering::Relaxed);
            Wants {
                interval: Duration::from_millis(if resting { 1_000 } else { 100 }),
                resting,
            }
        }
        fn see(&self, frame: Pixels<'_>, _: u64) {
            assert!(frame.height > 1);
            if let Some(frames) = &*self.frames.lock().unwrap() {
                assert!(!frames.is_empty(), "the consumer has its rows first");
            }
            self.seen.lock().unwrap().push(frame.height);
        }
    }

    /// Wants the second row and the third every 50 ms.
    fn outlet(watcher: Option<Arc<Eye>>) -> (Outlet, Receiver<CapturedFrame>) {
        Outlet::new(CaptureConfig {
            name: "test",
            min_interval: Duration::from_millis(50),
            rows: |_, _| 1..3,
            watcher: watcher.map(|w| w as _),
        })
    }

    /// Whether the frame that comes `ms` after `start` was due to anybody.
    fn give(outlet: &mut Outlet, start: Instant, ms: u64, rows: u8) -> bool {
        let due = outlet.due(start + Duration::from_millis(ms));
        due.is_some_and(|due| {
            let Ok(goes_on) = outlet.give(due, &mut Column(rows));
            assert!(goes_on.is_continue());
            true
        })
    }

    #[test]
    fn the_consumer_gets_its_rows_one_frame_at_a_time() {
        let (mut outlet, frames) = outlet(None);
        let start = Instant::now();
        assert!(give(&mut outlet, start, 0, 4));
        assert!(!give(&mut outlet, start, 100, 4), "one is waiting");
        let first = frames.try_recv().unwrap();
        assert_eq!(first.image.as_raw(), &[1, 1, 1, 1, 2, 2, 2, 2]);
        assert_eq!((first.top, first.full_height), (1, 4));
        assert!(give(&mut outlet, start, 200, 4));
        assert!(frames.try_recv().is_ok());
        assert!(!give(&mut outlet, start, 220, 4), "too soon");
    }

    /// Held back by the system, a frame is as old as when it was captured.
    #[test]
    fn a_frame_that_waited_to_be_read_isnt_taken_for_a_new_one() {
        let (mut outlet, frames) = outlet(None);
        let waited = Duration::from_secs(3);
        let due = outlet.due(Instant::now()).unwrap().captured(waited);
        let Ok(_) = outlet.give(due, &mut Column(4));
        let age = frames.try_recv().unwrap().captured_at.elapsed().unwrap();
        assert!(age >= waited, "{age:?}");
    }

    #[test]
    fn rows_picked_past_the_frame_are_left_out() {
        let (mut outlet, frames) = outlet(None);
        let start = Instant::now();
        give(&mut outlet, start, 0, 2);
        assert_eq!(frames.try_recv().unwrap().image.as_raw(), &[1; 4]);
        give(&mut outlet, start, 50, 1);
        assert!(frames.is_empty(), "none is left");
    }

    #[test]
    fn a_capture_ends_once_its_consumer_is_gone() {
        let (mut outlet, frames) = outlet(None);
        drop(frames);
        let due = outlet.due(Instant::now()).unwrap();
        let Ok(goes_on) = outlet.give(due, &mut Column(4));
        assert!(goes_on.is_break());
    }

    #[test]
    fn the_watcher_sees_whole_frames_at_its_own_pace_after_the_consumer() {
        let eye = Arc::new(Eye::default());
        let (mut outlet, frames) = outlet(Some(eye.clone()));
        *eye.frames.lock().unwrap() = Some(frames.clone());
        let start = Instant::now();
        for i in 0..20 {
            assert!(give(&mut outlet, start, 50 * i, 4));
            assert!(frames.try_recv().is_ok());
        }
        assert_eq!(*eye.seen.lock().unwrap(), [4; 10]);
    }

    #[test]
    fn while_the_watcher_rests_the_consumer_gets_nothing() {
        let eye = Arc::new(Eye::default());
        eye.resting.store(true, Ordering::Relaxed);
        let (mut outlet, frames) = outlet(Some(eye.clone()));
        let start = Instant::now();
        assert_eq!(outlet.spacing_now(), Duration::from_millis(500));
        assert!(give(&mut outlet, start, 0, 4) && !give(&mut outlet, start, 500, 4));
        assert!(frames.is_empty());
        assert_eq!(*eye.seen.lock().unwrap(), [4]);
        eye.resting.store(false, Ordering::Relaxed);
        assert_eq!(outlet.spacing_now(), Duration::from_millis(25));
        assert!(give(&mut outlet, start, 550, 4));
        assert!(frames.try_recv().is_ok());
    }

    #[test]
    fn a_watcher_that_panics_sees_the_next_frame() {
        let eye = Arc::new(Eye::default());
        let (mut outlet, _frames) = outlet(Some(eye.clone()));
        let start = Instant::now();
        assert!(give(&mut outlet, start, 0, 1) && give(&mut outlet, start, 100, 4));
        assert_eq!(*eye.seen.lock().unwrap(), [4]);
    }
}
