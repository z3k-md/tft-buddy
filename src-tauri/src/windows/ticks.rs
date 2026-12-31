//! The tick boxes: a small box in the top-right corner of each marked shop card, on the mark's
//! frame. A click ticks the card's champion off (the player has the stars they want), and the shop
//! stops marking it for the rest of the match; the planner's board shows it and takes it back.
//!
//! They're a window of their own, since the overlay lets every click through to the game. It
//! is a strip across the whole game at the cards' tops, and stays there however the marks change
//! (a window that moves with them shows its old boxes in the new place for a frame). Its window
//! region is the boxes alone: Windows gives it the clicks on a box and nothing else, so the rest
//! of the shop stays the game's. Like the button it is never activated, so a click leaves TFT the
//! keyboard. The boxes sit inside the cards: the strip above the shop holds the game's odds, gold
//! and streak.
//!
//! Two threads place it, both through [`sync`]: the shop read when the marks change, and the
//! follow thread as the game comes and goes. It hides while the panel is open, as the button
//! does: the planner's board is right there.

use std::sync::Mutex;
use std::sync::atomic::{AtomicIsize, Ordering};
use std::time::Instant;

use buddy_planner::{FlagColor, ShopMark, ShopMarks};
use serde::Serialize;
use tauri::{AppHandle, Emitter};

use crate::locks::lock;
use crate::status::ClientRect;
use crate::windows::native_window::{self, Placed, Rect};

pub const LABEL: &str = "ticks";
/// The boxes to draw, to the ticks window.
pub const EVENT: &str = "ticks://boxes";

/// A box's size and how far it reaches past the card's top and right edges, in pixels of a
/// 1440-tall game: as far as the mark's frame does (src/overlay/ShopMarks.vue), and over no trait or
/// name.
const BOX_W: f64 = 82.0;
const BOX_H: f64 = 42.0;
const OUT: f64 = 5.0;

/// One box, as fractions of the ticks window.
#[derive(Debug, Clone, PartialEq, Serialize)]
struct TickBox {
    /// The card's slot, 0-4 from the left.
    index: u8,
    /// The champion a click ticks off.
    unit_id: String,
    /// The mark's "?": only one of the card's variants is planned.
    ambiguous: bool,
    /// The colour of the frame's right side, which the box sits on; `None` while it's gold.
    flag: Option<FlagColor>,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
}

struct Ticks {
    /// The marks on screen.
    marks: Vec<ShopMark>,
    /// The game's client area, while the boxes may show over it.
    client: Option<ClientRect>,
    placed: Placed,
    /// The boxes last sent, and their place in the window in pixels.
    boxes: Vec<TickBox>,
    region: Vec<Rect>,
}

static TICKS: Mutex<Ticks> = Mutex::new(Ticks {
    marks: Vec::new(),
    client: None,
    placed: Placed::new(),
    boxes: Vec::new(),
    region: Vec::new(),
});

/// The window's native handle, once it exists; 0 before (and on Linux). Kept, because asking
/// Tauri for it waits on the main thread, which may itself be waiting for [`TICKS`].
static HWND: AtomicIsize = AtomicIsize::new(0);

/// Builds the window hidden, with an empty region.
pub fn create(app: &AppHandle) -> tauri::Result<()> {
    let window = native_window::floating(app, LABEL, "ticks", "TFT Buddy tick boxes")
        .focusable(false)
        .inner_size(640.0, 40.0)
        .build()?;
    if let Some(raw) = native_window::handle(&window) {
        native_window::popup(raw, false);
        native_window::set_region(raw, &[]);
        HWND.store(raw, Ordering::SeqCst);
    }
    Ok(())
}

/// The marks now on screen.
pub fn marks(app: &AppHandle, marks: &ShopMarks) {
    let mut ticks = lock(&TICKS);
    if ticks.marks != marks.marks {
        ticks.marks.clone_from(&marks.marks);
        sync(app, &mut ticks);
    }
}

/// The game's client area while the boxes may show (`None`: hide them). Called on every follow
/// tick.
pub fn follow(app: &AppHandle, client: Option<ClientRect>) {
    let mut ticks = lock(&TICKS);
    ticks.client = client;
    sync(app, &mut ticks);
}

/// Shows the boxes the marks call for, or hides the window. It only touches the window when
/// something changed, and raises it now and then ([`Placed`]). Called with the lock held, so the
/// window's changes run in the order they were decided; so nothing here may wait on the main
/// thread.
fn sync(app: &AppHandle, ticks: &mut Ticks) {
    let layout = ticks.client.and_then(|c| layout(&ticks.marks, c));
    let (target, boxes, region) = match layout {
        Some(l) => (Some(l.window), l.boxes, l.region),
        None => (None, Vec::new(), Vec::new()),
    };
    let redraw = boxes != ticks.boxes;
    let reshape = region != ticks.region;
    let place = target.and_then(|rect| ticks.placed.show(rect, Instant::now()));
    let hide = target.is_none() && ticks.placed.hide();
    ticks.boxes = boxes;
    ticks.region = region;
    // Sent again with each raise too, so a page that loaded late catches up.
    if redraw || place.is_some() {
        let _ = app.emit_to(LABEL, EVENT, &ticks.boxes);
    }
    if !reshape && place.is_none() && !hide {
        return;
    }
    let hwnd = HWND.load(Ordering::SeqCst);
    if hwnd == 0 {
        return;
    }
    let region = reshape.then(|| ticks.region.clone());
    let _ = app.run_on_main_thread(move || {
        if hide {
            native_window::hide(hwnd);
        }
        if let Some(region) = region {
            native_window::set_region(hwnd, &region);
        }
        if let Some((rect, moved)) = place {
            native_window::place(hwnd, rect, moved);
        }
    });
}

struct Layout {
    /// The window, in screen pixels.
    window: Rect,
    boxes: Vec<TickBox>,
    /// The boxes in the window's own pixels.
    region: Vec<Rect>,
}

/// Where the boxes go for these marks over this client area; `None` with no box to show. The
/// window is the same whichever cards are marked.
fn layout(marks: &[ShopMark], client: ClientRect) -> Option<Layout> {
    let (cw, ch) = (f64::from(client.width), f64::from(client.height));
    let unit = ch / 1440.0;
    let (w, h, out) = (BOX_W * unit, BOX_H * unit, OUT * unit);
    let on_strip: Vec<(&ShopMark, &String, Rect)> = marks
        .iter()
        .filter_map(|m| {
            let right = f64::from(m.rect.x + m.rect.w) * cw + out;
            let x = (right - w).round() as i32;
            let rect = (x, 0, w.round() as u32, h.round() as u32);
            Some((m, m.unit_id.as_ref()?, rect))
        })
        .collect();
    // The cards' tops are level.
    let &(first, _, (_, _, _, wh)) = on_strip.first()?;
    let top = (f64::from(client.y) + f64::from(first.rect.y) * ch - out).round() as i32;
    let ww = client.width;
    let region: Vec<Rect> = on_strip.iter().map(|(_, _, r)| *r).collect();
    let boxes = on_strip
        .iter()
        .zip(&region)
        .map(|((m, unit_id, _), (x, y, w, h))| TickBox {
            index: m.index,
            unit_id: (*unit_id).clone(),
            ambiguous: m.ambiguous,
            flag: m.flags.last().copied(),
            x: f64::from(*x) / f64::from(ww),
            y: f64::from(*y) / f64::from(wh),
            w: f64::from(*w) / f64::from(ww),
            h: f64::from(*h) / f64::from(wh),
        })
        .collect();
    Some(Layout {
        window: (client.x, top, ww, wh),
        boxes,
        region,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use buddy_planner::NormRect;

    const CLIENT: ClientRect = ClientRect {
        x: 100,
        y: 50,
        width: 3440,
        height: 1440,
    };

    fn mark(index: u8, unit_id: Option<&str>) -> ShopMark {
        ShopMark {
            index,
            rect: NormRect {
                x: 0.3 + 0.08 * f32::from(index),
                y: 0.86,
                w: 0.075,
                h: 0.14,
            },
            ambiguous: false,
            unit_id: unit_id.map(Into::into),
            flags: Vec::new(),
        }
    }

    #[test]
    fn each_box_sits_in_its_cards_corner_and_only_there() {
        let marks = [mark(0, Some("DA_Jinx19")), mark(3, Some("DA_Lux19"))];
        let l = layout(&marks, CLIENT).unwrap();
        assert_eq!(l.region.len(), 2);
        let (x, y, w, h) = l.window;
        for (m, r) in marks.iter().zip(&l.region) {
            let right = 100.0 + (m.rect.x + m.rect.w) * 3440.0;
            let (bx, by) = (x + r.0, y + r.1);
            assert!((bx as f32 + r.2 as f32 - right - 5.0).abs() <= 1.0);
            assert!((by as f32 - (50.0 + 0.86 * 1440.0 - 5.0)).abs() <= 1.0);
            // The left two thirds of the card, its name and its traits, stay the game's.
            assert!((bx as f32) > 100.0 + (m.rect.x + m.rect.w * 0.66) * 3440.0);
            assert_eq!((r.2, r.3), (82, 42));
        }
        // The page's fractions land on the region.
        assert_eq!((x, w, h), (100, 3440, 42));
        assert!((l.boxes[1].x * f64::from(w) - f64::from(l.region[1].0)).abs() < 1e-6);
        assert_eq!(l.boxes[1].unit_id, "DA_Lux19");
        assert_eq!(l.boxes[1].flag, None);
        // A smaller game has smaller boxes.
        let half = ClientRect {
            width: 1720,
            height: 720,
            ..CLIENT
        };
        assert_eq!(layout(&marks, half).unwrap().region[0].2, 41);
    }

    /// A card bought or rerolled changes which boxes there are, never where one is.
    #[test]
    fn the_window_and_the_boxes_stay_put_as_the_marks_change() {
        let jinx = Some("DA_Jinx19");
        let all: Vec<ShopMark> = (0..5).map(|i| mark(i, jinx)).collect();
        let full = layout(&all, CLIENT).unwrap();
        for i in 0..5 {
            let one = layout(&all[i..=i], CLIENT).unwrap();
            assert_eq!(one.window, full.window);
            assert_eq!(one.region[0], full.region[i]);
            assert_eq!(one.boxes[0], full.boxes[i]);
        }
    }

    #[test]
    fn a_box_has_the_colour_of_the_side_of_the_frame_it_is_on() {
        let mut both = mark(1, Some("DA_Jinx19"));
        both.flags = vec![FlagColor::Green, FlagColor::Blue];
        assert_eq!(
            layout(&[both], CLIENT).unwrap().boxes[0].flag,
            Some(FlagColor::Blue)
        );
    }

    #[test]
    fn a_card_of_two_planned_champions_gets_no_box() {
        assert!(layout(&[], CLIENT).is_none());
        assert!(layout(&[mark(1, None)], CLIENT).is_none());
        let l = layout(&[mark(1, None), mark(2, Some("DA_Jinx19"))], CLIENT).unwrap();
        assert_eq!(l.boxes.len(), 1);
        assert_eq!(l.boxes[0].index, 2);
    }
}
