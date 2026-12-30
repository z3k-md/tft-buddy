use std::ffi::c_void;
use std::mem::size_of;
use std::time::{Duration, Instant, SystemTime};

use crate::buffers::Buffers;
use crate::pace::due;
use crate::session::{GpuFrame, Next, Session};
use crate::watch::{Gaps, Watching, quick_to_read};
use crate::{
    CaptureConfig, CaptureError, CapturedFrame, GAME_EXE, GAME_WINDOW_CLASS, GAME_WINDOW_TITLE,
    GameWindow, RawFrame, Rect,
};
use crossbeam_channel::{Receiver, Sender, TrySendError};
use windows::Win32::Foundation::{HWND, LPARAM, POINT, RECT};
use windows::Win32::Graphics::Dwm::{DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute};
use windows::Win32::Graphics::Gdi::ClientToScreen;
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetClassNameW, GetClientRect, GetForegroundWindow, GetWindowTextW,
    GetWindowThreadProcessId, IsIconic, IsWindow, IsWindowVisible,
};
use windows::core::{BOOL, Owned};

/// Finds the visible TFT game window. Matching uses the window class and title, then confirms the
/// owning executable's name from a process-list snapshot, which never opens the game process.
pub fn find_game_window() -> Option<GameWindow> {
    let mut candidates: Vec<HWND> = Vec::new();
    unsafe {
        let _ = EnumWindows(
            Some(collect_candidate),
            LPARAM(&mut candidates as *mut Vec<HWND> as isize),
        );
    }
    candidates.into_iter().find_map(|hwnd| {
        let mut pid = 0u32;
        unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
        if pid == 0 || !exe_name(pid).is_some_and(|name| name.eq_ignore_ascii_case(GAME_EXE)) {
            return None;
        }
        describe(hwnd, pid)
    })
}

unsafe extern "system" fn collect_candidate(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let out = unsafe { &mut *(lparam.0 as *mut Vec<HWND>) };
    if looks_like_the_game(hwnd) {
        out.push(hwnd);
    }
    BOOL(1)
}

/// A window on screen with the game's class and title.
fn looks_like_the_game(hwnd: HWND) -> bool {
    unsafe { IsWindowVisible(hwnd) }.as_bool()
        && window_class(hwnd) == GAME_WINDOW_CLASS
        && window_title(hwnd).trim() == GAME_WINDOW_TITLE
}

fn window_class(hwnd: HWND) -> String {
    let mut buf = [0u16; 128];
    let len = unsafe { GetClassNameW(hwnd, &mut buf) };
    String::from_utf16_lossy(&buf[..len.max(0) as usize])
}

fn window_title(hwnd: HWND) -> String {
    let mut buf = [0u16; 128];
    let len = unsafe { GetWindowTextW(hwnd, &mut buf) };
    String::from_utf16_lossy(&buf[..len.max(0) as usize])
}

/// The executable name for a process id, read from a Toolhelp snapshot of the process list.
fn exe_name(pid: u32) -> Option<String> {
    unsafe {
        let snapshot = Owned::new(CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0).ok()?);
        let mut entry = PROCESSENTRY32W {
            dwSize: size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut more = Process32FirstW(*snapshot, &mut entry);
        while more.is_ok() {
            if entry.th32ProcessID == pid {
                let len = entry
                    .szExeFile
                    .iter()
                    .position(|&c| c == 0)
                    .unwrap_or(entry.szExeFile.len());
                return Some(String::from_utf16_lossy(&entry.szExeFile[..len]));
            }
            more = Process32NextW(*snapshot, &mut entry);
        }
    }
    None
}

/// Re-reads a window found earlier by [`find_game_window`]: whether it still exists, has focus
/// or is minimized, and where its client area is. Cheap enough to call many times a second;
/// it checks one window handle instead of enumerating every window.
pub fn refresh_game_window(window: &GameWindow) -> Option<GameWindow> {
    let hwnd = HWND(window.hwnd as *mut c_void);
    if !unsafe { IsWindow(Some(hwnd)) }.as_bool() {
        return None;
    }
    // A recycled handle could belong to another process by now.
    let mut pid = 0u32;
    unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
    if pid != window.pid {
        return None;
    }
    describe(hwnd, pid)
}

/// [`find_game_window`], given the window it found last: while that one is still the game's, there's
/// no going through every window and process for it.
pub fn find_game_window_again(last: &GameWindow) -> Option<GameWindow> {
    refresh_game_window(last)
        .filter(|w| looks_like_the_game(HWND(w.hwnd as *mut c_void)))
        .or_else(find_game_window)
}

fn describe(hwnd: HWND, pid: u32) -> Option<GameWindow> {
    let client = client_rect(hwnd)?;
    Some(GameWindow {
        hwnd: hwnd.0 as isize,
        pid,
        client,
        scale: 1,
        minimized: unsafe { IsIconic(hwnd) }.as_bool(),
        foreground: unsafe { GetForegroundWindow() } == hwnd,
    })
}

/// The client area in physical screen pixels.
fn client_rect(hwnd: HWND) -> Option<Rect> {
    let mut rect = RECT::default();
    unsafe { GetClientRect(hwnd, &mut rect) }.ok()?;
    let mut origin = POINT { x: 0, y: 0 };
    if !unsafe { ClientToScreen(hwnd, &mut origin) }.as_bool() {
        return None;
    }
    Some(Rect {
        x: origin.x,
        y: origin.y,
        width: (rect.right - rect.left).max(0) as u32,
        height: (rect.bottom - rect.top).max(0) as u32,
    })
}

/// Window capture covers the window's extended frame bounds, which include any title bar and
/// borders. This returns where the client area sits inside that captured image.
fn client_crop(hwnd: HWND, frame_width: u32, frame_height: u32) -> Option<(u32, u32, u32, u32)> {
    let client = client_rect(hwnd)?;
    let mut bounds = RECT::default();
    unsafe {
        DwmGetWindowAttribute(
            hwnd,
            DWMWA_EXTENDED_FRAME_BOUNDS,
            &mut bounds as *mut RECT as *mut c_void,
            size_of::<RECT>() as u32,
        )
    }
    .ok()?;
    crate::client_in_frame(
        (client.x - bounds.left, client.y - bounds.top),
        (client.width, client.height),
        (frame_width, frame_height),
    )
}

/// One capture's frames, from the GPU to the channel.
struct Handler {
    hwnd: isize,
    config: CaptureConfig,
    tx: Sender<CapturedFrame>,
    buffers: Buffers,
    next: Option<Instant>,
    seq: u64,
    gaps: Gaps,
    watching: Option<Watching>,
    /// Whether the watcher can look at frames where they are mapped; told by the first.
    in_place: Option<bool>,
    /// Its copies, where it can't.
    whole: Buffers,
}

impl Handler {
    fn on_frame(&mut self, frame: GpuFrame<'_>) -> Result<Next, CaptureError> {
        let wanted = self.take(frame)?;
        // Asked again: what the frame showed may have changed it.
        Ok(match wanted {
            true => Next::Go(self.apart()),
            false => Next::Stop,
        })
    }

    /// How far apart the capture's frames are to come. Leaves headroom for frames quantized to the
    /// display refresh: only due ones are copied.
    fn apart(&self) -> Duration {
        let resting = self.watching.as_ref().filter(|w| w.resting());
        resting.map_or(self.config.min_interval, Watching::interval) / 2
    }

    /// Hands on what's due of a frame. False once nobody takes them.
    fn take(&mut self, mut frame: GpuFrame<'_>) -> Result<bool, CaptureError> {
        let name = self.config.name;
        buddy_perf::count("capture.callback", name);
        if self.tx.is_full() {
            buddy_perf::count("capture.reader_busy", name);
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
            return Ok(true);
        }
        let captured_at = SystemTime::now();
        let hwnd = HWND(self.hwnd as *mut c_void);
        let Some(client) = client_crop(hwnd, frame.width, frame.height) else {
            return Ok(true);
        };
        if wanted {
            self.gaps.handed_on(now);
            if !self.hand_on(&mut frame, client, captured_at)? {
                return Ok(false);
            }
        }
        if watched {
            self.gaps.looked();
            self.show(&mut frame, client, captured_at)?;
        }
        Ok(true)
    }

    /// Copies the rows wanted off the GPU and hands them to the consumer. False once it's gone.
    fn hand_on(
        &mut self,
        frame: &mut GpuFrame<'_>,
        (left, top, right, bottom): (u32, u32, u32, u32),
        captured_at: SystemTime,
    ) -> Result<bool, CaptureError> {
        let name = self.config.name;
        let _span = buddy_perf::span_of("capture.frame", name);
        // Only the rows wanted leave the GPU.
        let full_height = bottom - top;
        let rows = self.config.rows.rows(right - left, full_height);
        let (width, height) = (right - left, rows.end - rows.start);
        let area = (left, top + rows.start, right, top + rows.end);
        // The copy off the GPU, and the wait for it.
        let copy = buddy_perf::span("capture.copy").size((width, height));
        let image = frame
            .read(area, |mapped| {
                drop(copy);
                let _unpad = buddy_perf::span("capture.unpad");
                self.buffers
                    .unpadded(mapped.raw, width, height, mapped.pitch)
            })
            .map_err(|e| CaptureError::Capture(e.to_string()))?;
        let Some(image) = image else {
            return Ok(true);
        };

        self.seq += 1;
        let captured = CapturedFrame {
            seq: self.seq,
            captured_at,
            image,
            top: rows.start,
            full_height,
        };
        Ok(match self.tx.try_send(captured) {
            Ok(()) | Err(TrySendError::Full(_)) => true,
            Err(TrySendError::Disconnected(_)) => false,
        })
    }

    /// Shows the watcher the whole client area, in place.
    fn show(
        &mut self,
        frame: &mut GpuFrame<'_>,
        area: (u32, u32, u32, u32),
        captured_at: SystemTime,
    ) -> Result<(), CaptureError> {
        let Some(watching) = &mut self.watching else {
            return Ok(());
        };
        let _span = buddy_perf::span("capture.look");
        let (width, height) = (area.2 - area.0, area.3 - area.1);
        let copy = buddy_perf::span_of("capture.copy", "whole").size((width, height));
        frame
            .read(area, |mapped| {
                drop(copy);
                let raw = |pixels, pitch| RawFrame {
                    pixels,
                    pitch,
                    width,
                    height,
                    captured_at,
                };
                let in_place = *self.in_place.get_or_insert_with(|| {
                    let quick = quick_to_read(mapped.raw);
                    if !quick {
                        log::info!("frames are copied to be read: the graphics driver's are slow");
                    }
                    quick
                });
                if in_place {
                    return watching.show(raw(mapped.raw, mapped.pitch));
                }
                let copied = {
                    let _span = buddy_perf::span("capture.unpad");
                    self.whole.unpadded(mapped.raw, width, height, mapped.pitch)
                };
                if let Some(copied) = copied {
                    watching.show(raw(copied.as_raw(), width as usize * 4));
                }
            })
            .map_err(|e| CaptureError::Capture(e.to_string()))
    }
}

/// A running capture. Frames arrive on [`CaptureHandle::frames`]; dropping the handle or calling
/// [`CaptureHandle::stop`] ends the capture session.
pub struct CaptureHandle {
    session: Session,
    frames: Receiver<CapturedFrame>,
}

impl CaptureHandle {
    pub fn frames(&self) -> &Receiver<CapturedFrame> {
        &self.frames
    }

    /// True once the capture thread has ended, for example because the game closed.
    pub fn is_finished(&self) -> bool {
        self.session.is_finished()
    }

    pub fn stop(self) {}
}

/// Starts capturing the game window on a background thread.
pub fn start_capture(
    window: &GameWindow,
    config: CaptureConfig,
) -> Result<CaptureHandle, CaptureError> {
    let (tx, frames) = crossbeam_channel::bounded(1);
    let thread = format!("buddy-grab-{}", config.name);
    let watching = config.watcher.clone().map(Watching::new);
    let mut handler = Handler {
        hwnd: window.hwnd,
        config,
        tx,
        buffers: Buffers::new(),
        next: None,
        seq: 0,
        gaps: Gaps::default(),
        watching,
        in_place: None,
        whole: Buffers::new(),
    };
    let apart = handler.apart();
    let session = Session::start(thread, window.hwnd, apart, move |frame| {
        handler.on_frame(frame)
    })
    .map_err(CaptureError::Capture)?;
    Ok(CaptureHandle { session, frames })
}

#[cfg(test)]
mod tests {
    use super::exe_name;

    #[test]
    fn a_process_is_named_by_its_executable() {
        let exe = std::env::current_exe().unwrap();
        let name = exe.file_name().unwrap().to_string_lossy().into_owned();
        assert_eq!(exe_name(std::process::id()), Some(name));
        // Process ids are multiples of four.
        assert_eq!(exe_name(u32::MAX), None);
    }
}
