//! ScreenCaptureKit streams of the game's window.

use std::convert::Infallible;
use std::ops::{ControlFlow, Range};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use block2::RcBlock;
use crossbeam_channel::bounded;
use dispatch2::{DispatchQueue, DispatchQueueAttr};
use objc2::rc::{Retained, autoreleasepool};
use objc2::runtime::{NSObject, NSObjectProtocol, ProtocolObject};
use objc2::{AnyThread, DefinedClass, define_class, msg_send};
use objc2_core_foundation::{CFArray, CFNumber, CFRetained, CFString};
use objc2_core_graphics::{
    CGPreflightScreenCaptureAccess, CGRequestScreenCaptureAccess, CGWindowID, kCGColorSpaceSRGB,
};
use objc2_core_media::{CMClock, CMSampleBuffer, CMTime};
use objc2_core_video::{
    CVPixelBuffer, CVPixelBufferGetBaseAddress, CVPixelBufferGetBytesPerRow,
    CVPixelBufferGetHeight, CVPixelBufferGetWidth, CVPixelBufferLockBaseAddress,
    CVPixelBufferLockFlags, CVPixelBufferUnlockBaseAddress, kCVPixelFormatType_32BGRA,
};
use objc2_foundation::NSError;
use objc2_screen_capture_kit::{
    SCCaptureResolutionType, SCContentFilter, SCFrameStatus, SCShareableContent, SCStream,
    SCStreamConfiguration, SCStreamDelegate, SCStreamFrameInfoStatus, SCStreamOutput,
    SCStreamOutputType, SCWindow,
};

use super::window::{Info, display_under, window};
use crate::buffers::Buffers;
use crate::outlet::{Outlet, Picture};
use crate::points::{client_top, frame_size};
use crate::{CaptureError, FrameImage, GameWindow, Pixels};

/// How often a running capture checks the window itself: its size, and its title bar.
const CHECK_EVERY: Duration = Duration::from_millis(250);
/// The longest to wait for ScreenCaptureKit to list the windows, or to start.
const ANSWER: Duration = Duration::from_secs(5);

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

struct Handler {
    window: CGWindowID,
    outlet: Outlet,
    /// The whole window's size in pixels, which the stream was started for.
    size: (u32, u32),
    /// The row of it the client area starts at.
    top: u32,
    checked: Instant,
}

/// The capture is over: the window closed, or changed in a way the stream can't follow.
struct Over(&'static str);

impl Handler {
    /// Checks the window now and then: a stream keeps the size it was started with.
    fn check_window(&mut self) -> Result<(), Over> {
        if self.checked.elapsed() < CHECK_EVERY {
            return Ok(());
        }
        self.checked = Instant::now();
        let window = window(self.window).ok_or(Over("game window closed"))?;
        let display = display_under(&window).ok_or(Over("no display"))?;
        if frame_size(&window.bounds, &display) != self.size {
            return Err(Over("the game window changed size"));
        }
        self.top = client_top(&window.bounds, &display);
        Ok(())
    }

    fn on_frame(&mut self, sample: &CMSampleBuffer) -> Result<(), Over> {
        self.outlet.came();
        self.check_window()?;
        if !complete(sample) {
            return Ok(());
        }
        let Some(due) = self.outlet.due(Instant::now()) else {
            return Ok(());
        };
        let due = due.captured(age(sample));
        // SAFETY: a sample buffer handed to us, whole.
        let Some(window) = (unsafe { sample.image_buffer() }) else {
            return Ok(());
        };
        let mut area = ClientArea {
            window: &window,
            whole: self.size,
            top: self.top,
        };
        match self.outlet.give(due, &mut area) {
            Ok(ControlFlow::Continue(())) => Ok(()),
            Ok(ControlFlow::Break(())) => Err(Over("nobody reads it")),
        }
    }
}

struct ClientArea<'a> {
    /// A picture of the whole window, title bar and all.
    window: &'a CVPixelBuffer,
    whole: (u32, u32),
    /// The row of it the client area starts at.
    top: u32,
}

impl Picture for ClientArea<'_> {
    type Error = Infallible;

    fn size(&self) -> (u32, u32) {
        (self.whole.0, self.whole.1.saturating_sub(self.top))
    }

    fn copy(
        &mut self,
        rows: Range<u32>,
        buffers: &Buffers,
    ) -> Result<Option<FrameImage>, Infallible> {
        Ok(self.copied(rows, "", buffers))
    }

    /// Always by way of a copy: these pixels are blue first, and a watcher takes them red first.
    fn look(&mut self, buffers: &Buffers, see: impl FnOnce(Pixels<'_>)) -> Result<(), Infallible> {
        let (width, height) = self.size();
        if let Some(image) = self.copied(0..height, "whole", buffers) {
            see(Pixels {
                bytes: image.as_raw(),
                pitch: width as usize * 4,
                width,
                height,
            });
        }
        Ok(())
    }
}

impl ClientArea<'_> {
    fn copied(&self, rows: Range<u32>, tag: &'static str, buffers: &Buffers) -> Option<FrameImage> {
        let (width, height) = (self.whole.0, rows.end - rows.start);
        let _span = buddy_perf::span_of("capture.copy", tag).size((width, height));
        with_rows(
            self.window,
            self.whole,
            self.top + rows.start,
            height,
            |rows| buffers.unpadded_bgra(&rows),
        )?
    }
}

/// How long ago a sample was captured. Frames wait in line while the one before is read, and one of
/// a shop since bought from must not pass for the shop now.
fn age(sample: &CMSampleBuffer) -> Duration {
    // SAFETY: a sample buffer handed to us, whole, stamped by the system's own clock.
    let seconds = unsafe {
        let now = CMClock::host_time_clock().time();
        now.seconds() - sample.presentation_time_stamp().seconds()
    };
    // Nothing when it has no stamp.
    Duration::try_from_secs_f64(seconds).unwrap_or_default()
}

/// Whether a sample holds a new picture: ScreenCaptureKit also says when nothing changed.
fn complete(sample: &CMSampleBuffer) -> bool {
    let status = || -> Option<i64> {
        // SAFETY: a sample buffer handed to us, whole; its attachments are such dictionaries.
        let first = unsafe {
            let all = sample.sample_attachments_array(false)?;
            CFRetained::cast_unchecked::<CFArray<Info>>(all).get(0)?
        };
        // SAFETY: a constant of the system's.
        let key: &CFString = unsafe { SCStreamFrameInfoStatus }.as_ref();
        first.get(key)?.downcast::<CFNumber>().ok()?.as_i64()
    };
    status() == Some(SCFrameStatus::Complete.0 as i64)
}

/// Hands `read` the rows of a picture from `top`. `None` when the picture isn't `size` big, or
/// can't be read.
fn with_rows<T>(
    picture: &CVPixelBuffer,
    size: (u32, u32),
    top: u32,
    height: u32,
    read: impl FnOnce(Pixels<'_>) -> T,
) -> Option<T> {
    let is = (
        CVPixelBufferGetWidth(picture),
        CVPixelBufferGetHeight(picture),
    );
    if is != (size.0 as usize, size.1 as usize) || top + height > size.1 || height == 0 {
        return None;
    }
    let pitch = CVPixelBufferGetBytesPerRow(picture);
    // SAFETY: unlocked below, with the same flags.
    if unsafe { CVPixelBufferLockBaseAddress(picture, CVPixelBufferLockFlags::ReadOnly) } != 0 {
        return None;
    }
    let base = CVPixelBufferGetBaseAddress(picture).cast::<u8>();
    let out = (!base.is_null()).then(|| {
        // SAFETY: a locked picture is `size.1` rows of `pitch` bytes, of which these are some.
        let bytes = unsafe {
            std::slice::from_raw_parts(base.add(top as usize * pitch), height as usize * pitch)
        };
        read(Pixels {
            bytes,
            pitch,
            width: size.0,
            height,
        })
    });
    // SAFETY: locked above, and its rows aren't used after this.
    unsafe { CVPixelBufferUnlockBaseAddress(picture, CVPixelBufferLockFlags::ReadOnly) };
    out
}

/// The stream's frames go to the handler until there is none: the capture is over.
type Slot = Arc<Mutex<Option<Handler>>>;

define_class!(
    // SAFETY: NSObject has no rules for subclasses, and this has no `Drop`.
    #[unsafe(super(NSObject))]
    #[name = "BuddyStreamOutput"]
    #[ivars = Slot]
    struct Output;

    unsafe impl NSObjectProtocol for Output {}

    unsafe impl SCStreamOutput for Output {
        #[unsafe(method(stream:didOutputSampleBuffer:ofType:))]
        fn frame(&self, _: &SCStream, sample: &CMSampleBuffer, kind: SCStreamOutputType) {
            if kind != SCStreamOutputType::Screen {
                return;
            }
            let mut slot = lock(self.ivars());
            let Some(handler) = slot.as_mut() else { return };
            if let Err(Over(why)) = handler.on_frame(sample) {
                log::info!("{why}; capture ended");
                *slot = None;
            }
        }
    }

    unsafe impl SCStreamDelegate for Output {
        #[unsafe(method(stream:didStopWithError:))]
        fn stopped(&self, _: &SCStream, error: &NSError) {
            log::info!("capture ended: {}", error.localizedDescription());
            *lock(self.ivars()) = None;
        }
    }
);

impl Output {
    fn new(slot: Slot) -> Retained<Self> {
        let this = Self::alloc().set_ivars(slot);
        // SAFETY: NSObject's `init`, on an object just allocated.
        unsafe { msg_send![super(this), init] }
    }
}

/// An object to use on another thread than the one that made it.
struct Sendable<T>(T);

// SAFETY: only for ScreenCaptureKit's objects, which it hands from thread to thread itself.
unsafe impl<T> Send for Sendable<T> {}

pub struct Session {
    stream: Sendable<Retained<SCStream>>,
    /// The stream doesn't keep it.
    _output: Sendable<Retained<Output>>,
    slot: Slot,
    window: CGWindowID,
}

impl Session {
    /// Asks after the window too: a stream doesn't always say that it closed.
    pub fn is_finished(&self) -> bool {
        lock(&self.slot).is_none() || autoreleasepool(|_| window(self.window)).is_none()
    }
}

impl Drop for Session {
    /// Waits for a frame being handed out: none is after this.
    fn drop(&mut self) {
        *lock(&self.slot) = None;
        // SAFETY: a stream that has stopped already only says so.
        unsafe { self.stream.0.stopCaptureWithCompletionHandler(None) };
    }
}

/// Whether macOS lets the app capture other apps' windows. The first time it doesn't, macOS asks
/// the player.
fn allowed() -> bool {
    static ASKED: AtomicBool = AtomicBool::new(false);
    CGPreflightScreenCaptureAccess()
        || (!ASKED.swap(true, Ordering::SeqCst) && CGRequestScreenCaptureAccess())
}

/// ScreenCaptureKit's own object for a window.
fn shareable(id: CGWindowID) -> Result<Retained<SCWindow>, CaptureError> {
    let (tx, rx) = bounded(1);
    let answer = RcBlock::new(
        move |content: *mut SCShareableContent, error: *mut NSError| {
            // SAFETY: either is null or an object that lives through this call.
            let found = match unsafe { (content.as_ref(), error.as_ref()) } {
                (Some(content), _) => {
                    // SAFETY: plain reads of what it was handed.
                    let windows = unsafe { content.windows() };
                    let window = windows.iter().find(|w| unsafe { w.windowID() } == id);
                    window
                        .map(Sendable)
                        .ok_or("the window isn't there".to_owned())
                }
                (_, Some(error)) => Err(error.localizedDescription().to_string()),
                _ => Err("no answer".to_owned()),
            };
            let _ = tx.try_send(found);
        },
    );
    // SAFETY: the block takes what this passes it, on whichever thread.
    unsafe {
        SCShareableContent::getShareableContentExcludingDesktopWindows_onScreenWindowsOnly_completionHandler(
            true, false, &answer,
        );
    }
    match rx.recv_timeout(ANSWER) {
        Ok(found) => found.map(|w| w.0).map_err(CaptureError::Capture),
        Err(_) => Err(CaptureError::Capture("macOS listed no windows".into())),
    }
}

pub fn start(window: &GameWindow, outlet: Outlet) -> Result<Session, CaptureError> {
    if !allowed() {
        return Err(CaptureError::NotAllowed);
    }
    autoreleasepool(|_| stream(window.id as CGWindowID, outlet))
}

fn stream(id: CGWindowID, outlet: Outlet) -> Result<Session, CaptureError> {
    let failed = |why: &str| CaptureError::Capture(why.to_owned());
    let target = shareable(id)?;
    let listed = window(id).ok_or_else(|| failed("the window closed"))?;
    let display = display_under(&listed).ok_or_else(|| failed("no display"))?;
    let size = frame_size(&listed.bounds, &display);

    let queue = DispatchQueue::new(&outlet.thread_name(), DispatchQueueAttr::SERIAL);
    // SAFETY: plain settings of an object of ours.
    let settings = unsafe {
        let s = SCStreamConfiguration::new();
        s.setWidth(size.0 as usize);
        s.setHeight(size.1 as usize);
        s.setMinimumFrameInterval(CMTime::with_seconds(
            outlet.spacing().as_secs_f64(),
            1_000_000,
        ));
        s.setPixelFormat(kCVPixelFormatType_32BGRA);
        // The colours the readers were made with, whatever the display's.
        s.setColorSpaceName(kCGColorSpaceSRGB);
        s.setCaptureResolution(SCCaptureResolutionType::Best);
        s.setShowsCursor(false);
        s.setIgnoreShadowsSingleWindow(true);
        s.setShouldBeOpaque(true);
        s
    };
    let slot: Slot = Arc::new(Mutex::new(Some(Handler {
        window: id,
        outlet,
        size,
        top: client_top(&listed.bounds, &display),
        checked: Instant::now(),
    })));
    let output = Output::new(slot.clone());

    // SAFETY: the filter, the settings and the output are whole, and the output outlives the
    // stream: the session holds both.
    let stream = unsafe {
        let filter =
            SCContentFilter::initWithDesktopIndependentWindow(SCContentFilter::alloc(), &target);
        let stream = SCStream::initWithFilter_configuration_delegate(
            SCStream::alloc(),
            &filter,
            &settings,
            Some(ProtocolObject::from_ref(&*output)),
        );
        stream
            .addStreamOutput_type_sampleHandlerQueue_error(
                ProtocolObject::from_ref(&*output),
                SCStreamOutputType::Screen,
                Some(&queue),
            )
            .map_err(|e| failed(&e.localizedDescription().to_string()))?;
        stream
    };
    // Made before it starts, so it's stopped however this ends.
    let session = Session {
        stream: Sendable(stream),
        _output: Sendable(output),
        slot,
        window: id,
    };
    let (started, is_started) = bounded(1);
    let done = RcBlock::new(move |error: *mut NSError| {
        // SAFETY: null, or an error that lives through this call.
        let why = unsafe { error.as_ref() }.map(|e| e.localizedDescription().to_string());
        let _ = started.try_send(why);
    });
    // SAFETY: the block takes what this passes it, on whichever thread.
    unsafe {
        session
            .stream
            .0
            .startCaptureWithCompletionHandler(Some(&done))
    };
    match is_started.recv_timeout(ANSWER) {
        Ok(None) => Ok(session),
        Ok(Some(why)) => Err(CaptureError::Capture(why)),
        Err(_) => Err(failed("the capture didn't start")),
    }
}
