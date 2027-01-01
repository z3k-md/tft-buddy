//! Linux, for development: there is no game to cover, so the windows stay hidden, and none ever has the
//! keyboard.

use buddy_capture::GameWindow;
use tauri::{PhysicalPosition, WebviewWindow};

use super::Rect;
use crate::windows::panel::Surface;

pub fn handle(_: &tauri::WebviewWindow) -> Option<isize> {
    None
}

pub fn popup(_: isize, _: bool) {}

pub fn keep_drags_inside(_: isize) {}

pub fn set_drag_area(_: Option<Rect>) {}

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

pub fn dragged(_: isize, _: (i32, i32), _: (i32, i32)) -> bool {
    false
}

pub fn dragging(_: isize) -> bool {
    false
}
