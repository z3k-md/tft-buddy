//! macOS places windows in points, from the top left of the main display, and says nothing of
//! which part of a window is its title bar. This turns a window's bounds into its client area in
//! pixels: points times the scale of the display it's on.

use crate::ClientRect;

/// The height of a window's title bar on a system of this major version. macOS 26 made it taller
/// for apps built since, as the game is.
pub(crate) fn title_bar_height(major: isize) -> f64 {
    if major >= 26 { 32.0 } else { 28.0 }
}

/// The most a fullscreen window can start below the top of a display with a camera notch.
const NOTCH: f64 = 40.0;

/// A rectangle in points.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Points {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl Points {
    fn shared_with(&self, other: &Points) -> f64 {
        let span = |a: f64, a_len: f64, b: f64, b_len: f64| {
            ((a + a_len).min(b + b_len) - a.max(b)).max(0.0)
        };
        span(self.x, self.width, other.x, other.width)
            * span(self.y, self.height, other.y, other.height)
    }

    pub fn area(&self) -> f64 {
        self.width * self.height
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Display {
    pub bounds: Points,
    /// The display built into a laptop, the only kind with a notch.
    pub builtin: bool,
    /// Pixels to a point.
    pub scale: u32,
    /// The height of a title bar on this system, [`title_bar_height`].
    pub title_bar: f64,
}

/// The display most of the window is on.
pub(crate) fn display_of(window: &Points, displays: &[Display]) -> Option<Display> {
    let shared = |d: &Display| window.shared_with(&d.bounds);
    displays
        .iter()
        .max_by(|a, b| shared(a).total_cmp(&shared(b)))
        .copied()
}

/// Whether any of the window is on this display. As one Space slides away for another, windows
/// still said to be on screen are off to the side of every display.
pub(crate) fn on_display(window: &Points, display: &Display) -> bool {
    window.shared_with(&display.bounds) > 0.0
}

/// How far right the game's window is, in points, once the Spaces are still. As one slides away for
/// another, everything on it is said to move, the game and the app's windows over it alike: with
/// any of `over` (how far right it was put, and how far it is now) gone as far from its place as the
/// game from `known`, the game hasn't moved at all.
pub(crate) fn x_at_rest(now: f64, known: f64, over: impl IntoIterator<Item = (f64, f64)>) -> f64 {
    let gone = now - known;
    let alike = |(put, is): (f64, f64)| (is - put - gone).abs() < 1.5;
    let slides = gone.abs() >= 1.0 && over.into_iter().any(alike);
    if slides { known } else { now }
}

/// How much of the window's top is its title bar: none when it fills the display. One as wide as
/// that fills it wherever it is from left to right: its Space may be sliding.
fn title_bar(window: &Points, display: &Display) -> f64 {
    let d = &display.bounds;
    let near = |a: f64, b: f64| (a - b).abs() < 1.0;
    let below_top = window.y - d.y;
    let top = below_top < 1.0 || (display.builtin && below_top <= NOTCH);
    let fills =
        near(window.width, d.width) && near(window.y + window.height, d.y + d.height) && top;
    if fills {
        0.0
    } else {
        display.title_bar.min(window.height)
    }
}

fn px(points: f64, scale: u32) -> f64 {
    (points * f64::from(scale)).round()
}

/// The size of a picture of the whole window, in pixels.
pub(crate) fn frame_size(window: &Points, display: &Display) -> (u32, u32) {
    let size = |len: f64| px(len, display.scale).max(0.0) as u32;
    (size(window.width), size(window.height))
}

/// The client area in a picture of the whole window: how many pixels it starts down from the top.
pub(crate) fn client_top(window: &Points, display: &Display) -> u32 {
    px(title_bar(window, display), display.scale) as u32
}

/// The client area on screen, in pixels.
pub(crate) fn client(window: &Points, display: &Display) -> ClientRect {
    let (width, height) = frame_size(window, display);
    let top = client_top(window, display);
    ClientRect {
        x: px(window.x, display.scale) as i32,
        y: px(window.y, display.scale) as i32 + top as i32,
        width,
        height: height.saturating_sub(top),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn at(x: f64, y: f64, width: f64, height: f64) -> Points {
        Points {
            x,
            y,
            width,
            height,
        }
    }

    const LAPTOP: Display = Display {
        bounds: at(0.0, 0.0, 1512.0, 982.0),
        builtin: true,
        scale: 2,
        title_bar: 28.0,
    };
    const DESK: Display = Display {
        bounds: at(1512.0, -100.0, 2560.0, 1440.0),
        builtin: false,
        scale: 1,
        title_bar: 28.0,
    };

    fn rect(x: i32, y: i32, width: u32, height: u32) -> ClientRect {
        ClientRect {
            x,
            y,
            width,
            height,
        }
    }

    #[test]
    fn a_window_loses_its_title_bar_and_counts_in_pixels() {
        let window = at(100.0, 80.0, 1280.0, 748.0);
        assert_eq!(client(&window, &LAPTOP), rect(200, 216, 2560, 1440));
        assert_eq!(frame_size(&window, &LAPTOP), (2560, 1496));
        assert_eq!(client_top(&window, &LAPTOP), 56);
        // The taller one of macOS 26, on the same window.
        let newer = Display {
            title_bar: title_bar_height(26),
            ..LAPTOP
        };
        assert_eq!(client(&window, &newer), rect(200, 224, 2560, 1432));
        assert_eq!(title_bar_height(15), LAPTOP.title_bar);
    }

    #[test]
    fn a_window_that_fills_its_display_is_all_client_area() {
        assert_eq!(client(&LAPTOP.bounds, &LAPTOP), rect(0, 0, 3024, 1964));
        // Fullscreen beneath the notch.
        let beneath = at(0.0, 32.0, 1512.0, 950.0);
        assert_eq!(client(&beneath, &LAPTOP), rect(0, 64, 3024, 1900));
        assert_eq!(client(&DESK.bounds, &DESK), rect(1512, -100, 2560, 1440));
        // Its Space sliding away.
        let sliding = at(339.0, 32.0, 1512.0, 950.0);
        assert_eq!(client(&sliding, &LAPTOP), rect(678, 64, 3024, 1900));
        // Zoomed under the menu bar of a display without a notch, it still has its title bar.
        let zoomed = at(1512.0, -76.0, 2560.0, 1416.0);
        assert_eq!(client(&zoomed, &DESK), rect(1512, -48, 2560, 1388));
    }

    #[test]
    fn a_game_that_slides_with_its_space_stays_where_it_was() {
        let x = |now, over: &[(f64, f64)]| x_at_rest(now, 100.0, over.iter().copied());
        // Two windows over it, one put at its left edge and one the player dragged since.
        assert_eq!(x(439.0, &[(700.0, 850.0), (100.0, 439.0)]), 100.0);
        assert_eq!(x(-900.0, &[(100.0, -900.0)]), 100.0);
        // The player moves it: the windows over it are where they were put.
        assert_eq!(x(439.0, &[(100.0, 100.0)]), 439.0);
        assert_eq!(x(439.0, &[]), 439.0);
        assert_eq!(x(100.0, &[(100.0, 100.0)]), 100.0);
    }

    #[test]
    fn a_window_across_two_displays_is_on_the_one_with_most_of_it() {
        let displays = [LAPTOP, DESK];
        let mostly_right = at(1400.0, 0.0, 1000.0, 700.0);
        assert_eq!(display_of(&mostly_right, &displays), Some(DESK));
        let mostly_left = at(700.0, 0.0, 1000.0, 700.0);
        assert_eq!(display_of(&mostly_left, &displays), Some(LAPTOP));
        assert_eq!(display_of(&mostly_left, &[]), None);
        assert!(on_display(&mostly_left, &LAPTOP));
        // A Space to the left, sliding out.
        assert!(!on_display(&at(-1576.0, 0.0, 1512.0, 982.0), &LAPTOP));
    }
}
