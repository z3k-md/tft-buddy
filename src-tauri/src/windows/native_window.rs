//! The native side of the windows over the game: how they're built, and the bare popup each but the
//! panel becomes. A popup is never activated, stays out of the taskbar and Alt+Tab, and is placed
//! and hidden straight through Windows, so Tauri still believes it hidden. And which window has the
//! keyboard: the panel takes it over the game and hands it back when it closes.
//!
//! Each system has a file (`native_window/`). Window management only (`SetWindowPos`, `ShowWindow`,
//! `SetForegroundWindow`, and what stands in for them on a Mac): nothing here sends input to the game
//! (docs/compliance.md).

/// Where a window is on screen, in physical pixels, or a part of it in its own.
pub use buddy_capture::ClientRect as Rect;
use tauri::{AppHandle, WebviewUrl, WebviewWindowBuilder, Wry};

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

/// A [`Rect`] in one line.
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
    dragged, dragging, focus, give_keyboard, hand_over_keyboard, handle, has_keyboard, hide,
    in_front, keep_drags_inside, keyboard_panel, move_to, moved_to, pass_clicks, place, pointer,
    popup, raise, set_drag_area, set_region, set_scale, show_with_keyboard,
};

#[cfg(all(test, windows))]
pub use native::testing;

#[cfg_attr(windows, path = "native_window/windows.rs")]
#[cfg_attr(target_os = "macos", path = "native_window/macos.rs")]
#[cfg_attr(
    not(any(windows, target_os = "macos")),
    path = "native_window/elsewhere.rs"
)]
mod native;

#[cfg(test)]
mod tests {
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
}
