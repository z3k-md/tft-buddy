//! The card that counts down to an update, in the bottom-right corner of the screen TFT is on, or
//! of the main one. Every click goes through it. Its window is made for the first
//! countdown, and goes with the app when the update installs.

use std::time::{Duration, Instant};

use serde::Serialize;
use tauri::{AppHandle, Manager, Monitor};
use ts_rs::TS;

use crate::events;
use crate::status::Shared;
use crate::windows;
use crate::windows::native_window::{self, Rect};
use crate::windows::popup::Popup;

pub const LABEL: &str = "update";

/// Its size and its distance from the corner, in logical pixels.
const SIZE: (f64, f64) = (300.0, 72.0);
const MARGIN: f64 = 16.0;
const COUNT_FROM: Duration = Duration::from_secs(3);
/// How often the card hears how long is left, and whether to go on is asked.
const TICK: Duration = Duration::from_millis(100);
/// A new window's page has loaded by then, and hears the countdown from its start.
const PAGE_LOADS: Duration = Duration::from_millis(1500);

#[derive(Clone, Serialize, TS)]
pub struct Countdown<'a> {
    version: &'a str,
    left_ms: u64,
    from_ms: u64,
}

static POPUP: Popup = Popup::display(LABEL, "TFT Buddy update");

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
        match POPUP.create(app, SIZE) {
            Ok(()) => std::thread::sleep(PAGE_LOADS),
            Err(e) => log::error!("couldn't create the update card: {e}"),
        }
    }
    let corner = screen(app, shared).map(|m| {
        native_window::set_scale(m.scale_factor());
        let area = m.work_area();
        let area = Rect {
            x: area.position.x,
            y: area.position.y,
            width: area.size.width,
            height: area.size.height,
        };
        corner(area, m.scale_factor())
    });
    let end = Instant::now() + COUNT_FROM;
    loop {
        if stop() {
            hide(app);
            return false;
        }
        let left = end.saturating_duration_since(Instant::now());
        let countdown = Countdown {
            version,
            left_ms: left.as_millis() as u64,
            from_ms: COUNT_FROM.as_millis() as u64,
        };
        events::UPDATE_COUNTDOWN.send_to(app, LABEL, &countdown);
        if left.is_zero() {
            return true;
        }
        POPUP.follow(app, |_| corner);
        std::thread::sleep(TICK);
    }
}

/// Takes the card down.
pub fn hide(app: &AppHandle) {
    POPUP.follow(app, |_| None);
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
fn corner(area: Rect, scale: f64) -> Rect {
    let px = |logical: f64| (logical * scale).round() as i32;
    let (w, h, margin) = (px(SIZE.0), px(SIZE.1), px(MARGIN));
    Rect {
        x: area.x + area.width as i32 - margin - w,
        y: area.y + area.height as i32 - margin - h,
        width: w as u32,
        height: h as u32,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::windows::native_window::rect_at;

    #[test]
    fn the_card_sits_in_its_screens_corner_at_any_scale() {
        let main = corner(rect_at(0, 0, 1920, 1040), 1.0);
        assert_eq!(main, rect_at(1604, 952, 300, 72));
        // A screen left of the main one, at 150%.
        let left = corner(rect_at(-2560, 100, 2560, 1400), 1.5);
        assert_eq!(left, rect_at(-474, 1368, 450, 108));
    }
}
