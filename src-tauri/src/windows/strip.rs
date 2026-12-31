//! The plan strip's window: the lit plans as checklists over the game, a row each
//! (`buddy_planner::strip`, src/strip/).
//!
//! It's a window of its own, since the overlay lets every click through to the game: a drag
//! from anywhere on the strip moves it, a click on a champion ticks it off or takes its tick back
//! (`planner_done`), the grip in its bottom-right corner resizes it ([`strip_resize`]),
//! and it's never activated, as the button isn't. It starts in the game's bottom-left corner,
//! left of the shop. The planner says what it shows ([`shows`]), and the follow
//! thread places it ([`follow`]), beneath the planner while that's open.

use std::sync::atomic::{AtomicIsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use buddy_planner::PlanStrip;
use tauri::{AppHandle, Manager, State};

use crate::locks::lock;
use crate::settings::{Settings, Spot};
use crate::status::{ClientRect, Shared};
use crate::windows::native_window::{self, Placed, Rect};

pub const LABEL: &str = "strip";

/// The window's size at scale 1 (`Settings::strip_scale`), in pixels of a 1440-tall game, outlines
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

/// The window's native handle, once it exists; 0 before (and on Linux). Kept, because asking
/// Tauri for it waits on the main thread.
static HWND: AtomicIsize = AtomicIsize::new(0);
/// What's on the strip. Nothing is locked under it.
static SHAPE: Mutex<Shape> = Mutex::new(Shape::NONE);
/// Where it was last put, so its own moves aren't read as drags.
static PLACED: Mutex<Placed> = Mutex::new(Placed::new());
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

/// Builds the window hidden.
pub fn create(app: &AppHandle) -> tauri::Result<()> {
    let window = native_window::floating(app, LABEL, "strip", "TFT Buddy plan strip")
        .focusable(false)
        .inner_size(640.0, ROW)
        .build()?;
    if let Some(raw) = native_window::handle(&window) {
        native_window::popup(raw, false);
        native_window::keep_drags_inside(raw);
        HWND.store(raw, Ordering::SeqCst);
    }
    Ok(())
}

/// What the strip now shows.
pub fn shows(strip: &PlanStrip) {
    *lock(&SHAPE) = Shape::of(strip);
}

fn shape() -> Shape {
    *lock(&SHAPE)
}

/// Shows the strip over this client area while it has a row, or hides it (`None`). Called on
/// every follow tick; it only touches the window when something changed, and raises it now and then
/// ([`Placed`]), but never while the player drags it.
pub fn follow(app: &AppHandle, shared: &Shared, client: Option<ClientRect>) {
    let hwnd = HWND.load(Ordering::SeqCst);
    if hwnd == 0 || native_window::dragging(hwnd) {
        return;
    }
    let mut placed = lock(&PLACED);
    // The spot is read under the lock a drag keeps it under, so an old one never pulls it back.
    let target = client.and_then(|c| strip_rect(c, shape(), &shared.settings()));
    let place = target.and_then(|rect| placed.show(rect, Instant::now()));
    let hide = target.is_none() && placed.hide();
    drop(placed);
    if let Some((_, moved)) = place {
        // Where it's wanted by then: a resize may have placed it since.
        let _ = app.run_on_main_thread(move || {
            let rect = lock(&PLACED).rect();
            match (rect, crate::windows::open_panel_handle()) {
                (Some(rect), Some(panel)) => native_window::place_under(hwnd, rect, moved, panel),
                (Some(rect), None) => native_window::place(hwnd, rect, moved),
                (None, _) => {}
            }
        });
    } else if hide {
        let _ = app.run_on_main_thread(move || native_window::hide(hwnd));
    }
}

/// The strip has the keyboard: a press on it takes that from the planner, a window of the same app,
/// though never from the game.
pub fn has_keyboard() -> bool {
    native_window::has_keyboard(HWND.load(Ordering::SeqCst))
}

/// The player is dragging the strip.
pub fn dragging() -> bool {
    native_window::dragging(HWND.load(Ordering::SeqCst))
}

/// The strip moved. A move to anywhere but where we last put it is the player's drag: the new spot
/// is remembered (and saved once the drag settles).
pub fn moved(app: &AppHandle, x: i32, y: i32) {
    let shared = app.state::<Arc<Shared>>();
    let Some(client) = crate::windows::game_rect(&shared) else {
        return;
    };
    let mut placed = lock(&PLACED);
    let Some((px, py, w, h)) = placed.rect() else {
        return;
    };
    if !native_window::dragged(HWND.load(Ordering::SeqCst), (px, py), (x, y)) {
        return;
    }
    let dragged = (x, y, w, h);
    placed.moved_to(dragged);
    let spot = spot_of(client, dragged);
    crate::windows::remember_spot(&shared, |s| {
        // As large as it was where it started, or it would change size under the pointer.
        s.strip_scale = shown_scale(client, shape(), s);
        s.strip_pos = Some(spot);
    });
}

/// The player drags the grip: `start` as it's pressed, then `by`, the size wanted against the size
/// it had then. The top-left corner stays put unless the strip would leave the game. The size and
/// the spot are remembered (and saved once the drag settles).
#[tauri::command(rename_all = "snake_case")]
pub fn strip_resize(app: AppHandle, shared: State<'_, Arc<Shared>>, start: bool, by: f64) {
    let Some(client) = crate::windows::game_rect(&shared) else {
        return;
    };
    let shape = shape();
    if start {
        let rect = lock(&PLACED).rect();
        *lock(&GRIPPED) = rect.map(|r| (r, shown_scale(client, shape, &shared.settings())));
        return;
    }
    let Some((from, scale)) = *lock(&GRIPPED) else {
        return;
    };
    if shape == Shape::NONE || !by.is_finite() {
        return;
    }
    let (scale, spot) = resized(client, shape, from, scale * by);
    {
        let _placed = lock(&PLACED);
        crate::windows::remember_spot(&shared, |s| {
            s.strip_scale = scale;
            s.strip_pos = Some(spot);
        });
    }
    // Now, not on the next tick, so it keeps up with the pointer.
    follow(&app, &shared, Some(client));
}

/// The scale and spot of a strip that was at `from` and is wanted at this scale.
fn resized(client: ClientRect, shape: Shape, from: Rect, scale: f64) -> (f64, Spot) {
    let scale = Settings::strip_scale_in_range(scale).min(widest(client, shape));
    let (w, h) = size(client, shape, scale);
    (scale, spot_of(client, (from.0, from.1, w, h)))
}

/// The window's size at this scale, in physical pixels.
fn size(client: ClientRect, shape: Shape, scale: f64) -> (u32, u32) {
    let unit = f64::from(client.height) / 1440.0 * scale;
    let (w, h) = shape.full();
    ((w * unit).round() as u32, (h * unit).round() as u32)
}

/// The scale at which it's as wide as the game.
fn widest(client: ClientRect, shape: Shape) -> f64 {
    f64::from(client.width) / f64::from(size(client, shape, 1.0).0.max(1))
}

/// The scale it shows at: the one set, or less for a plan too long for the game or, where it
/// starts, for the room left of the shop.
fn shown_scale(client: ClientRect, shape: Shape, settings: &Settings) -> f64 {
    let (cw, ch) = (f64::from(client.width), f64::from(client.height));
    let most = if settings.strip_pos.is_some() {
        widest(client, shape)
    } else {
        let room = (cw / 2.0 * 1440.0 / ch - SHOP_CLEAR).max(MIN_WIDTH);
        room / shape.full().0
    };
    settings.strip_scale.min(most)
}

/// Where a strip of this shape goes over this client area; `None` with nothing to show.
fn strip_rect(client: ClientRect, shape: Shape, settings: &Settings) -> Option<Rect> {
    if shape == Shape::NONE {
        return None;
    }
    let (w, h) = size(client, shape, shown_scale(client, shape, settings));
    let (free_x, free_y) = free(client, w, h);
    let (x, y) = match settings.strip_pos {
        Some(spot) => (f64::from(spot.x) * free_x, f64::from(spot.y) * free_y),
        None => {
            let margin = MARGIN * f64::from(client.height) / 1440.0;
            (margin.min(free_x), (free_y - margin).max(0.0))
        }
    };
    Some((
        client.x + x.round() as i32,
        client.y + y.round() as i32,
        w,
        h,
    ))
}

/// The spot of a strip at this rect, as shares of the room it has to move in: 0 is against the left
/// or top edge and 1 the right or bottom, so it stays against an edge as
/// its rows and their length change.
fn spot_of(client: ClientRect, (x, y, w, h): Rect) -> Spot {
    let (free_x, free_y) = free(client, w, h);
    let share = |at: i32, free: f64| (f64::from(at) / free.max(1.0)).clamp(0.0, 1.0) as f32;
    Spot {
        x: share(x - client.x, free_x),
        y: share(y - client.y, free_y),
    }
}

/// How far a `w`×`h` window can move inside the client area.
fn free(client: ClientRect, w: u32, h: u32) -> (f64, f64) {
    (
        f64::from(client.width.saturating_sub(w)),
        f64::from(client.height.saturating_sub(h)),
    )
}

#[cfg(test)]
mod tests {
    use buddy_planner::{FlagColor, StripRow, StripUnit};

    use super::*;

    const CLIENT: ClientRect = ClientRect {
        x: 100,
        y: 50,
        width: 3440,
        height: 1440,
    };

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
            strip_pos: spot,
            strip_scale: scale,
            ..Settings::default()
        }
    }

    #[test]
    fn it_starts_in_the_corner_clear_of_the_shop() {
        let start = Settings::default();
        assert_eq!(strip_rect(CLIENT, Shape::NONE, &start), None);
        let (x, y, w, h) = strip_rect(CLIENT, one(9), &start).unwrap();
        // 0.7 of 818 by 106.
        assert_eq!((w, h), (573, 74));
        assert_eq!((x, y + h as i32), (100 + 12, 1490 - 12));
        // On a 16:9 game the same plan shrinks whole.
        let wide = ClientRect {
            width: 2560,
            ..CLIENT
        };
        let (x, _, w, h) = strip_rect(wide, one(9), &start).unwrap();
        assert_eq!((w, h), (330, 43));
        assert_eq!(x + w as i32, 100 + 1280 - 926 - 12);
        // Dragged from there, it keeps the size it had.
        let kept = shown_scale(wide, one(9), &start);
        let spot = spot_of(wide, (500, 300, w, h));
        let dragged = strip_rect(wide, one(9), &at(Some(spot), kept));
        assert_eq!(dragged, Some((500, 300, w, h)));
    }

    #[test]
    fn a_dragged_strip_stays_where_it_was_left() {
        let (w, h) = size(CLIENT, one(9), 0.7);
        // Every pixel comes back as itself, or the strip would creep as it's dragged.
        for x in 100..=3540 - w as i32 {
            let dragged = (x, 50 + x % 1300, w, h);
            let spot = spot_of(CLIENT, dragged);
            assert_eq!(
                strip_rect(CLIENT, one(9), &at(Some(spot), 0.7)),
                Some(dragged)
            );
        }
        // Dragged off the game, it comes back in.
        let off = spot_of(CLIENT, (-500, 3000, w, h));
        let back = strip_rect(CLIENT, one(9), &at(Some(off), 0.7)).unwrap();
        assert_eq!((back.0, back.1), (100, 1490 - h as i32));
    }

    #[test]
    fn against_an_edge_it_stays_there_as_the_plan_changes() {
        let (w, h) = size(CLIENT, one(9), 0.7);
        let right = at(Some(spot_of(CLIENT, (3540 - w as i32, 50, w, h))), 0.7);
        let left = at(Some(spot_of(CLIENT, (100, 50, w, h))), 0.7);
        for tiles in 1..=12 {
            let (x, y, w, _) = strip_rect(CLIENT, one(tiles), &right).unwrap();
            assert_eq!((x + w as i32, y), (3540, 50));
            assert_eq!(strip_rect(CLIENT, one(tiles), &left).unwrap().0, 100);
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
        let (x, y, _, h) = strip_rect(CLIENT, two, &Settings::default()).unwrap();
        assert_eq!((x, y + h as i32), (100 + 12, 1490 - 12));
        let (w, h) = size(CLIENT, one(9), 0.7);
        let bottom = at(Some(spot_of(CLIENT, (100, 1490 - h as i32, w, h))), 0.7);
        let (_, y, _, h) = strip_rect(CLIENT, two, &bottom).unwrap();
        assert_eq!(y + h as i32, 1490);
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
        let from = (800, 400, w, h);
        for step in 0..=170 {
            let wanted = 0.3 + f64::from(step) / 100.0;
            let (scale, (x, y, w, h)) = resize(from, wanted);
            assert_eq!(scale, wanted);
            assert_eq!(((x, y), (w, h)), ((800, 400), size(CLIENT, one(9), wanted)));
        }
        // No smaller or larger than it can be read or fits.
        assert_eq!(resize(from, -1.0).0, Settings::STRIP_SCALE_MIN);
        assert_eq!(resize(from, 9.0).0, Settings::STRIP_SCALE_MAX);
        let (_, long) = {
            let (scale, spot) = resized(CLIENT, one(28), from, 2.0);
            (
                scale,
                strip_rect(CLIENT, one(28), &at(Some(spot), scale)).unwrap(),
            )
        };
        assert_eq!((long.0, long.2), (100, 3440));
        // In the corner it grows away from the edges, and back.
        let corner = (3540 - w as i32, 1490 - h as i32, w, h);
        let (_, (x, y, gw, gh)) = resize(corner, 1.0);
        assert_eq!((x + gw as i32, y + gh as i32), (3540, 1490));
        assert_eq!(resize(corner, 0.7).1, corner);
    }
}
