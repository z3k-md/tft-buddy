//! The card that counts down to an update, in the bottom-right corner of the screen TFT is on, or
//! of the main one. Every click goes through it. Its window is made for the first
//! countdown, and goes with the app when the update installs.

use std::time::{Duration, Instant};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, Monitor};

use crate::status::Shared;
use crate::windows;
use crate::windows::native_window::{self, Rect};

pub const LABEL: &str = "update";
/// What the card says, to its window.
pub const EVENT: &str = "update://countdown";

/// Its size and its distance from the corner, in logical pixels.
const SIZE: (f64, f64) = (300.0, 72.0);
const MARGIN: f64 = 16.0;
const COUNT_FROM: Duration = Duration::from_secs(3);
/// How often the card hears how long is left, and whether to go on is asked.
const TICK: Duration = Duration::from_millis(100);
/// A new window's page has loaded by then, and hears the countdown from its start.
const PAGE_LOADS: Duration = Duration::from_millis(1500);

#[derive(Clone, Serialize)]
struct Countdown<'a> {
    version: &'a str,
    left_ms: u64,
    from_ms: u64,
}

/// Makes the card's window, hidden. Not on the main thread, which it waits for.
fn create(app: &AppHandle) -> tauri::Result<()> {
    let window = native_window::floating(app, LABEL, "update", "TFT Buddy update")
        .focusable(false)
        .inner_size(SIZE.0, SIZE.1)
        .build()?;
    app.run_on_main_thread(move || {
        if let Err(e) = native_window::click_through(&window) {
            log::warn!("the update card takes clicks: {e}");
        }
    })
}

/// Counts down to installing `version`, on the calling thread. Returns whether it got to the end:
/// it stops, and the card goes, once `stop` says so. Not on the main thread. An update doesn't
/// need its card: without one it only waits.
pub fn count_down(
    app: &AppHandle,
    shared: &Shared,
    version: &str,
    stop: impl Fn() -> bool,
) -> bool {
    if app.get_webview_window(LABEL).is_none() {
        match create(app) {
            Ok(()) => std::thread::sleep(PAGE_LOADS),
            Err(e) => log::error!("couldn't create the update card: {e}"),
        }
    }
    let raw = handle(app);
    let corner = screen(app, shared).map(|m| {
        native_window::set_scale(m.scale_factor());
        let area = m.work_area();
        let (at, size) = (area.position, area.size);
        corner((at.x, at.y, size.width, size.height), m.scale_factor())
    });
    let show = |target| {
        if let Some(raw) = raw {
            native_window::put(app, raw, target);
        }
    };
    let end = Instant::now() + COUNT_FROM;
    let mut shown = false;
    loop {
        if stop() {
            show(None);
            return false;
        }
        let left = end.saturating_duration_since(Instant::now());
        let countdown = Countdown {
            version,
            left_ms: left.as_millis() as u64,
            from_ms: COUNT_FROM.as_millis() as u64,
        };
        let _ = app.emit_to(LABEL, EVENT, countdown);
        if left.is_zero() {
            return true;
        }
        if !shown && corner.is_some() {
            show(corner);
            shown = true;
        }
        std::thread::sleep(TICK);
    }
}

/// Takes the card down.
pub fn hide(app: &AppHandle) {
    if let Some(raw) = handle(app) {
        native_window::put(app, raw, None);
    }
}

fn handle(app: &AppHandle) -> Option<isize> {
    native_window::handle(&app.get_webview_window(LABEL)?)
}

/// The screen TFT is on, or the main one.
fn screen(app: &AppHandle, shared: &Shared) -> Option<Monitor> {
    let game = windows::game_rect(shared).and_then(|g| {
        let (x, y) = (g.x + g.width as i32 / 2, g.y + g.height as i32 / 2);
        app.monitor_from_point(x.into(), y.into()).ok().flatten()
    });
    game.or_else(|| app.primary_monitor().ok().flatten())
}

/// Where the card goes in a screen's `area`, clear of the taskbar.
fn corner((x, y, w, h): Rect, scale: f64) -> Rect {
    let px = |logical: f64| (logical * scale).round() as i32;
    let (cw, ch, margin) = (px(SIZE.0), px(SIZE.1), px(MARGIN));
    let left = x + w as i32 - margin - cw;
    let top = y + h as i32 - margin - ch;
    (left, top, cw as u32, ch as u32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_card_sits_in_its_screens_corner_at_any_scale() {
        assert_eq!(corner((0, 0, 1920, 1040), 1.0), (1604, 952, 300, 72));
        // A screen left of the main one, at 150%.
        assert_eq!(
            corner((-2560, 100, 2560, 1400), 1.5),
            (-474, 1368, 450, 108)
        );
    }
}
