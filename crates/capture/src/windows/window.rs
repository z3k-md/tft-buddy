//! Finding the game's window, and where its client area is, without opening its process
//! (docs/compliance.md).

use std::ffi::c_void;
use std::mem::size_of;

use windows::Win32::Foundation::{HWND, LPARAM, POINT, RECT};
use windows::Win32::Graphics::Dwm::{DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute};
use windows::Win32::Graphics::Gdi::ClientToScreen;
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetClassNameW, GetClientRect, GetForegroundWindow, GetWindowTextW,
    GetWindowThreadProcessId, IsIconic, IsWindowVisible,
};
use windows::core::{BOOL, Owned};

use crate::{ClientRect, GameWindow};

/// The executable the standalone Unreal TFT client runs as.
const GAME_EXE: &str = "TFTClient-Win64-Shipping.exe";
/// Window class Unreal Engine gives its top-level game window.
const GAME_WINDOW_CLASS: &str = "UnrealWindow";
/// Title of the game window, ignoring the trailing spaces the client pads it with.
const GAME_WINDOW_TITLE: &str = "TFT";

pub fn handle(hwnd: isize) -> HWND {
    HWND(hwnd as *mut c_void)
}

/// Finds the visible TFT game window. Matching uses the window class and title, then confirms the
/// owning executable's name from a process-list snapshot, which never opens the game process.
pub fn find_game_window() -> Option<GameWindow> {
    let mut candidates: Vec<HWND> = Vec::new();
    // SAFETY: the callback gets the list while this call lasts, and nothing else has it.
    unsafe {
        let _ = EnumWindows(
            Some(collect_candidate),
            LPARAM(&raw mut candidates as isize),
        );
    }
    candidates.into_iter().find_map(|hwnd| {
        let pid = owner(hwnd)?;
        exe_name(pid)?
            .eq_ignore_ascii_case(GAME_EXE)
            .then(|| describe(hwnd, pid))?
    })
}

unsafe extern "system" fn collect_candidate(hwnd: HWND, candidates: LPARAM) -> BOOL {
    // SAFETY: the list `find_game_window` passed.
    let candidates = unsafe { &mut *(candidates.0 as *mut Vec<HWND>) };
    if looks_like_the_game(hwnd) {
        candidates.push(hwnd);
    }
    BOOL(1)
}

// Below, any handle may be asked about: a window that's gone is an error or an empty answer.

/// A window on screen with the game's class and title.
fn looks_like_the_game(hwnd: HWND) -> bool {
    // SAFETY: every buffer is a local, passed with its length.
    unsafe {
        IsWindowVisible(hwnd).as_bool()
            && text(|buf| GetClassNameW(hwnd, buf)) == GAME_WINDOW_CLASS
            && text(|buf| GetWindowTextW(hwnd, buf)).trim() == GAME_WINDOW_TITLE
    }
}

fn text(read: impl FnOnce(&mut [u16]) -> i32) -> String {
    let mut buf = [0; 128];
    let len = read(&mut buf);
    String::from_utf16_lossy(&buf[..len.max(0) as usize])
}

/// The process a window belongs to; `None` once it's gone.
fn owner(hwnd: HWND) -> Option<u32> {
    let mut pid = 0;
    // SAFETY: the out pointer is to a local.
    unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
    (pid != 0).then_some(pid)
}

/// The executable name for a process id, read from a Toolhelp snapshot of the process list.
fn exe_name(pid: u32) -> Option<String> {
    let mut entry = PROCESSENTRY32W {
        dwSize: size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };
    // SAFETY: the snapshot is closed by `Owned`, and the entry is a local that says its size.
    unsafe {
        let snapshot = Owned::new(CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0).ok()?);
        Process32FirstW(*snapshot, &mut entry).ok()?;
        while entry.th32ProcessID != pid {
            Process32NextW(*snapshot, &mut entry).ok()?;
        }
    }
    let name = entry.szExeFile.split(|&c| c == 0).next()?;
    Some(String::from_utf16_lossy(name))
}

/// Re-reads a window found earlier by [`find_game_window`]: whether it still exists, has focus
/// or is minimized, and where its client area is. Cheap enough to call many times a second;
/// it checks one window handle instead of enumerating every window.
pub fn refresh_game_window(window: &GameWindow) -> Option<GameWindow> {
    let hwnd = handle(window.hwnd);
    // A recycled handle could belong to another process by now.
    let pid = owner(hwnd).filter(|&pid| pid == window.pid)?;
    describe(hwnd, pid)
}

/// [`find_game_window`], given the window it found last: while that one is still the game's, there's
/// no going through every window and process for it.
pub fn find_game_window_again(last: &GameWindow) -> Option<GameWindow> {
    refresh_game_window(last)
        .filter(|w| looks_like_the_game(handle(w.hwnd)))
        .or_else(find_game_window)
}

fn describe(hwnd: HWND, pid: u32) -> Option<GameWindow> {
    let client = client_rect(hwnd)?;
    // SAFETY: no pointers.
    let (minimized, front) = unsafe { (IsIconic(hwnd).as_bool(), GetForegroundWindow()) };
    Some(GameWindow {
        hwnd: hwnd.0 as isize,
        pid,
        client,
        scale: 1,
        minimized,
        foreground: front == hwnd,
    })
}

/// The client area in physical screen pixels.
fn client_rect(hwnd: HWND) -> Option<ClientRect> {
    let mut rect = RECT::default();
    let mut origin = POINT::default();
    // SAFETY: both out pointers are to locals.
    unsafe {
        GetClientRect(hwnd, &mut rect).ok()?;
        ClientToScreen(hwnd, &mut origin).ok().ok()?;
    }
    Some(ClientRect {
        x: origin.x,
        y: origin.y,
        width: (rect.right - rect.left).max(0) as u32,
        height: (rect.bottom - rect.top).max(0) as u32,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Area {
    pub left: u32,
    pub top: u32,
    pub width: u32,
    pub height: u32,
}

/// Where the client area is in a frame of the window, which covers its extended frame bounds: any
/// title bar and borders too.
pub fn client_in(hwnd: isize, frame: (u32, u32)) -> Option<Area> {
    let hwnd = handle(hwnd);
    let client = client_rect(hwnd)?;
    let mut bounds = RECT::default();
    // SAFETY: the out pointer is to a local of the size given.
    unsafe {
        DwmGetWindowAttribute(
            hwnd,
            DWMWA_EXTENDED_FRAME_BOUNDS,
            (&raw mut bounds).cast(),
            size_of::<RECT>() as u32,
        )
    }
    .ok()?;
    cut(
        (client.x - bounds.left, client.y - bounds.top),
        (client.width, client.height),
        frame,
    )
}

/// What of an area `size` big, starting `offset` pixels into a frame `frame` big, is in it. Both
/// ends are clipped, so a client area starting left of or above the frame (mid-resize, the frame and
/// the window disagree) is cut, not shifted.
fn cut(offset: (i32, i32), size: (u32, u32), frame: (u32, u32)) -> Option<Area> {
    let span = |start: i32, len: u32, limit: u32| {
        let inside = |at: i64| at.clamp(0, i64::from(limit)) as u32;
        let from = inside(start.into());
        let to = inside(i64::from(start) + i64::from(len));
        (to > from).then_some((from, to - from))
    };
    let (left, width) = span(offset.0, size.0, frame.0)?;
    let (top, height) = span(offset.1, size.1, frame.1)?;
    Some(Area {
        left,
        top,
        width,
        height,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_process_is_named_by_its_executable() {
        let exe = std::env::current_exe().unwrap();
        let name = exe.file_name().unwrap().to_string_lossy().into_owned();
        assert_eq!(exe_name(std::process::id()), Some(name));
        // Process ids are multiples of four.
        assert_eq!(exe_name(u32::MAX), None);
    }

    #[test]
    fn the_client_area_is_cut_at_both_ends_not_shifted() {
        let area = |left, top, width, height| {
            Some(Area {
                left,
                top,
                width,
                height,
            })
        };
        assert_eq!(
            cut((8, 31), (1920, 1080), (1936, 1119)),
            area(8, 31, 1920, 1080)
        );
        // Starting left of and above the frame: cut there, not moved into it.
        assert_eq!(cut((-10, -5), (100, 50), (200, 200)), area(0, 0, 90, 45));
        // Running past the frame (it hasn't caught up with a resize yet): cut at its edge.
        assert_eq!(cut((8, 8), (300, 300), (200, 200)), area(8, 8, 192, 192));
        assert_eq!(cut((-200, 0), (100, 50), (200, 200)), None);
        assert_eq!(cut((250, 0), (100, 50), (200, 200)), None);
        assert_eq!(cut((0, 0), (0, 50), (200, 200)), None);
    }
}
