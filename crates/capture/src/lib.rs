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

use crossbeam_channel::Receiver;
use serde::Serialize;
use ts_rs::TS;

mod buffers;
#[cfg_attr(not(any(windows, target_os = "macos")), allow(dead_code))]
mod outlet;
mod pace;
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
mod points;
#[cfg(windows)]
#[path = "windows/mod.rs"]
mod system;
#[cfg(target_os = "macos")]
#[path = "macos/mod.rs"]
mod system;
#[cfg(not(any(windows, target_os = "macos")))]
#[path = "elsewhere.rs"]
mod system;
mod watch;

pub use buffers::{FrameImage, Pixels};
#[cfg(target_os = "macos")]
pub use system::{apps_on_screen, front_pid, put_over_game};
pub use system::{find_game_window, find_game_window_again, refresh_game_window};

/// The game window, identified without opening the game process.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameWindow {
    /// The window's handle, as an integer so the struct can cross threads; on a Mac, the window
    /// server's id for it.
    pub id: isize,
    pub pid: u32,
    pub client: ClientRect,
    /// Screen pixels to a unit the system places windows in: 1 on Windows, 2 on a Retina display.
    pub scale: u32,
    /// Minimized, or on a Mac also on a Space that isn't showing.
    pub minimized: bool,
    pub foreground: bool,
}

/// The game's client area in physical screen pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, TS)]
pub struct ClientRect {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

/// One captured frame of the game's client area.
#[derive(Debug)]
pub struct CapturedFrame {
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

/// A frame's time in Unix ms.
pub fn unix_ms(at: SystemTime) -> u64 {
    at.duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

/// Looks at whole frames where the capture has them: most of a frame isn't worth a copy. The
/// capture waits for it, so it's quick, and gets the frame after the consumer has its rows.
pub trait Watcher: Send + Sync {
    /// Asked again for each frame.
    fn wants(&self) -> Wants;
    /// `frame` is the whole client area, captured at `t_ms`, Unix ms.
    fn see(&self, frame: Pixels<'_>, t_ms: u64);
}

/// Which of the frames to come a [`Watcher`] wants.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Wants {
    /// Target spacing of the frames it sees.
    pub interval: Duration,
    /// Those are all that's wanted for now: the consumer gets none.
    pub resting: bool,
}

/// How to capture. One frame at a time waits for the consumer; newer ones are dropped while it does.
#[derive(Clone)]
pub struct CaptureConfig {
    /// What the performance log calls this capture.
    pub name: &'static str,
    /// Target spacing. Capture skips early frames before the GPU copy and absorbs timing jitter.
    pub min_interval: Duration,
    /// The rows to copy off the GPU, given the client area's width and height: a reader that needs
    /// only a band of the screen saves copying the rest.
    pub rows: fn(u32, u32) -> Range<u32>,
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

/// A running capture. Dropping it ends it.
pub struct CaptureHandle {
    session: system::Session,
    frames: Receiver<CapturedFrame>,
}

impl CaptureHandle {
    pub fn frames(&self) -> &Receiver<CapturedFrame> {
        &self.frames
    }

    /// True once the capture has ended, for example because the game closed.
    pub fn is_finished(&self) -> bool {
        self.session.is_finished()
    }
}

/// Starts capturing the game window in the background.
pub fn start_capture(
    window: &GameWindow,
    config: CaptureConfig,
) -> Result<CaptureHandle, CaptureError> {
    let (outlet, frames) = outlet::Outlet::new(config);
    let session = system::start(window, outlet)?;
    Ok(CaptureHandle { session, frames })
}
