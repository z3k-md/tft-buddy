//! The native side of the windows over the game: how they're built, and the bare popup each but the
//! panel becomes. A popup is never activated, stays out of the taskbar and Alt+Tab, and is placed
//! and hidden straight through Windows, so Tauri still believes it hidden. And which window has the
//! keyboard: the panel takes it over the game and hands it back when it closes.
//!
//! Window management only (`SetWindowPos`, `ShowWindow`, `SetForegroundWindow`, and what stands in
//! for them on a Mac, `native_window/macos.rs`): nothing here sends input to the game
//! (docs/compliance.md).

use std::sync::Mutex;
use std::sync::atomic::{AtomicIsize, Ordering};

/// Where a window is on screen, in physical pixels, or a part of it in its own.
pub use buddy_capture::ClientRect as Rect;
use tauri::{AppHandle, WebviewUrl, WebviewWindowBuilder, Wry};

use crate::locks::lock;

/// A window for the view its label names (src/main.ts): frameless, transparent, topmost and out of
/// the taskbar, made hidden and unfocused.
pub fn floating<'a>(
    app: &'a AppHandle,
    label: &str,
    title: &str,
) -> WebviewWindowBuilder<'a, Wry, AppHandle> {
    WebviewWindowBuilder::new(
        app,
        label,
        WebviewUrl::App(format!("index.html?view={label}").into()),
    )
    .title(title)
    .transparent(true)
    .background_color(tauri::window::Color(0, 0, 0, 0))
    .decorations(false)
    .shadow(false)
    .always_on_top(true)
    .skip_taskbar(true)
    .resizable(false)
    .focused(false)
    // A Mac otherwise spends the first click on a window without the keyboard on giving it that.
    .accept_first_mouse(true)
    .visible(false)
}

/// The game's client area: a window that [`keep_drags_inside`] stays in it as it's dragged.
static DRAG_AREA: Mutex<Option<Rect>> = Mutex::new(None);
/// The window being dragged, of those that [`keep_drags_inside`]; 0 for none.
static DRAGGED: AtomicIsize = AtomicIsize::new(0);

/// The game's client area now, if it's open.
pub fn set_drag_area(area: Option<Rect>) {
    *lock(&DRAG_AREA) = area;
}

/// The player is dragging this window. Nothing may place it meanwhile: it would jump between there
/// and the pointer.
pub fn dragging(raw: isize) -> bool {
    raw != 0 && DRAGGED.load(Ordering::SeqCst) == raw && native::still_dragged()
}

/// This rect moved the least that puts it inside `area`; against its top-left when it's larger.
#[cfg_attr(not(windows), allow(dead_code))]
fn inside(rect: Rect, area: Rect) -> Rect {
    let fit = |at: i32, size: u32, start: i32, room: u32| {
        at.min(start + room as i32 - size as i32).max(start)
    };
    Rect {
        x: fit(rect.x, rect.width, area.x, area.width),
        y: fit(rect.y, rect.height, area.y, area.height),
        ..rect
    }
}

/// A rect in one line, for the tests.
#[cfg(test)]
pub const fn rect_at(x: i32, y: i32, width: u32, height: u32) -> Rect {
    Rect {
        x,
        y,
        width,
        height,
    }
}

#[cfg(target_os = "macos")]
pub use native::never_activate;
pub use native::{
    dragged, focus, give_keyboard, hand_over_keyboard, handle, has_keyboard, hide, in_front,
    keep_drags_inside, keyboard_panel, move_to, moved_to, pass_clicks, place, pointer, popup,
    raise, set_region, set_scale, show_with_keyboard,
};

#[cfg(target_os = "macos")]
#[path = "native_window/macos.rs"]
mod native;

#[cfg(windows)]
mod native {
    use std::ffi::c_void;
    use std::sync::atomic::{AtomicI32, Ordering};

    use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
    use windows::Win32::Graphics::Gdi::{
        CombineRgn, CreateRectRgn, DeleteObject, RGN_OR, SetWindowRgn,
    };
    use windows::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
    use windows::Win32::UI::WindowsAndMessaging::{
        ASFW_ANY, AllowSetForegroundWindow, GWL_EXSTYLE, GWL_STYLE, GetCursorPos,
        GetForegroundWindow, GetWindowLongPtrW, GetWindowRect, HWND_TOPMOST, LWA_ALPHA, SW_HIDE,
        SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SWP_SHOWWINDOW,
        SetForegroundWindow, SetLayeredWindowAttributes, SetWindowLongPtrW, SetWindowPos,
        ShowWindow, WM_ENTERSIZEMOVE, WM_EXITSIZEMOVE, WM_MOVING, WM_NCDESTROY, WS_CAPTION,
        WS_EX_APPWINDOW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TRANSPARENT,
        WS_MAXIMIZEBOX, WS_MINIMIZEBOX, WS_POPUP, WS_SYSMENU, WS_THICKFRAME,
    };

    use buddy_capture::GameWindow;
    use tauri::{PhysicalPosition, PhysicalSize, WebviewWindow};

    use super::{DRAG_AREA, DRAGGED, Rect, inside};
    use crate::locks::lock;
    use crate::windows::panel::Surface;

    fn hwnd(raw: isize) -> HWND {
        HWND(raw as *mut c_void)
    }

    /// The window's native handle, as a plain integer so it can cross threads.
    pub fn handle(window: &tauri::WebviewWindow) -> Option<isize> {
        window.hwnd().ok().map(|h| h.0 as isize)
    }

    /// Makes the window a bare popup that is never activated and stays out of the taskbar and
    /// Alt+Tab. It takes clicks, or with `click_through` lets every click through to the game.
    pub fn popup(raw: isize, click_through: bool) {
        let hwnd = hwnd(raw);
        let frame = (WS_CAPTION | WS_THICKFRAME | WS_SYSMENU | WS_MINIMIZEBOX | WS_MAXIMIZEBOX).0;
        let through = if click_through {
            WS_EX_LAYERED.0 | WS_EX_TRANSPARENT.0
        } else {
            0
        };
        // SAFETY: our own window's handle; its styles are read and written back.
        unsafe {
            let style = GetWindowLongPtrW(hwnd, GWL_STYLE) as u32;
            SetWindowLongPtrW(hwnd, GWL_STYLE, ((style & !frame) | WS_POPUP.0) as isize);
            // Tauri marks every window as an app window, which would give it a taskbar button
            // whenever it's shown.
            let extended = (GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32 & !WS_EX_APPWINDOW.0)
                | WS_EX_NOACTIVATE.0
                | WS_EX_TOOLWINDOW.0
                | through;
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, extended as isize);
            if click_through {
                // A layered window draws nothing until it's given an opacity.
                let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), 255, LWA_ALPHA);
            }
            let _ = SetWindowPos(
                hwnd,
                None,
                0,
                0,
                0,
                0,
                SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
            );
        }
    }

    /// Lets clicks through a click-through [`popup`] to the game, or has it take them for now.
    pub fn pass_clicks(raw: isize, through: bool) {
        let hwnd = hwnd(raw);
        // SAFETY: our own window's handle; its style is read and written back.
        unsafe {
            let style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32 & !WS_EX_TRANSPARENT.0;
            let through = if through { WS_EX_TRANSPARENT.0 } else { 0 };
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, (style | through) as isize);
        }
    }

    /// Where the mouse pointer is on screen, in physical pixels.
    pub fn pointer() -> Option<(i32, i32)> {
        let mut at = POINT::default();
        // SAFETY: writes the point it's given.
        unsafe { GetCursorPos(&mut at) }.ok()?;
        Some((at.x, at.y))
    }

    /// Where on the dragged window the player holds it.
    static HELD_X: AtomicI32 = AtomicI32::new(0);
    static HELD_Y: AtomicI32 = AtomicI32::new(0);

    /// Has the window stop at the edges of the game ([`super::set_drag_area`]) as the player drags
    /// it. Called on the window's own thread.
    pub fn keep_drags_inside(raw: isize) {
        // SAFETY: our own window's handle, and a procedure that lives as long as the app.
        let ok = unsafe { SetWindowSubclass(hwnd(raw), Some(drag_proc), 1, 0) };
        if !ok.as_bool() {
            log::warn!("couldn't keep a window's drags inside the game");
        }
    }

    /// Windows asks where a dragged window goes before each move, so it's kept inside there: moved
    /// back once it's out, it would jump.
    unsafe extern "system" fn drag_proc(
        window: HWND,
        message: u32,
        wparam: WPARAM,
        lparam: LPARAM,
        id: usize,
        _: usize,
    ) -> LRESULT {
        let raw = window.0 as isize;
        // SAFETY: Windows calls this with our own window and the message's own parameters;
        // WM_MOVING's is the RECT to change.
        unsafe {
            match message {
                WM_ENTERSIZEMOVE => {
                    let mut at = RECT::default();
                    if let (Ok(()), Some((x, y))) = (GetWindowRect(window, &mut at), pointer()) {
                        HELD_X.store(x - at.left, Ordering::SeqCst);
                        HELD_Y.store(y - at.top, Ordering::SeqCst);
                        DRAGGED.store(raw, Ordering::SeqCst);
                    }
                }
                WM_EXITSIZEMOVE => DRAGGED.store(0, Ordering::SeqCst),
                WM_MOVING if super::dragging(raw) => {
                    let area = *lock(&DRAG_AREA);
                    if let (Some(area), Some((x, y))) = (area, pointer()) {
                        let rect = &mut *(lparam.0 as *mut RECT);
                        // From the pointer, not from the rect it's given: that one follows from the
                        // last, and once held back it would never catch up with the pointer.
                        let wanted = Rect {
                            x: x - HELD_X.load(Ordering::SeqCst),
                            y: y - HELD_Y.load(Ordering::SeqCst),
                            width: (rect.right - rect.left) as u32,
                            height: (rect.bottom - rect.top) as u32,
                        };
                        let to = inside(wanted, area);
                        *rect = RECT {
                            left: to.x,
                            top: to.y,
                            right: to.x + to.width as i32,
                            bottom: to.y + to.height as i32,
                        };
                        return LRESULT(1);
                    }
                }
                WM_NCDESTROY => {
                    let _ = RemoveWindowSubclass(window, Some(drag_proc), id);
                }
                _ => {}
            }
            DefSubclassProc(window, message, wparam, lparam)
        }
    }

    /// Shows the window here without activating it: topmost, or just beneath the topmost `above`.
    pub fn place(raw: isize, rect: Rect, above: Option<isize>) {
        let Rect {
            x,
            y,
            width,
            height,
        } = rect;
        let (after, flags) = (after(above), SWP_NOACTIVATE | SWP_SHOWWINDOW);
        // SAFETY: our own windows' handles; a stale one only makes the call fail.
        unsafe {
            let (width, height) = (width as i32, height as i32);
            let _ = SetWindowPos(hwnd(raw), Some(after), x, y, width, height, flags);
        }
    }

    /// As [`place`], where the window is, in case another topmost window came up.
    pub fn raise(raw: isize, above: Option<isize>) {
        let flags = SWP_NOACTIVATE | SWP_SHOWWINDOW | SWP_NOMOVE | SWP_NOSIZE;
        // SAFETY: our own windows' handles; a stale one only makes the call fail.
        unsafe {
            let _ = SetWindowPos(hwnd(raw), Some(after(above)), 0, 0, 0, 0, flags);
        }
    }

    fn after(above: Option<isize>) -> HWND {
        above.map_or(HWND_TOPMOST, hwnd)
    }

    /// Cuts the window down to these rectangles, in its own pixels: it draws nothing outside
    /// them, and clicks there go to whatever is beneath.
    pub fn set_region(raw: isize, rects: &[Rect]) {
        // SAFETY: our own window's handle and regions made here. Windows owns the region once it's
        // set; one it refuses, and each part, is deleted here.
        unsafe {
            let region = CreateRectRgn(0, 0, 0, 0);
            for r in rects {
                let (right, bottom) = (r.x + r.width as i32, r.y + r.height as i32);
                let part = CreateRectRgn(r.x, r.y, right, bottom);
                CombineRgn(Some(region), Some(region), Some(part), RGN_OR);
                let _ = DeleteObject(part.into());
            }
            if SetWindowRgn(hwnd(raw), Some(region), true) == 0 {
                let _ = DeleteObject(region.into());
            }
        }
    }

    pub fn hide(raw: isize) {
        // SAFETY: our own window's handle; a stale one only makes the call fail.
        unsafe {
            let _ = ShowWindow(hwnd(raw), SW_HIDE);
        }
    }

    pub fn has_keyboard(raw: isize) -> bool {
        // SAFETY: no arguments; returns null when no window has focus.
        raw != 0 && unsafe { GetForegroundWindow() }.0 as isize == raw
    }

    /// The game's window is in front.
    pub fn in_front(game: &GameWindow) -> bool {
        has_keyboard(game.hwnd)
    }

    /// Brings the game to the front with the keyboard. Window management only: no input
    /// reaches it.
    pub fn focus(game: &GameWindow) {
        give_keyboard(game.hwnd);
    }

    /// Brings a window to the front with the keyboard, from another of ours that has it.
    pub fn give_keyboard(raw: isize) {
        // SAFETY: a top-level window's handle; a stale one only makes the call fail.
        unsafe {
            let _ = SetForegroundWindow(hwnd(raw));
        }
    }

    /// Lets another process take the keyboard from this one, which has it, until the player next
    /// presses something.
    pub fn hand_over_keyboard() {
        // SAFETY: takes no memory; without the keyboard it only fails.
        unsafe {
            let _ = AllowSetForegroundWindow(ASFW_ANY);
        }
    }

    /// The planner is an ordinary window here.
    pub fn keyboard_panel(_: &WebviewWindow) {}

    /// Shows the planner with the keyboard, unless Windows leaves that where it is. Never by Tauri's
    /// `set_focus`, which then presses Alt in whatever is in front (clippy.toml).
    pub fn show_with_keyboard(planner: &WebviewWindow, _: Surface) {
        let window = planner.clone();
        let _ = planner.run_on_main_thread(move || {
            let _ = window.show();
            if let Some(raw) = handle(&window) {
                give_keyboard(raw);
            }
        });
    }

    /// Moves and sizes the planner, shown or not.
    pub fn move_to(planner: &WebviewWindow, to: Rect) {
        // Moved first: a move onto a monitor with another scale rescales the window, and the size
        // set after it stands.
        let _ = planner.set_position(PhysicalPosition::new(to.x, to.y));
        let _ = planner.set_size(PhysicalSize::new(to.width, to.height));
    }

    /// Windows places windows in pixels.
    pub fn set_scale(_: f64) {}

    pub fn moved_to(_: &WebviewWindow, at: PhysicalPosition<i32>) -> (i32, i32) {
        (at.x, at.y)
    }

    /// Whether a move is the player's: any to somewhere else than where the window was put.
    pub fn dragged(_: isize, from: (i32, i32), to: (i32, i32)) -> bool {
        from != to
    }

    /// Windows says when a drag ends ([`drag_proc`]).
    pub fn still_dragged() -> bool {
        true
    }
}

/// Elsewhere (Linux, for development) there is no game to cover, so the windows stay hidden, and
/// none ever has the keyboard.
#[cfg(not(any(windows, target_os = "macos")))]
mod native {
    use buddy_capture::GameWindow;
    use tauri::{PhysicalPosition, WebviewWindow};

    use super::Rect;
    use crate::windows::panel::Surface;

    pub fn handle(_: &tauri::WebviewWindow) -> Option<isize> {
        None
    }

    pub fn popup(_: isize, _: bool) {}

    pub fn keep_drags_inside(_: isize) {}

    pub fn pass_clicks(_: isize, _: bool) {}

    pub fn pointer() -> Option<(i32, i32)> {
        None
    }

    pub fn place(_: isize, _: Rect, _: Option<isize>) {}

    pub fn raise(_: isize, _: Option<isize>) {}

    pub fn set_region(_: isize, _: &[Rect]) {}

    pub fn hide(_: isize) {}

    pub fn has_keyboard(_: isize) -> bool {
        false
    }

    pub fn in_front(_: &GameWindow) -> bool {
        false
    }

    pub fn focus(_: &GameWindow) {}

    pub fn give_keyboard(_: isize) {}

    pub fn hand_over_keyboard() {}

    pub fn keyboard_panel(_: &WebviewWindow) {}

    pub fn show_with_keyboard(planner: &WebviewWindow, _: Surface) {
        let _ = planner.show();
    }

    pub fn move_to(_: &WebviewWindow, _: Rect) {}

    pub fn set_scale(_: f64) {}

    pub fn moved_to(_: &WebviewWindow, at: PhysicalPosition<i32>) -> (i32, i32) {
        (at.x, at.y)
    }

    pub fn dragged(_: isize, from: (i32, i32), to: (i32, i32)) -> bool {
        from != to
    }

    pub fn still_dragged() -> bool {
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_window_past_an_edge_comes_back_to_it() {
        let game = rect_at(100, 50, 3440, 1440);
        let there = rect_at(500, 300, 573, 74);
        assert_eq!(inside(there, game), there);
        assert_eq!(
            inside(rect_at(-900, 300, 573, 74), game),
            rect_at(100, 300, 573, 74)
        );
        let corner = rect_at(3540 - 573, 1490 - 74, 573, 74);
        assert_eq!(inside(rect_at(9000, 9000, 573, 74), game), corner);
        // Larger than the game: its top left shows.
        assert_eq!(
            inside(rect_at(400, 60, 4000, 74), game),
            rect_at(100, 60, 4000, 74)
        );
    }

    /// The pages' way to what clippy.toml keeps Rust from: Tauri may press Alt in the game as it gives
    /// a window the keyboard, or makes one fullscreen.
    #[test]
    fn no_page_may_have_tauri_give_a_window_the_keyboard() {
        for file in std::fs::read_dir("capabilities").unwrap() {
            let path = file.unwrap().path();
            let text = std::fs::read_to_string(&path).unwrap();
            for asks in ["focus", "fullscreen", "create"] {
                assert!(!text.contains(&format!("-{asks}")), "{asks} in {path:?}");
            }
        }
    }

    /// The messages Windows sends a window being dragged, to a hidden one of our own.
    #[cfg(windows)]
    #[test]
    fn a_drag_stops_at_the_edge_of_the_game() {
        use windows::Win32::Foundation::{LPARAM, RECT, WPARAM};
        use windows::Win32::UI::WindowsAndMessaging::{
            CreateWindowExW, DestroyWindow, SendMessageW, WINDOW_EX_STYLE, WM_ENTERSIZEMOVE,
            WM_EXITSIZEMOVE, WM_MOVING, WS_POPUP,
        };
        // SAFETY: a window made, used and freed on this thread, and a RECT that outlives the call.
        unsafe {
            let class = windows::core::w!("STATIC");
            let style = WINDOW_EX_STYLE(0);
            let window = CreateWindowExW(
                style, class, None, WS_POPUP, 0, 0, 300, 40, None, None, None, None,
            )
            .unwrap();
            let raw = window.0 as isize;
            keep_drags_inside(raw);
            // As large as the window: one place to be, wherever the pointer is.
            set_drag_area(Some(rect_at(70, 80, 300, 40)));
            let mut rect = RECT {
                left: -500,
                top: 900,
                right: -200,
                bottom: 940,
            };
            let moving = LPARAM(&raw mut rect as isize);
            SendMessageW(window, WM_ENTERSIZEMOVE, None, None);
            assert!(dragging(raw));
            SendMessageW(window, WM_MOVING, Some(WPARAM(0)), Some(moving));
            SendMessageW(window, WM_EXITSIZEMOVE, None, None);
            assert!(!dragging(raw));
            set_drag_area(None);
            let _ = DestroyWindow(window);
            let held = (rect.left, rect.top, rect.right, rect.bottom);
            assert_eq!(held, (70, 80, 370, 120));
        }
    }

    /// A hidden window of our own: the region takes the boxes and leaves out what is between them.
    #[cfg(windows)]
    #[test]
    fn a_region_holds_its_rectangles_and_nothing_between() {
        use windows::Win32::Graphics::Gdi::{
            CreateRectRgn, DeleteObject, GetWindowRgn, PtInRegion,
        };
        use windows::Win32::UI::WindowsAndMessaging::{
            CreateWindowExW, DestroyWindow, WINDOW_EX_STYLE, WS_POPUP,
        };
        // SAFETY: a window and a region made, used and freed on this thread.
        unsafe {
            let class = windows::core::w!("STATIC");
            let window = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                class,
                None,
                WS_POPUP,
                0,
                0,
                300,
                40,
                None,
                None,
                None,
                None,
            )
            .unwrap();
            set_region(
                window.0 as isize,
                &[rect_at(0, 0, 80, 40), rect_at(200, 0, 80, 40)],
            );
            let region = CreateRectRgn(0, 0, 0, 0);
            GetWindowRgn(window, region);
            let inside = |x| PtInRegion(region, x, 20).as_bool();
            assert_eq!([40, 140, 240, 290].map(inside), [true, false, true, false]);
            set_region(window.0 as isize, &[]);
            GetWindowRgn(window, region);
            assert!(!PtInRegion(region, 40, 20).as_bool());
            let _ = DeleteObject(region.into());
            let _ = DestroyWindow(window);
        }
    }
}
