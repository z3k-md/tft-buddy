//! The plan strip's window: the lit plans as checklists over the game, a row each
//! (`buddy_planner::strip`, src/strip/).
//!
//! It's a window of its own, since the overlay lets every click through to the game: a drag
//! from anywhere on the strip moves it, a click on a champion ticks it off or takes its tick back
//! (`planner_set_done`), the grip in its bottom-right corner resizes it ([`strip_resize`]),
//! and it's never activated, as the button isn't. It starts in the game's bottom-left corner,
//! left of the shop. The planner says what it shows ([`shows`]), and the follow
//! thread places it ([`follow`]), beneath the planner while that's open.

use std::sync::{Arc, Mutex};

use buddy_planner::PlanStrip;
use tauri::{AppHandle, State};

use crate::locks::lock;
use crate::settings::{Settings, Spot, Windows};
use crate::status::Shared;
use crate::windows::game_rect;
use crate::windows::native_window::{Rect, rect_at};
use crate::windows::popup::Popup;
use crate::windows::spot::{self, unit};

pub const LABEL: &str = "strip";

/// The window's size at scale 1 (`Windows::strip_scale`), in pixels of a 1440-tall game, outlines
/// included: a row's height and the gap between two, and the width as so much for each tile, for a
/// row's flag and count, and the rest (src/strip/PlanStrip.vue).
const ROW: f64 = 106.0;
const GAP: f64 = 4.0;
const TILE: f64 = 89.0;
const FLAG: f64 = 56.0;
const ENDS: f64 = 17.0;
/// Its gap from the game's corner until it's dragged.
const MARGIN: f64 = 12.0;
/// The shop, its Buy XP button included, reaches 926 left of the middle whatever the window's shape:
/// where the strip starts, a plan too long for the room left of it, less a gap on each side, shrinks.
const SHOP_CLEAR: f64 = 926.0 + 2.0 * MARGIN;
/// The least room it's given, on a narrow window.
const MIN_WIDTH: f64 = 200.0;

static POPUP: Popup =
    Popup::control(LABEL, "TFT Buddy plan strip").dragged(|settings, client, at| {
        // As large as it was where it started, or it would change size under the pointer.
        settings.windows.strip_scale = shown_scale(client, shape(), settings);
        settings.windows.strip_pos = Some(spot_in_room(client, at));
    });
/// What's on the strip. Nothing is locked under it.
static SHAPE: Mutex<Shape> = Mutex::new(Shape::NONE);
/// Where the strip was, and its scale, as the grip was last pressed.
static GRIPPED: Mutex<Option<(Rect, f64)>> = Mutex::new(None);

/// What the strip's size depends on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Shape {
    /// None hides it.
    rows: usize,
    /// The longest row's champions. The others are as wide.
    tiles: usize,
    /// The rows have flags.
    flagged: bool,
}

impl Shape {
    const NONE: Shape = Shape {
        rows: 0,
        tiles: 0,
        flagged: false,
    };

    fn of(strip: &PlanStrip) -> Shape {
        Shape {
            rows: strip.rows.len(),
            tiles: strip.rows.iter().map(|r| r.units.len()).max().unwrap_or(0),
            flagged: strip.rows.iter().any(|r| r.flag.is_some()),
        }
    }

    /// The window's width and height at scale 1, in pixels of a 1440-tall game.
    fn full(self) -> (f64, f64) {
        let flag = if self.flagged { FLAG } else { 0.0 };
        let rows = self.rows as f64;
        (
            TILE * self.tiles as f64 + flag + ENDS,
            (ROW + GAP) * rows - GAP,
        )
    }
}

pub fn create(app: &AppHandle) -> tauri::Result<()> {
    POPUP.create(app, (640.0, ROW))
}

/// What the strip now shows.
pub fn shows(strip: &PlanStrip) {
    *lock(&SHAPE) = Shape::of(strip);
}

fn shape() -> Shape {
    *lock(&SHAPE)
}

/// Shows the strip over this client area while it has a row, or hides it (`None`).
pub fn follow(app: &AppHandle, client: Option<Rect>) {
    POPUP.follow(app, |settings| strip_rect(client?, shape(), settings));
}

/// The strip has the keyboard: a press on it takes that from the planner, a window of the same app,
/// though never from the game.
pub fn has_keyboard() -> bool {
    POPUP.has_keyboard()
}

/// The player is dragging the strip.
pub fn dragging() -> bool {
    POPUP.dragging()
}

/// The player presses the grip: [`strip_resize`] goes by the size it has now.
#[tauri::command]
pub fn strip_grip(shared: State<'_, Arc<Shared>>) {
    let Some(client) = game_rect(&shared) else {
        return;
    };
    let scale = shown_scale(client, shape(), &shared.settings.get());
    *lock(&GRIPPED) = POPUP.shown().map(|rect| (rect, scale));
}

/// The player drags the grip: `by` is the size wanted against the size it had when that was
/// pressed. The top-left corner stays put unless the strip would leave the game. The size and the
/// spot are remembered (and saved once the drag settles).
#[tauri::command(rename_all = "snake_case")]
pub fn strip_resize(app: AppHandle, shared: State<'_, Arc<Shared>>, by: f64) {
    let (Some(client), Some((from, scale))) = (game_rect(&shared), *lock(&GRIPPED)) else {
        return;
    };
    let shape = shape();
    if shape == Shape::NONE || !by.is_finite() {
        return;
    }
    let (scale, spot) = resized(client, shape, from, scale * by);
    spot::remember(&shared, |settings| {
        settings.windows.strip_scale = scale;
        settings.windows.strip_pos = Some(spot);
    });
    // Now, not on the next tick, so it keeps up with the pointer.
    follow(&app, Some(client));
}

/// The scale and spot of a strip that was at `from` and is wanted at this scale.
fn resized(client: Rect, shape: Shape, from: Rect, scale: f64) -> (f64, Spot) {
    let scale = Windows::strip_scale_in_range(scale).min(widest(client, shape));
    let (width, height) = size(client, shape, scale);
    let at = Rect {
        width,
        height,
        ..from
    };
    (scale, spot_in_room(client, at))
}

/// The window's size at this scale, in physical pixels.
fn size(client: Rect, shape: Shape, scale: f64) -> (u32, u32) {
    let unit = unit(client) * scale;
    let (w, h) = shape.full();
    ((w * unit).round() as u32, (h * unit).round() as u32)
}

/// The scale at which it's as wide as the game.
fn widest(client: Rect, shape: Shape) -> f64 {
    f64::from(client.width) / f64::from(size(client, shape, 1.0).0.max(1))
}

/// The scale it shows at: the one set, or less for a plan too long for the game or, where it
/// starts, for the room left of the shop.
fn shown_scale(client: Rect, shape: Shape, settings: &Settings) -> f64 {
    let most = if settings.windows.strip_pos.is_some() {
        widest(client, shape)
    } else {
        let left_half = f64::from(client.width) / 2.0 / unit(client);
        let room = (left_half - SHOP_CLEAR).max(MIN_WIDTH);
        room / shape.full().0
    };
    settings.windows.strip_scale.min(most)
}

/// Where a strip of this shape goes over this client area; `None` with nothing to show.
fn strip_rect(client: Rect, shape: Shape, settings: &Settings) -> Option<Rect> {
    if shape == Shape::NONE {
        return None;
    }
    let (width, height) = size(client, shape, shown_scale(client, shape, settings));
    let (free_x, free_y) = free(client, width, height);
    let (x, y) = match settings.windows.strip_pos {
        Some(spot) => (f64::from(spot.x) * free_x, f64::from(spot.y) * free_y),
        None => {
            let margin = MARGIN * unit(client);
            (margin.min(free_x), (free_y - margin).max(0.0))
        }
    };
    let (x, y) = (client.x + x.round() as i32, client.y + y.round() as i32);
    Some(rect_at(x, y, width, height))
}

/// The spot of a strip at this rect, as shares of the room it has to move in: 0 is against the left
/// or top edge and 1 the right or bottom, so it stays against an edge as its rows and their length
/// change.
fn spot_in_room(client: Rect, at: Rect) -> Spot {
    let (free_x, free_y) = free(client, at.width, at.height);
    let share = |at: i32, free: f64| (f64::from(at) / free.max(1.0)).clamp(0.0, 1.0) as f32;
    Spot {
        x: share(at.x - client.x, free_x),
        y: share(at.y - client.y, free_y),
    }
}

/// How far a `w`×`h` window can move inside the client area.
fn free(client: Rect, w: u32, h: u32) -> (f64, f64) {
    (
        f64::from(client.width.saturating_sub(w)),
        f64::from(client.height.saturating_sub(h)),
    )
}

#[cfg(test)]
mod tests {
    use buddy_planner::{FlagColor, StripRow, StripUnit};

    use super::*;

    const CLIENT: Rect = rect_at(100, 50, 3440, 1440);

    /// One plan of this many champions.
    fn one(tiles: usize) -> Shape {
        Shape {
            rows: 1,
            tiles,
            flagged: false,
        }
    }

    fn at(spot: Option<Spot>, scale: f64) -> Settings {
        Settings {
            windows: Windows {
                strip_pos: spot,
                strip_scale: scale,
                ..Windows::default()
            },
            ..Settings::default()
        }
    }

    #[test]
    fn it_starts_in_the_corner_clear_of_the_shop() {
        let start = Settings::default();
        assert_eq!(strip_rect(CLIENT, Shape::NONE, &start), None);
        // 0.7 of 818 by 106.
        let corner = rect_at(100 + 12, 1490 - 12 - 74, 573, 74);
        assert_eq!(strip_rect(CLIENT, one(9), &start), Some(corner));
        // On a 16:9 game the same plan shrinks whole.
        let wide = Rect {
            width: 2560,
            ..CLIENT
        };
        let shrunk = strip_rect(wide, one(9), &start).unwrap();
        assert_eq!((shrunk.width, shrunk.height), (330, 43));
        assert_eq!(shrunk.x + 330, 100 + 1280 - 926 - 12);
        // Dragged from there, it keeps the size it had.
        let kept = shown_scale(wide, one(9), &start);
        let dragged = rect_at(500, 300, 330, 43);
        let settings = at(Some(spot_in_room(wide, dragged)), kept);
        assert_eq!(strip_rect(wide, one(9), &settings), Some(dragged));
    }

    #[test]
    fn a_dragged_strip_stays_where_it_was_left() {
        let (w, h) = size(CLIENT, one(9), 0.7);
        // Every pixel comes back as itself, or the strip would creep as it's dragged.
        for x in 100..=3540 - w as i32 {
            let dragged = rect_at(x, 50 + x % 1300, w, h);
            let spot = spot_in_room(CLIENT, dragged);
            assert_eq!(
                strip_rect(CLIENT, one(9), &at(Some(spot), 0.7)),
                Some(dragged)
            );
        }
        // Dragged off the game, it comes back in.
        let off = spot_in_room(CLIENT, rect_at(-500, 3000, w, h));
        let back = strip_rect(CLIENT, one(9), &at(Some(off), 0.7));
        assert_eq!(back, Some(rect_at(100, 1490 - h as i32, w, h)));
    }

    #[test]
    fn against_an_edge_it_stays_there_as_the_plan_changes() {
        let (w, h) = size(CLIENT, one(9), 0.7);
        let put = |x| at(Some(spot_in_room(CLIENT, rect_at(x, 50, w, h))), 0.7);
        let (left, right) = (put(100), put(3540 - w as i32));
        for tiles in 1..=12 {
            let strip = strip_rect(CLIENT, one(tiles), &right).unwrap();
            assert_eq!((strip.x + strip.width as i32, strip.y), (3540, 50));
            assert_eq!(strip_rect(CLIENT, one(tiles), &left).unwrap().x, 100);
        }
    }

    #[test]
    fn a_second_plan_adds_a_row_away_from_the_edge() {
        let two = Shape {
            rows: 2,
            tiles: 9,
            flagged: true,
        };
        // 0.7 of 874 by 216.
        assert_eq!(size(CLIENT, two, 0.7), (612, 151));
        let corner = rect_at(100 + 12, 1490 - 12 - 151, 612, 151);
        let start = Settings::default();
        assert_eq!(strip_rect(CLIENT, two, &start), Some(corner));
        let (w, h) = size(CLIENT, one(9), 0.7);
        let bottom = spot_in_room(CLIENT, rect_at(100, 1490 - h as i32, w, h));
        let grown = strip_rect(CLIENT, two, &at(Some(bottom), 0.7));
        assert_eq!(grown, Some(rect_at(100, 1490 - 151, 612, 151)));
    }

    #[test]
    fn the_shape_is_the_longest_rows() {
        let row = |units: usize, flag| StripRow {
            flag,
            units: (0..units)
                .map(|i| StripUnit {
                    unit_id: i.to_string(),
                    name: String::new(),
                    cost: 1,
                    star: None,
                    done: false,
                })
                .collect(),
        };
        let of = |rows| Shape::of(&PlanStrip { rows });
        assert_eq!(of(vec![]), Shape::NONE);
        assert_eq!(of(vec![row(7, None)]), one(7));
        let flags = (Some(FlagColor::Green), Some(FlagColor::Blue));
        let two = Shape {
            rows: 2,
            tiles: 9,
            flagged: true,
        };
        assert_eq!(of(vec![row(7, flags.0), row(9, flags.1)]), two);
    }

    #[test]
    fn the_grip_resizes_it_from_its_top_left_corner_inside_the_game() {
        let (w, h) = size(CLIENT, one(9), 0.7);
        let resize = |from: Rect, wanted: f64| {
            let (scale, spot) = resized(CLIENT, one(9), from, wanted);
            (
                scale,
                strip_rect(CLIENT, one(9), &at(Some(spot), scale)).unwrap(),
            )
        };
        let from = rect_at(800, 400, w, h);
        for step in 0..=170 {
            let wanted = 0.3 + f64::from(step) / 100.0;
            let (w, h) = size(CLIENT, one(9), wanted);
            assert_eq!(resize(from, wanted), (wanted, rect_at(800, 400, w, h)));
        }
        // No smaller or larger than it can be read or fits.
        assert_eq!(resize(from, -1.0).0, Windows::STRIP_SCALE_MIN);
        assert_eq!(resize(from, 9.0).0, Windows::STRIP_SCALE_MAX);
        let (scale, spot) = resized(CLIENT, one(28), from, 2.0);
        let long = strip_rect(CLIENT, one(28), &at(Some(spot), scale)).unwrap();
        assert_eq!((long.x, long.width), (100, 3440));
        // In the corner it grows away from the edges, and back.
        let corner = rect_at(3540 - w as i32, 1490 - h as i32, w, h);
        let (_, grown) = resize(corner, 1.0);
        let end = (grown.x + grown.width as i32, grown.y + grown.height as i32);
        assert_eq!(end, (3540, 1490));
        assert_eq!(resize(corner, 0.7).1, corner);
    }
}
