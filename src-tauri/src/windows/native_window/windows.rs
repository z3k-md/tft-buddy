//! The windows over the game on Windows.

use std::ffi::c_void;
use std::sync::Mutex;

use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    CombineRgn, CreateRectRgn, DeleteObject, RGN_OR, SetWindowRgn,
};
use windows::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::{
    ASFW_ANY, AllowSetForegroundWindow, GWL_EXSTYLE, GWL_STYLE, GetCursorPos, GetForegroundWindow,
    GetWindowLongPtrW, GetWindowRect, HWND_TOPMOST, LWA_ALPHA, SW_HIDE, SWP_FRAMECHANGED,
    SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SWP_SHOWWINDOW, SetForegroundWindow,
    SetLayeredWindowAttributes, SetWindowLongPtrW, SetWindowPos, ShowWindow, WM_ENTERSIZEMOVE,
    WM_EXITSIZEMOVE, WM_MOVING, WM_NCDESTROY, WS_CAPTION, WS_EX_APPWINDOW, WS_EX_LAYERED,
    WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TRANSPARENT, WS_MAXIMIZEBOX, WS_MINIMIZEBOX,
    WS_POPUP, WS_SYSMENU, WS_THICKFRAME,
};

use buddy_capture::GameWindow;
use tauri::{PhysicalPosition, PhysicalSize, WebviewWindow};

use super::{Rect, rect_at};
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

/// A window the player is dragging.
struct Drag {
    raw: isize,
    /// Where on it the pointer holds it.
    held: (i32, i32),
}

static DRAG: Mutex<Option<Drag>> = Mutex::new(None);
/// The game's client area: a window that [`keep_drags_inside`] stays in it as it's dragged.
static DRAG_AREA: Mutex<Option<Rect>> = Mutex::new(None);

/// The game's client area now, if it's open.
pub fn set_drag_area(area: Option<Rect>) {
    *lock(&DRAG_AREA) = area;
}

/// The player is dragging this window, one of those that [`watch_drags`]. Nothing may place it
/// meanwhile: it would jump between there and the pointer.
pub fn dragging(raw: isize) -> bool {
    held(raw).is_some()
}

/// Where the pointer holds this window, while the player drags it.
fn held(raw: isize) -> Option<(i32, i32)> {
    let drag = lock(&DRAG);
    drag.as_ref()
        .filter(|drag| drag.raw == raw)
        .map(|drag| drag.held)
}

/// Has the window stop at the edges of the game ([`set_drag_area`]) as the player drags it. Called on
/// the window's own thread.
pub fn keep_drags_inside(raw: isize) {
    watch_drags(raw, true);
}

/// Notes the player's drags of the window, which stop at the edges of the game if they're to stay
/// `inside`. Called on the window's own thread.
fn watch_drags(raw: isize, inside: bool) {
    // SAFETY: our own window's handle, and a procedure that lives as long as the app.
    let ok = unsafe { SetWindowSubclass(hwnd(raw), Some(drag_proc), 1, usize::from(inside)) };
    if !ok.as_bool() {
        log::warn!("couldn't watch a window's drags: where it's left isn't kept");
    }
}

/// This rect moved the least that puts it inside `area`; against its top-left when it's larger.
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

/// Windows asks where a dragged window goes before each move, so it's kept inside there: moved
/// back once it's out, it would jump.
unsafe extern "system" fn drag_proc(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    id: usize,
    inside_game: usize,
) -> LRESULT {
    let raw = window.0 as isize;
    // SAFETY: Windows calls this with our own window and the message's own parameters;
    // WM_MOVING's is the RECT to change.
    unsafe {
        match message {
            WM_ENTERSIZEMOVE => {
                let mut at = RECT::default();
                if let (Ok(()), Some((x, y))) = (GetWindowRect(window, &mut at), pointer()) {
                    let held = (x - at.left, y - at.top);
                    *lock(&DRAG) = Some(Drag { raw, held });
                }
            }
            WM_EXITSIZEMOVE => *lock(&DRAG) = None,
            WM_MOVING if inside_game != 0 => {
                let area = *lock(&DRAG_AREA);
                if let (Some(held), Some(area), Some((x, y))) = (held(raw), area, pointer()) {
                    let rect = &mut *(lparam.0 as *mut RECT);
                    // From the pointer, not from the rect it's given: that one follows from the
                    // last, and once held back it would never catch up with the pointer.
                    let wanted = rect_at(
                        x - held.0,
                        y - held.1,
                        (rect.right - rect.left) as u32,
                        (rect.bottom - rect.top) as u32,
                    );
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
    has_keyboard(game.id)
}

/// Brings the game to the front with the keyboard. Window management only: no input
/// reaches it.
pub fn focus(game: &GameWindow) {
    give_keyboard(game.id);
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

/// The planner is an ordinary window here, free to leave the game as it's dragged. Called on its own
/// thread.
pub fn keyboard_panel(planner: &WebviewWindow) {
    if let Some(raw) = handle(planner) {
        watch_drags(raw, false);
    }
}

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

/// Whether the window went from where it was put to `to` because the player dragged it. Windows tells
/// of the app's own moves too, maybe once the window is wanted somewhere else.
pub fn dragged(raw: isize, from: (i32, i32), to: (i32, i32)) -> bool {
    from != to && dragging(raw)
}

/// A hidden window of our own, and a drag of it.
#[cfg(test)]
pub mod testing {
    use std::sync::MutexGuard;

    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DestroyWindow, SendMessageW, WINDOW_EX_STYLE,
    };
    use windows::core::w;

    use super::*;

    /// 300 by 40, used on the thread it was made on.
    pub struct Hidden(pub isize);

    impl Hidden {
        pub fn new() -> Self {
            let (class, style) = (w!("STATIC"), WINDOW_EX_STYLE(0));
            // SAFETY: a window of a system class, freed on drop.
            let window = unsafe {
                CreateWindowExW(
                    style, class, None, WS_POPUP, 0, 0, 300, 40, None, None, None, None,
                )
            };
            Self(window.unwrap().0 as isize)
        }

        /// The player drags it until the answer is dropped.
        pub fn drag(&self) -> Dragged<'_> {
            static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());
            let alone = lock(&ONE_AT_A_TIME);
            self.send(WM_ENTERSIZEMOVE, None);
            Dragged(self, alone)
        }

        pub fn send(&self, message: u32, rect: Option<&mut RECT>) {
            let rect = rect.map(|rect| LPARAM(std::ptr::from_mut(rect) as isize));
            // SAFETY: our own window, and a RECT that outlives the call.
            unsafe { SendMessageW(hwnd(self.0), message, None, rect) };
        }
    }

    impl Drop for Hidden {
        fn drop(&mut self) {
            // SAFETY: made on this thread.
            let _ = unsafe { DestroyWindow(hwnd(self.0)) };
        }
    }

    pub struct Dragged<'a>(&'a Hidden, #[allow(dead_code)] MutexGuard<'static, ()>);

    impl Drop for Dragged<'_> {
        fn drop(&mut self) {
            self.0.send(WM_EXITSIZEMOVE, None);
        }
    }
}

#[cfg(test)]
mod tests {
    use windows::Win32::Graphics::Gdi::{GetWindowRgn, PtInRegion};

    use super::testing::Hidden;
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

    #[test]
    fn a_drag_stops_at_the_edge_of_the_game() {
        let window = Hidden::new();
        keep_drags_inside(window.0);
        let drag = window.drag();
        assert!(dragging(window.0));
        // As large as the window: one place to be, wherever the pointer is.
        set_drag_area(Some(rect_at(70, 80, 300, 40)));
        let mut rect = RECT {
            left: -500,
            top: 900,
            right: -200,
            bottom: 940,
        };
        window.send(WM_MOVING, Some(&mut rect));
        set_drag_area(None);
        drop(drag);
        assert!(!dragging(window.0));
        let held = (rect.left, rect.top, rect.right, rect.bottom);
        assert_eq!(held, (70, 80, 370, 120));
    }

    /// The region takes the boxes and leaves out what is between them.
    #[test]
    fn a_region_holds_its_rectangles_and_nothing_between() {
        let window = Hidden::new();
        let taken = |x| {
            // SAFETY: our own window, and a region freed here.
            unsafe {
                let region = CreateRectRgn(0, 0, 0, 0);
                GetWindowRgn(hwnd(window.0), region);
                let taken = PtInRegion(region, x, 20).as_bool();
                let _ = DeleteObject(region.into());
                taken
            }
        };
        set_region(window.0, &[rect_at(0, 0, 80, 40), rect_at(200, 0, 80, 40)]);
        assert_eq!([40, 140, 240, 290].map(taken), [true, false, true, false]);
        set_region(window.0, &[]);
        assert!(!taken(40));
    }
}
