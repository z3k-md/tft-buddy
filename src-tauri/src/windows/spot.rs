//! Where a window sits in the game: a [`Spot`], in shares of the game's client area, so it holds at
//! any resolution. The player's drags are kept in the settings, and saved once they settle.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use crate::locks::lock;
use crate::settings::{Settings, Spot};
use crate::status::Shared;
use crate::windows::game_rect;
use crate::windows::native_window::{self, Rect, rect_at};

/// How long after a drag's last move the settings are saved.
const SETTLED: Duration = Duration::from_millis(600);

/// When a window last moved to a spot that isn't saved yet.
static UNSAVED: Mutex<Option<Instant>> = Mutex::new(None);

/// How the settings keep where the player left a window: at this rect, over this client area.
pub type Keep = fn(&mut Settings, Rect, Rect);

/// Pixels to one of a 1440-tall game, which the windows' sizes are given in: the game's own UI scales
/// with its height.
pub fn unit(client: Rect) -> f64 {
    f64::from(client.height) / 1440.0
}

/// Where a window this large goes with its centre at `spot`, kept inside the client area.
pub fn centred_at(client: Rect, spot: Spot, width: u32, height: u32) -> Rect {
    let along = |start: i32, room: u32, share: f32, size: u32| {
        let centre = f64::from(start) + f64::from(share) * f64::from(room);
        let last = (start + room as i32 - size as i32).max(start);
        ((centre - f64::from(size) / 2.0).round() as i32).clamp(start, last)
    };
    let x = along(client.x, client.width, spot.x, width);
    let y = along(client.y, client.height, spot.y, height);
    rect_at(x, y, width, height)
}

/// The spot of a window at this rect: its centre.
pub fn centre_of(client: Rect, at: Rect) -> Spot {
    let share = |at: i32, size: u32, start: i32, room: u32| {
        let centre = f64::from(at) + f64::from(size) / 2.0 - f64::from(start);
        (centre / f64::from(room)).clamp(0.0, 1.0) as f32
    };
    Spot {
        x: share(at.x, at.width, client.x, client.width),
        y: share(at.y, at.height, client.y, client.height),
    }
}

/// The window last put at `at` has moved to `to`: anywhere else is the player's drag, and its spot is
/// kept. Called under the lock `at` is behind. Whoever places the window reads its spot under that
/// lock too, so an old one never pulls it back.
pub fn dragged(shared: &Shared, raw: isize, at: &mut Rect, to: (i32, i32), keep: Keep) {
    let Some(client) = game_rect(shared) else {
        return;
    };
    if !native_window::dragged(raw, (at.x, at.y), to) {
        return;
    }
    (at.x, at.y) = to;
    let at = *at;
    remember(shared, |settings| keep(settings, client, at));
}

/// Changes the settings as the player drags, to be saved by [`save_settled`].
pub fn remember(shared: &Shared, change: impl FnOnce(&mut Settings)) {
    shared.settings.update_unsaved(change);
    *lock(&UNSAVED) = Some(Instant::now());
}

/// Saves the dragged windows' spots once the drag has settled.
pub fn save_settled(shared: &Shared) {
    let settled = lock(&UNSAVED).take_if(|at| at.elapsed() >= SETTLED);
    if settled.is_some()
        && let Err(e) = shared.settings.save()
    {
        log::warn!("couldn't save a dragged spot: {e}");
    }
}
