//! Finding the game in the window server's list, and ScreenCaptureKit streams of its window.
//!
//! The list names each window's app and process without opening any (docs/compliance.md).

use std::ffi::c_void;
use std::ptr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant, SystemTime};

use block2::RcBlock;
use crossbeam_channel::{Receiver, Sender, TrySendError, bounded};
use dispatch2::{DispatchQueue, DispatchQueueAttr};
use objc2::rc::{Retained, autoreleasepool};
use objc2::runtime::{NSObject, NSObjectProtocol, ProtocolObject};
use objc2::{AnyThread, DefinedClass, define_class, msg_send};
use objc2_app_kit::NSWorkspace;
use objc2_core_foundation::{
    CFArray, CFBoolean, CFDictionary, CFNumber, CFRetained, CFString, CFType, CGRect,
};
use objc2_core_graphics::{
    CGDirectDisplayID, CGDisplayBounds, CGDisplayCopyDisplayMode, CGDisplayIsBuiltin,
    CGDisplayMode, CGError, CGGetActiveDisplayList, CGMainDisplayID,
    CGPreflightScreenCaptureAccess, CGRectMakeWithDictionaryRepresentation,
    CGRequestScreenCaptureAccess, CGWindowID, CGWindowListCopyWindowInfo,
    CGWindowListCreateDescriptionFromArray, CGWindowListOption, kCGColorSpaceSRGB, kCGWindowBounds,
    kCGWindowIsOnscreen, kCGWindowNumber, kCGWindowOwnerName, kCGWindowOwnerPID,
};
use objc2_core_media::{CMSampleBuffer, CMTime};
use objc2_core_video::{
    CVPixelBuffer, CVPixelBufferGetBaseAddress, CVPixelBufferGetBytesPerRow,
    CVPixelBufferGetHeight, CVPixelBufferGetWidth, CVPixelBufferLockBaseAddress,
    CVPixelBufferLockFlags, CVPixelBufferUnlockBaseAddress, kCVPixelFormatType_32BGRA,
};
use objc2_foundation::{NSError, NSProcessInfo};
use objc2_screen_capture_kit::{
    SCCaptureResolutionType, SCContentFilter, SCFrameStatus, SCShareableContent, SCStream,
    SCStreamConfiguration, SCStreamDelegate, SCStreamFrameInfoStatus, SCStreamOutput,
    SCStreamOutputType, SCWindow,
};

use crate::buffers::Buffers;
use crate::pace::due;
use crate::points::{
    Display, Points, client, client_top, display_of, frame_size, on_display, title_bar_height,
};
use crate::watch::{Gaps, Watching};
use crate::{CaptureConfig, CaptureError, CapturedFrame, GameWindow, MAC_GAME_NAMES, RawFrame};

/// How often a running capture looks at the window itself: its size, and its title bar.
const LOOK_EVERY: Duration = Duration::from_millis(250);
/// The longest to wait for ScreenCaptureKit to list the windows, or to start.
const ANSWER: Duration = Duration::from_secs(5);

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A window as the window server lists it.
struct Listed {
    id: CGWindowID,
    pid: i32,
    owner: String,
    bounds: Points,
    /// On the desktop or Space being shown, and not minimized.
    on_screen: bool,
}

type Info = CFDictionary<CFString, CFType>;

fn listed(info: &Info) -> Option<Listed> {
    fn get<T: objc2_core_foundation::ConcreteType>(
        info: &Info,
        key: &CFString,
    ) -> Option<CFRetained<T>> {
        info.get(key)?.downcast::<T>().ok()
    }
    // SAFETY: the keys are constants of the system's.
    let (number, owner_pid, owner_name, bounds, on_screen) = unsafe {
        (
            kCGWindowNumber,
            kCGWindowOwnerPID,
            kCGWindowOwnerName,
            kCGWindowBounds,
            kCGWindowIsOnscreen,
        )
    };
    let mut rect = CGRect::default();
    let bounds = get::<CFDictionary>(info, bounds)?;
    // SAFETY: a dictionary the window server made of a rectangle, and an out pointer to a local.
    if !unsafe { CGRectMakeWithDictionaryRepresentation(Some(&bounds), &mut rect) } {
        return None;
    }
    Some(Listed {
        id: get::<CFNumber>(info, number)?.as_i64()? as CGWindowID,
        pid: get::<CFNumber>(info, owner_pid)?.as_i32()?,
        owner: get::<CFString>(info, owner_name).map_or_else(String::new, |s| s.to_string()),
        bounds: points(rect),
        on_screen: get::<CFBoolean>(info, on_screen).is_some_and(|b| b.as_bool()),
    })
}

fn points(rect: CGRect) -> Points {
    Points {
        x: rect.origin.x,
        y: rect.origin.y,
        width: rect.size.width,
        height: rect.size.height,
    }
}

fn read_list(list: Option<CFRetained<CFArray>>) -> Vec<Listed> {
    let Some(list) = list else {
        return Vec::new();
    };
    // SAFETY: the window server's lists hold one such dictionary for each window.
    let list: CFRetained<CFArray<Info>> = unsafe { CFRetained::cast_unchecked(list) };
    list.iter().filter_map(|info| listed(&info)).collect()
}

fn all_windows() -> Vec<Listed> {
    // A program with no app of its own must have talked to the window server first.
    CGMainDisplayID();
    let which = CGWindowListOption::OptionAll | CGWindowListOption::ExcludeDesktopElements;
    read_list(CGWindowListCopyWindowInfo(which, 0))
}

fn window(id: CGWindowID) -> Option<Listed> {
    let mut ids = [id as usize as *const c_void];
    // SAFETY: the list is of the ids themselves, as the call below takes them, so nothing is
    // retained (no callbacks), and `ids` is copied.
    let ids = unsafe { CFArray::new(None, ids.as_mut_ptr(), 1, ptr::null()) }?;
    // SAFETY: an array of window ids.
    let list = unsafe { CGWindowListCreateDescriptionFromArray(Some(&ids)) };
    read_list(list).into_iter().find(|w| w.id == id)
}

/// Whether an app of this name is the game. Dev builds take another app for it when
/// `TFT_BUDDY_GAME` names one, to try the capture and the overlay without a match.
fn is_game(owner: &str) -> bool {
    if cfg!(debug_assertions)
        && let Ok(name) = std::env::var("TFT_BUDDY_GAME")
    {
        return owner == name;
    }
    MAC_GAME_NAMES.contains(&owner)
}

fn displays() -> Vec<Display> {
    let mut ids = [CGDirectDisplayID::default(); 16];
    let mut count = 0;
    // SAFETY: room for as many ids as it's told, and an out pointer to a local.
    let got = unsafe { CGGetActiveDisplayList(ids.len() as u32, ids.as_mut_ptr(), &mut count) };
    if got != CGError::Success {
        return Vec::new();
    }
    let system = NSProcessInfo::processInfo().operatingSystemVersion();
    let title_bar = title_bar_height(system.majorVersion);
    let display = |&id: &CGDirectDisplayID| {
        let mode = CGDisplayCopyDisplayMode(id);
        let (points_wide, pixels_wide) = (
            CGDisplayMode::width(mode.as_deref()),
            CGDisplayMode::pixel_width(mode.as_deref()),
        );
        Display {
            bounds: points(CGDisplayBounds(id)),
            builtin: CGDisplayIsBuiltin(id),
            scale: (pixels_wide / points_wide.max(1)).max(1) as u32,
            title_bar,
        }
    };
    ids[..count as usize].iter().map(display).collect()
}

/// The process of the app in front.
pub fn front_pid() -> Option<u32> {
    autoreleasepool(|_| {
        let app = NSWorkspace::sharedWorkspace().frontmostApplication()?;
        u32::try_from(app.processIdentifier()).ok()
    })
}

fn describe(window: &Listed) -> Option<GameWindow> {
    let display = display_of(&window.bounds, &displays())?;
    let pid = u32::try_from(window.pid).ok()?;
    Some(GameWindow {
        hwnd: window.id as isize,
        pid,
        client: client(&window.bounds, &display),
        scale: display.scale,
        minimized: !window.on_screen || !on_display(&window.bounds, &display),
        foreground: front_pid() == Some(pid),
    })
}

/// Finds the game's window: the largest its app has, one on screen before any that isn't.
pub fn find_game_window() -> Option<GameWindow> {
    autoreleasepool(|_| {
        let windows = all_windows().into_iter().filter(|w| is_game(&w.owner));
        let largest = windows.max_by(|a, b| {
            let by_area = a.bounds.area().total_cmp(&b.bounds.area());
            a.on_screen.cmp(&b.on_screen).then(by_area)
        })?;
        describe(&largest)
    })
}

/// Re-reads a window found earlier by [`find_game_window`]: whether it still exists, is in front
/// or off screen, and where its client area is.
pub fn refresh_game_window(known: &GameWindow) -> Option<GameWindow> {
    autoreleasepool(|_| {
        let window = window(known.hwnd as CGWindowID)?;
        // An id used again could belong to another process by now.
        (u32::try_from(window.pid) == Ok(known.pid)).then(|| describe(&window))?
    })
}

/// [`find_game_window`], given the window it found last: while that one is still on screen, there's
/// no going through every window for it.
pub fn find_game_window_again(last: &GameWindow) -> Option<GameWindow> {
    refresh_game_window(last)
        .filter(|w| !w.minimized)
        .or_else(find_game_window)
}

/// Every app with a window on screen, by the name [`MAC_GAME_NAMES`] would need, and its largest
/// window's size in points: for finding what the game calls itself.
pub fn apps_on_screen() -> Vec<(String, f64, f64)> {
    let mut windows = all_windows();
    windows.retain(|w| w.on_screen && !w.owner.is_empty());
    windows.sort_by(|a, b| b.bounds.area().total_cmp(&a.bounds.area()));
    let mut apps: Vec<(String, f64, f64)> = Vec::new();
    for w in windows {
        if !apps.iter().any(|(name, ..)| *name == w.owner) {
            apps.push((w.owner, w.bounds.width, w.bounds.height));
        }
    }
    apps
}

/// One capture's frames, from the stream to the channel.
struct Handler {
    window: CGWindowID,
    config: CaptureConfig,
    tx: Sender<CapturedFrame>,
    buffers: Buffers,
    next: Option<Instant>,
    seq: u64,
    gaps: Gaps,
    watching: Option<Watching>,
    /// The watcher's copies: ScreenCaptureKit's pixels are blue first, and it takes them red first.
    whole: Buffers,
    /// The whole window's size in pixels, which the stream was started for.
    size: (u32, u32),
    /// The row of it the client area starts at.
    top: u32,
    looked: Instant,
}

/// The capture is over: the window closed, or changed in a way the stream can't follow.
struct Over(&'static str);

impl Handler {
    /// Looks at the window now and then: a stream keeps the size it was started with.
    fn look(&mut self) -> Result<(), Over> {
        if self.looked.elapsed() < LOOK_EVERY {
            return Ok(());
        }
        self.looked = Instant::now();
        let window = window(self.window).ok_or(Over("game window closed"))?;
        let display = display_of(&window.bounds, &displays()).ok_or(Over("no display"))?;
        if frame_size(&window.bounds, &display) != self.size {
            return Err(Over("the game window changed size"));
        }
        self.top = client_top(&window.bounds, &display);
        Ok(())
    }

    fn on_frame(&mut self, sample: &CMSampleBuffer) -> Result<(), Over> {
        let name = self.config.name;
        buddy_perf::count("capture.callback", name);
        self.look()?;
        if self.tx.is_full() {
            buddy_perf::count("capture.reader_busy", name);
        }
        if !complete(sample) {
            return Ok(());
        }
        let now = Instant::now();
        let resting = self.watching.as_ref().is_some_and(Watching::resting);
        if resting {
            self.gaps.rested();
        }
        let wanted =
            !resting && !self.tx.is_full() && due(&mut self.next, now, self.config.min_interval);
        let watched = self.watching.as_mut().is_some_and(|w| w.due(now));
        if !wanted && !watched {
            return Ok(());
        }
        let captured_at = SystemTime::now();
        // SAFETY: a sample buffer handed to us, whole.
        let Some(picture) = (unsafe { sample.image_buffer() }) else {
            return Ok(());
        };
        if wanted {
            self.gaps.handed_on(now);
            self.hand_on(&picture, captured_at)?;
        }
        if watched {
            self.gaps.looked();
            self.show(&picture, captured_at);
        }
        Ok(())
    }

    /// Copies the rows wanted and hands them to the consumer.
    fn hand_on(&mut self, picture: &CVPixelBuffer, captured_at: SystemTime) -> Result<(), Over> {
        let _span = buddy_perf::span_of("capture.frame", self.config.name);
        let width = self.size.0;
        let full_height = self.size.1.saturating_sub(self.top);
        let rows = self.config.rows.rows(width, full_height);
        let height = rows.end - rows.start;
        let copy = buddy_perf::span("capture.copy").size((width, height));
        let image = with_rows(
            picture,
            self.size,
            self.top + rows.start,
            height,
            |raw, pitch| self.buffers.unpadded_bgra(raw, width, height, pitch),
        );
        drop(copy);
        let Some(image) = image.flatten() else {
            return Ok(());
        };
        self.seq += 1;
        let captured = CapturedFrame {
            seq: self.seq,
            captured_at,
            image,
            top: rows.start,
            full_height,
        };
        match self.tx.try_send(captured) {
            Ok(()) | Err(TrySendError::Full(_)) => Ok(()),
            Err(TrySendError::Disconnected(_)) => Err(Over("nobody reads it")),
        }
    }

    /// Shows the watcher the whole client area.
    fn show(&mut self, picture: &CVPixelBuffer, captured_at: SystemTime) {
        let Some(watching) = &mut self.watching else {
            return;
        };
        let _span = buddy_perf::span("capture.look");
        let (width, height) = (self.size.0, self.size.1.saturating_sub(self.top));
        let copy = buddy_perf::span_of("capture.copy", "whole").size((width, height));
        let image = with_rows(picture, self.size, self.top, height, |raw, pitch| {
            self.whole.unpadded_bgra(raw, width, height, pitch)
        });
        drop(copy);
        if let Some(image) = image.flatten() {
            watching.show(RawFrame {
                pixels: image.as_raw(),
                pitch: width as usize * 4,
                width,
                height,
                captured_at,
            });
        }
    }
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

/// Hands `read` the rows of a picture from `top`, with how many bytes apart they start. `None`
/// when the picture isn't `size` big, or can't be read.
fn with_rows<T>(
    picture: &CVPixelBuffer,
    size: (u32, u32),
    top: u32,
    height: u32,
    read: impl FnOnce(&[u8], usize) -> T,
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
        let raw = unsafe {
            std::slice::from_raw_parts(base.add(top as usize * pitch), height as usize * pitch)
        };
        read(raw, pitch)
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

/// A running capture. Frames arrive on [`CaptureHandle::frames`]; dropping the handle or calling
/// [`CaptureHandle::stop`] ends the stream.
pub struct CaptureHandle {
    stream: Sendable<Retained<SCStream>>,
    /// The stream doesn't keep it.
    _output: Sendable<Retained<Output>>,
    slot: Slot,
    window: CGWindowID,
    frames: Receiver<CapturedFrame>,
}

impl CaptureHandle {
    pub fn frames(&self) -> &Receiver<CapturedFrame> {
        &self.frames
    }

    /// True once the capture has ended, for example because the game closed, which a stream of
    /// its window doesn't always say.
    pub fn is_finished(&self) -> bool {
        lock(&self.slot).is_none() || autoreleasepool(|_| window(self.window)).is_none()
    }

    pub fn stop(self) {}
}

impl Drop for CaptureHandle {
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

/// Starts capturing the game window.
pub fn start_capture(
    window: &GameWindow,
    config: CaptureConfig,
) -> Result<CaptureHandle, CaptureError> {
    if !allowed() {
        return Err(CaptureError::NotAllowed);
    }
    autoreleasepool(|_| start(window.hwnd as CGWindowID, config))
}

fn start(id: CGWindowID, config: CaptureConfig) -> Result<CaptureHandle, CaptureError> {
    let failed = |why: &str| CaptureError::Capture(why.to_owned());
    let target = shareable(id)?;
    let listed = window(id).ok_or_else(|| failed("the window closed"))?;
    let display = display_of(&listed.bounds, &displays()).ok_or_else(|| failed("no display"))?;
    let size = frame_size(&listed.bounds, &display);

    // Leave headroom for frames quantized to the display refresh. Only due ones are copied.
    let min_interval = config.min_interval / 2;
    let queue = DispatchQueue::new(
        &format!("buddy-grab-{}", config.name),
        DispatchQueueAttr::SERIAL,
    );
    // SAFETY: plain settings of an object of ours.
    let settings = unsafe {
        let s = SCStreamConfiguration::new();
        s.setWidth(size.0 as usize);
        s.setHeight(size.1 as usize);
        s.setMinimumFrameInterval(CMTime::with_seconds(min_interval.as_secs_f64(), 1_000_000));
        s.setPixelFormat(kCVPixelFormatType_32BGRA);
        // The colours the readers were made with, whatever the display's.
        s.setColorSpaceName(kCGColorSpaceSRGB);
        s.setCaptureResolution(SCCaptureResolutionType::Best);
        s.setShowsCursor(false);
        s.setIgnoreShadowsSingleWindow(true);
        s.setShouldBeOpaque(true);
        s
    };
    let (tx, frames) = bounded(1);
    let watching = config.watcher.clone().map(Watching::new);
    let slot: Slot = Arc::new(Mutex::new(Some(Handler {
        window: id,
        config,
        tx,
        buffers: Buffers::new(),
        next: None,
        seq: 0,
        gaps: Gaps::default(),
        watching,
        whole: Buffers::new(),
        size,
        top: client_top(&listed.bounds, &display),
        looked: Instant::now(),
    })));
    let output = Output::new(slot.clone());

    // SAFETY: the filter, the settings and the output are whole, and the output outlives the
    // stream: the handle holds both.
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
    let handle = CaptureHandle {
        stream: Sendable(stream),
        _output: Sendable(output),
        slot,
        window: id,
        frames,
    };
    let (started, is_started) = bounded(1);
    let done = RcBlock::new(move |error: *mut NSError| {
        // SAFETY: null, or an error that lives through this call.
        let why = unsafe { error.as_ref() }.map(|e| e.localizedDescription().to_string());
        let _ = started.try_send(why);
    });
    // SAFETY: the block takes what this passes it, on whichever thread.
    unsafe {
        handle
            .stream
            .0
            .startCaptureWithCompletionHandler(Some(&done))
    };
    match is_started.recv_timeout(ANSWER) {
        Ok(None) => Ok(handle),
        Ok(Some(why)) => Err(CaptureError::Capture(why)),
        Err(_) => Err(failed("the capture didn't start")),
    }
}
