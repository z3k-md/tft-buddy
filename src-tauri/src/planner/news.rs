//! What the planner tells the windows.

use std::sync::Arc;

use buddy_planner::{BoardSeen, CollabStatus, PlanState, PlanStrip, ShopMarks};
use buddy_set::Catalog;
use tauri::AppHandle;

use super::SentMarks;
use crate::events;
use crate::windows::{collab_badge, overlay, strip, ticks};

pub(super) enum News<'a> {
    State(&'a PlanState),
    /// For the overlay.
    Marks(&'a SentMarks<'a>),
    /// The same marks, for the tick boxes on them.
    Boxes(&'a ShopMarks),
    Collab(&'a CollabStatus),
    /// The champions ticked off.
    Done(&'a Vec<String>),
    Board(BoardSeen),
    Strip(&'a PlanStrip),
    /// Whether a match is on the screen.
    InMatch(bool),
    /// The player's dock, the bar with their level and the shop, was on the screen then, Unix ms.
    Dock(u64),
}

/// Called under the lock of what the news is about, so the windows get it in the order it was decided:
/// all but the plans' state, which has its revision, and what's only on the screen now.
pub(super) type Tell = Box<dyn Fn(News<'_>) + Send + Sync>;

pub(super) fn to_windows(app: AppHandle, catalog: Arc<Catalog>) -> Tell {
    Box::new(move |news| match news {
        News::State(state) => events::PLANNER_STATE.send(&app, state),
        News::Marks(marks) => events::PLANNER_MARKS.send_to(&app, overlay::LABEL, marks),
        News::Boxes(marks) => ticks::marks(&app, marks),
        News::Collab(status) => {
            events::PLANNER_COLLAB.send(&app, status);
            collab_badge::group(&app, status, &catalog);
        }
        News::Done(unit_ids) => events::PLANNER_DONE.send(&app, unit_ids),
        News::Board(seen) => events::PLANNER_BOARD.send(&app, &seen),
        News::Strip(plans) => {
            events::PLANNER_STRIP.send_to(&app, strip::LABEL, plans);
            strip::shows(plans);
        }
        News::InMatch(on) => collab_badge::match_on(on),
        News::Dock(t_ms) => collab_badge::dock_seen(t_ms),
    })
}
