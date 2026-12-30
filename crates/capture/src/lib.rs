//! Finding the TFT window and reading its pixels.
//!
//! Everything here goes through the same public operating-system APIs a streaming or screen
//! recording app uses: window enumeration and, on Windows, a process-list snapshot and Windows
//! Graphics Capture; on a Mac, ScreenCaptureKit.
//! The game process is never opened, read, injected into or sent input. See docs/compliance.md
//! for the rules this crate keeps.

use std::ops::Range;
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

mod buffers;
#[cfg(target_os = "macos")]
mod macos_impl;
#[cfg_attr(not(any(windows, target_os = "macos")), allow(dead_code))]
mod pace;
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
mod points;
#[cfg(windows)]
mod session;
#[cfg_attr(not(any(windows, target_os = "macos")), allow(dead_code))]
mod watch;
#[cfg(windows)]
mod windows_impl;

pub use buffers::FrameImage;

#[cfg(not(any(windows, target_os = "macos")))]
pub use elsewhere::{
    CaptureHandle, find_game_window, find_game_window_again, refresh_game_window, start_capture,
};
#[cfg(target_os = "macos")]
pub use macos_impl::{
    CaptureHandle, apps_on_screen, find_game_window, find_game_window_again, front_pid,
    refresh_game_window, start_capture,
};
#[cfg(windows)]
pub use windows_impl::{
    CaptureHandle, find_game_window, find_game_window_again, refresh_game_window, start_capture,
};

/// The executable the standalone Unreal TFT client runs as.
pub const GAME_EXE: &str = "TFTClient-Win64-Shipping.exe";
/// Window class Unreal Engine gives its top-level game window.
pub const GAME_WINDOW_CLASS: &str = "UnrealWindow";
/// Title of the game window, ignoring the trailing spaces the client pads it with.
pub const GAME_WINDOW_TITLE: &str = "TFT";
/// What the game's app may be called on a Mac. `TFTClient-Mac-Shipping` is what it calls itself; the
/// others are for a client that changes that. The `apps` example lists what's on screen.
pub const MAC_GAME_NAMES: [&str; 4] = [
    "TFT",
    "Teamfight Tactics",
    "TFTClient",
    "TFTClient-Mac-Shipping",
];

/// The game window, identified without opening the game process.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameWindow {
    /// Raw window handle, kept as an integer so the struct can cross threads; on a Mac, the
    /// window server's id for the window.
    pub hwnd: isize,
    pub pid: u32,
    /// Client area in physical screen pixels.
    pub client: Rect,
    /// Screen pixels to a unit the system places windows in: 1 on Windows, 2 on a Retina display.
    pub scale: u32,
    /// Minimized, or on a Mac also on a Space that isn't showing.
    pub minimized: bool,
    pub foreground: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

/// One captured frame of the game's client area.
#[derive(Debug)]
pub struct CapturedFrame {
    /// Increments for every frame this capture delivered.
    pub seq: u64,
    pub captured_at: SystemTime,
    /// The rows [`CaptureConfig::rows`] picked: the whole client area, or a band of it.
    pub image: FrameImage,
    /// The client-area row `image` starts at; 0 for a whole frame.
    pub top: u32,
    /// The client area's height, which `image` is a band of when it is shorter.
    pub full_height: u32,
}

impl CapturedFrame {
    /// When it was captured, Unix ms: what frames and all that's read off them are ordered by.
    pub fn t_ms(&self) -> u64 {
        unix_ms(self.captured_at)
    }
}

fn unix_ms(at: SystemTime) -> u64 {
    at.duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

/// Picks which rows of each frame to copy off the GPU, given the client area's width and
/// height: a reader that needs only a band of the screen saves copying the rest.
#[derive(Clone)]
pub struct RowPicker(Arc<dyn Fn(u32, u32) -> Range<u32> + Send + Sync>);

impl RowPicker {
    pub fn new(pick: impl Fn(u32, u32) -> Range<u32> + Send + Sync + 'static) -> Self {
        Self(Arc::new(pick))
    }

    /// The rows to copy, clamped to the frame; the whole frame when the pick is empty.
    pub fn rows(&self, width: u32, height: u32) -> Range<u32> {
        let r = (self.0)(width, height);
        let (start, end) = (r.start.min(height), r.end.min(height));
        if start < end { start..end } else { 0..height }
    }
}

/// Where a client area `size` big, starting `offset` pixels into a captured frame `frame` big,
/// lies in that frame: the intersection of the two as (left, top, right, bottom), or `None` when
/// they don't overlap. Both ends are clipped, so a client area starting left of or above the
/// frame (mid-resize, the frame and the window disagree) is cut, not shifted.
pub fn client_in_frame(
    offset: (i32, i32),
    size: (u32, u32),
    frame: (u32, u32),
) -> Option<(u32, u32, u32, u32)> {
    let span = |start: i32, len: u32, limit: u32| -> Option<(u32, u32)> {
        let (a, b) = (i64::from(start), i64::from(start) + i64::from(len));
        let (a, b) = (a.clamp(0, i64::from(limit)), b.clamp(0, i64::from(limit)));
        (b > a).then_some((a as u32, b as u32))
    };
    let (left, right) = span(offset.0, size.0, frame.0)?;
    let (top, bottom) = span(offset.1, size.1, frame.1)?;
    Some((left, top, right, bottom))
}

/// A whole frame of the client area, still in the capture's own memory.
pub struct RawFrame<'a> {
    /// Rows of RGBA pixels, `pitch` bytes apart.
    pub pixels: &'a [u8],
    pub pitch: usize,
    pub width: u32,
    pub height: u32,
    pub captured_at: SystemTime,
}

impl RawFrame<'_> {
    /// When it was captured, Unix ms.
    pub fn t_ms(&self) -> u64 {
        unix_ms(self.captured_at)
    }
}

/// Looks at whole frames where the capture has them: most of a frame isn't worth a copy. The
/// capture waits for it, so it's quick, and gets the frame after the consumer has its rows.
pub trait Watcher: Send + Sync {
    /// Target spacing of the frames it sees: asked again for each.
    fn interval(&self) -> Duration;
    /// Whether the frames it sees are all that's wanted for now: the consumer gets none.
    fn resting(&self) -> bool {
        false
    }
    fn see(&self, frame: RawFrame<'_>);
}

/// How to capture. One frame at a time waits for the consumer; newer ones are dropped while it does.
#[derive(Clone)]
pub struct CaptureConfig {
    /// What the performance log calls this capture.
    pub name: &'static str,
    /// Target spacing. Capture skips early frames before the GPU copy and absorbs timing jitter.
    pub min_interval: Duration,
    /// The rows to copy from each frame.
    pub rows: RowPicker,
    /// Sees whole frames too, at a pace of its own.
    pub watcher: Option<Arc<dyn Watcher>>,
}

#[derive(Debug, thiserror::Error)]
pub enum CaptureError {
    #[cfg(not(any(windows, target_os = "macos")))]
    #[error("screen capture is only implemented on Windows and macOS")]
    Unsupported,
    /// The player hasn't given the app macOS's Screen Recording permission.
    #[error("macOS doesn't allow TFT Buddy to record the screen")]
    NotAllowed,
    #[error("capture failed: {0}")]
    Capture(String),
}

/// Elsewhere (Linux, for development) the game is never found.
#[cfg(not(any(windows, target_os = "macos")))]
mod elsewhere {
    use crossbeam_channel::Receiver;

    use crate::{CaptureConfig, CaptureError, CapturedFrame, GameWindow};

    pub struct CaptureHandle {
        frames: Receiver<CapturedFrame>,
    }

    impl CaptureHandle {
        pub fn frames(&self) -> &Receiver<CapturedFrame> {
            &self.frames
        }

        pub fn is_finished(&self) -> bool {
            true
        }

        pub fn stop(self) {}
    }

    pub fn find_game_window() -> Option<GameWindow> {
        None
    }

    pub fn refresh_game_window(_: &GameWindow) -> Option<GameWindow> {
        None
    }

    pub fn find_game_window_again(_: &GameWindow) -> Option<GameWindow> {
        None
    }

    pub fn start_capture(_: &GameWindow, _: CaptureConfig) -> Result<CaptureHandle, CaptureError> {
        Err(CaptureError::Unsupported)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_client_area_is_cut_at_both_ends_not_shifted() {
        assert_eq!(
            client_in_frame((8, 31), (1920, 1080), (1936, 1119)),
            Some((8, 31, 1928, 1111))
        );
        // Starting left of and above the frame: cut there, not moved into it.
        assert_eq!(
            client_in_frame((-10, -5), (100, 50), (200, 200)),
            Some((0, 0, 90, 45))
        );
        // Running past the frame (it hasn't caught up with a resize yet): cut at its edge.
        assert_eq!(
            client_in_frame((8, 8), (300, 300), (200, 200)),
            Some((8, 8, 200, 200))
        );
        assert_eq!(client_in_frame((-200, 0), (100, 50), (200, 200)), None);
        assert_eq!(client_in_frame((250, 0), (100, 50), (200, 200)), None);
        assert_eq!(client_in_frame((0, 0), (0, 50), (200, 200)), None);
    }

    #[test]
    fn rows_are_clamped_and_an_empty_pick_means_the_whole_frame() {
        let band = RowPicker::new(|_, h| h - 100..h + 50);
        assert_eq!(band.rows(1920, 1080), 980..1080);
        let empty = RowPicker::new(|_, _| 10..10);
        assert_eq!(empty.rows(1920, 1080), 0..1080);
    }
}
