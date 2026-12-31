//! The Collab badge: once this match's Collab group is known, a small badge over the match with how
//! often boards that got late with it came first or second. Hovering it opens a card with the
//! group's champions, every placement, and the boards to end on with Sona (src/collab/).
//!
//! The badge is a window of its own, dragged anywhere and never activated, as the plan strip is. The
//! overlay draws the card: it already covers the game and lets every click through, so the badge's
//! window never has to grow and the card is never in the way of a click.
//!
//! It shows only while the player's dock does (the bar with their level and the shop), so not over
//! another player's board, a carousel or a choice that takes the dock's place. The shop on screen says
//! the dock is there, and so does the level: dragging a unit puts the sale bar where the shop was.
//!
//! The planner says which group it is ([`group`]) and the stats pack how it does; the badge is
//! worked out again when either changes. It's the one place where something read off the screen
//! picks the stats shown (docs/compliance.md).

use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use buddy_link::{Finish, Late};
use buddy_planner::{Catalog, CollabStatus};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

use crate::data::stats::Stats;
use crate::locks::lock;
use crate::settings::{Settings, Spot};
use crate::status::{ClientRect, Shared, now_ms};
use crate::windows::native_window::{self, Placed, Rect};
use crate::windows::{centred_at, spot_of};

pub const LABEL: &str = "collab";
/// The [`Badge`], or null, to its window.
pub const BADGE_EVENT: &str = "collab://badge";
/// The [`Card`] to draw, or null, to the overlay.
pub const CARD_EVENT: &str = "collab://card";

/// The window's size in pixels of a 1440-tall game, with a number on it and without
/// (src/collab/CollabBadge.vue).
const HEIGHT: f64 = 46.0;
const WIDTH: f64 = 112.0;
const WIDTH_BARE: f64 = 54.0;
/// Its centre until it's dragged: over the shop's lock, this far right of the game's middle, where the
/// shop stays whatever the window's shape, and this far down.
const RIGHT_OF_MIDDLE: f64 = 657.0;
const DOWN: f64 = 1144.0;

/// How long after the dock was last seen it still counts as there: longer than the reader takes to see
/// it again, a few times a second in a fight.
const DOCK_HOLD_MS: u64 = 700;

/// How many boards to end on the card has room for.
const FINISHES: usize = 3;

/// What the badge and its card show.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Badge {
    trait_id: String,
    /// Everyone with Collab this match, the cheapest first.
    units: Vec<BadgeUnit>,
    /// How the group's late boards placed; `None` without stats for it.
    late: Option<Late>,
    /// The boards to end on, the best for the group first.
    finishes: Vec<BadgeFinish>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
struct BadgeUnit {
    unit_id: String,
    name: String,
    cost: u8,
    /// In the match's group. Sona, who has Collab every match, isn't.
    grouped: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
struct BadgeFinish {
    /// The group's champions, then the rest, each the cheapest first.
    units: Vec<BadgeUnit>,
    /// The share of its boards that came first or second.
    top2: f64,
}

/// The card, and the badge it belongs to as shares of the game's client area.
#[derive(Debug, Clone, PartialEq, Serialize)]
struct Card<'a> {
    badge: &'a Badge,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
}

/// The match's group.
struct Group {
    /// As the stats pack lists it: sorted, without Sona.
    unit_ids: Vec<String>,
    /// The badge without its stats.
    badge: Badge,
    /// Every champion, to name the ones on the boards to end on.
    catalog: Arc<Catalog>,
}

struct Known {
    group: Option<Group>,
    badge: Option<Badge>,
    /// The game's client area and the badge's place while the pointer is over it: its card is up.
    pointed: Option<(ClientRect, Rect)>,
}

/// Taken after the planner's locks and before the stats'; never while [`PLACED`] is held.
static KNOWN: Mutex<Known> = Mutex::new(Known {
    group: None,
    badge: None,
    pointed: None,
});
/// The window's native handle, once it exists; 0 before (and on Linux).
static HWND: AtomicIsize = AtomicIsize::new(0);
/// The screen reader sees no match: the lobby, the queue or a loading screen. False without a reader.
static NO_MATCH: AtomicBool = AtomicBool::new(false);
/// When the player's dock was last on the screen, Unix ms.
static DOCK_SEEN_MS: AtomicU64 = AtomicU64::new(0);
/// Where it was last put, so its own moves aren't read as drags.
static PLACED: Mutex<Placed> = Mutex::new(Placed::new());

/// Builds the window hidden.
pub fn create(app: &AppHandle) -> tauri::Result<()> {
    let window = native_window::floating(app, LABEL, "collab", "TFT Buddy Collab badge")
        .focusable(false)
        .inner_size(WIDTH, HEIGHT)
        .build()?;
    if let Some(raw) = native_window::handle(&window) {
        native_window::popup(raw, false);
        native_window::keep_drags_inside(raw);
        HWND.store(raw, Ordering::SeqCst);
    }
    Ok(())
}

/// Where the match's Collab group stands now.
pub fn group(app: &AppHandle, status: &CollabStatus, catalog: &Arc<Catalog>) {
    let mut known = lock(&KNOWN);
    known.group = of_group(status, catalog);
    sync(app, &mut known);
}

/// Whether a match is on the screen: the badge shows over nothing else.
pub fn match_on(on: bool) {
    NO_MATCH.store(!on, Ordering::Relaxed);
}

/// The player's dock was on the screen at `t_ms`.
pub fn dock_seen(t_ms: u64) {
    DOCK_SEEN_MS.fetch_max(t_ms, Ordering::Relaxed);
}

/// Whether the dock last seen at `seen_ms` counts as there at `now_ms`.
fn dock_there(seen_ms: u64, now_ms: u64) -> bool {
    now_ms.saturating_sub(seen_ms) < DOCK_HOLD_MS
}

/// The stats pack changed.
pub fn stats_changed(app: &AppHandle) {
    sync(app, &mut lock(&KNOWN));
}

fn sync(app: &AppHandle, known: &mut Known) {
    let stats = app.try_state::<Arc<Stats>>();
    let badge = known.group.as_ref().map(|group| match &stats {
        Some(stats) => group.with(
            stats.late_collab(&group.unit_ids),
            &stats.finishes(&group.unit_ids),
        ),
        None => group.badge.clone(),
    });
    if known.badge != badge {
        let _ = app.emit_to(LABEL, BADGE_EVENT, &badge);
        known.badge = badge;
        if known.pointed.is_some() {
            send_card(app, known);
        }
    }
}

/// The match's group, once it's settled.
fn of_group(status: &CollabStatus, catalog: &Arc<Catalog>) -> Option<Group> {
    let mut unit_ids = status.groups.get(status.group?)?.clone();
    unit_ids.sort();
    let everyone = unit_ids.iter().chain(&status.always);
    let mut units = named(everyone, &unit_ids, catalog);
    units.sort_by(|a, b| (a.cost, &a.name).cmp(&(b.cost, &b.name)));
    let badge = Badge {
        trait_id: status.trait_id.clone(),
        units,
        late: None,
        finishes: Vec::new(),
    };
    Some(Group {
        unit_ids,
        badge,
        catalog: catalog.clone(),
    })
}

fn named<'a>(
    ids: impl IntoIterator<Item = &'a String>,
    group: &[String],
    catalog: &Catalog,
) -> Vec<BadgeUnit> {
    ids.into_iter()
        .filter_map(|id| catalog.unit(id))
        .map(|u| BadgeUnit {
            unit_id: u.id.clone(),
            name: u.name.clone(),
            cost: u.cost,
            grouped: group.contains(&u.id),
        })
        .collect()
}

impl Group {
    /// Its badge with these stats.
    fn with(&self, late: Option<Late>, finishes: &[Finish]) -> Badge {
        let finish = |f: &Finish| {
            let mut units = named(&f.unit_ids, &self.unit_ids, &self.catalog);
            units.sort_by(|a, b| (!a.grouped, a.cost, &a.name).cmp(&(!b.grouped, b.cost, &b.name)));
            BadgeFinish {
                units,
                top2: f.top2,
            }
        };
        Badge {
            late,
            finishes: finishes.iter().take(FINISHES).map(finish).collect(),
            ..self.badge.clone()
        }
    }
}

/// Shows the badge over this client area while there is one and the dock is up, or hides it. Called
/// on every follow tick; it only touches the window when something changed, and raises it now and
/// then ([`Placed`]), but never while the player drags it.
pub fn follow(app: &AppHandle, settings: &Settings, client: Option<ClientRect>) {
    let hwnd = HWND.load(Ordering::SeqCst);
    if hwnd == 0 || native_window::dragging(hwnd) {
        return;
    }
    let show = settings.collab_badge
        && !NO_MATCH.load(Ordering::Relaxed)
        && dock_there(DOCK_SEEN_MS.load(Ordering::Relaxed), now_ms());
    let bare = match &lock(&KNOWN).badge {
        Some(badge) if show => Some(badge.late.is_none()),
        _ => None,
    };
    let target = client.zip(bare).map(|(c, bare)| rect(c, bare, settings));
    let mut placed = lock(&PLACED);
    let place = target.and_then(|rect| placed.show(rect, Instant::now()));
    let hide = target.is_none() && placed.hide();
    drop(placed);
    if let Some((rect, moved)) = place {
        let _ = app.run_on_main_thread(move || native_window::place(hwnd, rect, moved));
    } else if hide {
        // Its window won't hear the pointer leave.
        let mut known = lock(&KNOWN);
        known.pointed = None;
        send_card(app, &known);
        drop(known);
        let _ = app.run_on_main_thread(move || native_window::hide(hwnd));
    }
}

/// The badge moved. A move to anywhere but where we last put it is the player's drag: the new spot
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
    crate::windows::remember_spot(&shared, |s| s.collab_pos = Some(spot));
}

/// Where the badge goes: its centre at the spot it was left at, or the first one, inside the client
/// area.
fn rect(client: ClientRect, bare: bool, settings: &Settings) -> Rect {
    let unit = f64::from(client.height) / 1440.0;
    let w = (if bare { WIDTH_BARE } else { WIDTH } * unit).round() as u32;
    let h = (HEIGHT * unit).round() as u32;
    let first = Spot {
        x: (0.5 + RIGHT_OF_MIDDLE * unit / f64::from(client.width)) as f32,
        y: (DOWN / 1440.0) as f32,
    };
    let (x, y) = centred_at(client, settings.collab_pos.unwrap_or(first), w, h);
    (x, y, w, h)
}

fn send_card(app: &AppHandle, known: &Known) {
    let _ = app.emit_to(crate::windows::overlay::LABEL, CARD_EVENT, known.card());
}

impl Known {
    /// The card to draw, while the pointer is over the badge.
    fn card(&self) -> Option<Card<'_>> {
        let (client, at) = self.pointed?;
        Some(card(self.badge.as_ref()?, client, at))
    }
}

/// The badge as it is now, for a window that just loaded.
#[tauri::command(rename_all = "snake_case")]
pub fn collab_badge() -> Option<Badge> {
    lock(&KNOWN).badge.clone()
}

/// The pointer is over the badge, or has left it.
#[tauri::command(rename_all = "snake_case")]
pub fn collab_card(app: AppHandle, shared: tauri::State<'_, Arc<Shared>>, on: bool) {
    let client = crate::windows::game_rect(&shared).filter(|_| on);
    let mut known = lock(&KNOWN);
    known.pointed = client.zip(lock(&PLACED).shown());
    send_card(&app, &known);
}

fn card(badge: &Badge, client: ClientRect, (x, y, w, h): Rect) -> Card<'_> {
    let (cw, ch) = (f64::from(client.width), f64::from(client.height));
    Card {
        badge,
        x: f64::from(x - client.x) / cw,
        y: f64::from(y - client.y) / ch,
        w: f64::from(w) / cw,
        h: f64::from(h) / ch,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use buddy_planner::CollabGroups;

    const CLIENT: ClientRect = ClientRect {
        x: 100,
        y: 50,
        width: 3440,
        height: 1440,
    };

    fn status(group: Option<usize>) -> CollabStatus {
        let groups = CollabGroups::bundled();
        CollabStatus {
            trait_id: groups.trait_id,
            always: groups.always,
            left: (0..groups.groups.len()).collect(),
            groups: groups.groups,
            group,
            picked: None,
            told: None,
            seen: Vec::new(),
            ruled_out: Vec::new(),
            against: 0,
        }
    }

    #[test]
    fn there_is_a_badge_only_once_the_group_is_known() {
        let catalog = Arc::new(Catalog::bundled());
        assert!(of_group(&status(None), &catalog).is_none());
        let Group {
            unit_ids, badge, ..
        } = of_group(&status(Some(1)), &catalog).unwrap();
        // As the stats pack lists it: sorted, and without Sona, who has Collab every match.
        assert!(unit_ids.is_sorted());
        assert_eq!(unit_ids.len(), 5);
        assert!(!unit_ids.contains(&"DA_Sona19".to_owned()));
        assert_eq!(badge.units.len(), 6);
        assert!(badge.units.iter().any(|u| u.name == "Sona"));
        assert!(badge.units.is_sorted_by_key(|u| u.cost));
    }

    #[test]
    fn a_board_to_end_on_lists_the_groups_champions_first_and_sona_last() {
        let group = of_group(&status(Some(1)), &Arc::new(Catalog::bundled())).unwrap();
        // The group's Yuumi and Gnar, and three who aren't in it.
        let ids = ["Ahri", "Gnar", "Lucian", "Sona", "Yuumi"];
        let ids = ids.map(|name| match name {
            "Ahri" => "DA_19_Ahri".into(),
            _ => format!("DA_{name}19"),
        });
        let finish = Finish {
            unit_ids: ids.to_vec(),
            kept: 2,
            top2: 0.79,
            win: 0.59,
        };
        let badge = group.with(None, &vec![finish; 5]);
        assert_eq!(badge.finishes.len(), FINISHES);
        let units = &badge.finishes[0].units;
        assert_eq!(units.len(), 5);
        assert!(units.is_sorted_by_key(|u| (!u.grouped, u.cost)));
        assert_eq!(units.iter().filter(|u| u.grouped).count(), 2);
        assert_eq!(units[4].name, "Sona");
    }

    #[test]
    fn it_starts_over_the_shops_lock_at_any_shape() {
        for width in [1920, 2560, 3440] {
            let client = ClientRect { width, ..CLIENT };
            let (x, y, w, h) = rect(client, false, &Settings::default());
            let middle = 100 + width as i32 / 2;
            // The lock is 608 to 711 right of the middle, and its top 1173 down.
            assert!(x + w as i32 / 2 > middle + 608 && x + (w as i32) / 2 < middle + 711);
            assert!(y + h as i32 <= 50 + 1173);
        }
    }

    #[test]
    fn it_stays_where_it_was_left_with_a_number_or_without() {
        let (x, y, w, h) = rect(CLIENT, false, &Settings::default());
        assert_eq!((w, h), (112, 46));
        let dragged = (x + 700, y - 300, w, h);
        let settings = Settings {
            collab_pos: Some(spot_of(CLIENT, dragged)),
            ..Settings::default()
        };
        assert_eq!(rect(CLIENT, false, &settings), dragged);
        let (bx, by, bw, _) = rect(CLIENT, true, &settings);
        assert_eq!((bx + bw as i32 / 2, by), (x + 700 + w as i32 / 2, y - 300));
    }

    #[test]
    fn the_card_knows_where_the_badge_is_in_the_game() {
        let group = of_group(&status(Some(0)), &Arc::new(Catalog::bundled())).unwrap();
        let card = card(&group.badge, CLIENT, (100 + 1720, 50 + 360, 344, 144));
        assert_eq!((card.x, card.y, card.w, card.h), (0.5, 0.25, 0.1, 0.1));
    }

    #[test]
    fn the_card_is_up_only_while_the_badge_is_pointed_at_and_is_the_badge_as_it_is_now() {
        let catalog = Arc::new(Catalog::bundled());
        let badge = |i| of_group(&status(Some(i)), &catalog).unwrap().badge;
        let mut known = Known {
            group: None,
            badge: Some(badge(0)),
            pointed: None,
        };
        assert!(known.card().is_none());
        known.pointed = Some((CLIENT, (100, 50, 112, 46)));
        assert_eq!(known.card().unwrap().badge, &badge(0));
        known.badge = Some(badge(1));
        assert_eq!(known.card().unwrap().badge, &badge(1));
        known.badge = None;
        assert!(known.card().is_none());
    }

    #[test]
    fn a_missed_look_at_the_dock_doesnt_hide_the_badge_but_a_gone_dock_does() {
        assert!(!dock_there(0, 1_000_000), "never seen");
        assert!(dock_there(1_000_000, 1_000_400));
        assert!(!dock_there(1_000_000, 1_001_000));
    }
}
