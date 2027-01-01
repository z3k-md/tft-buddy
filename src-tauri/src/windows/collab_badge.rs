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

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use buddy_link::{Finish, Late, now_ms};
use buddy_planner::CollabStatus;
use buddy_set::Catalog;
use serde::Serialize;
use tauri::{AppHandle, Manager};
use ts_rs::TS;

use crate::data::stats::Stats;
use crate::events;
use crate::locks::lock;
use crate::settings::{Settings, Spot};
use crate::status::Shared;
use crate::windows::native_window::Rect;
use crate::windows::popup::{Change, Popup};
use crate::windows::spot::{centre_of, centred_at, unit};
use crate::windows::{game_rect, overlay};

pub const LABEL: &str = "collab";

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
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
pub struct CollabBadge {
    trait_id: String,
    /// Everyone with Collab this match, the cheapest first.
    units: Vec<BadgeUnit>,
    /// How the group's late boards placed; `None` without stats for it.
    late: Option<Late>,
    /// The boards to end on, the best for the group first.
    finishes: Vec<BadgeFinish>,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
pub struct BadgeUnit {
    unit_id: String,
    name: String,
    cost: u8,
    /// In the match's group. Sona, who has Collab every match, isn't.
    grouped: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
pub struct BadgeFinish {
    /// The group's champions, then the rest, each the cheapest first.
    units: Vec<BadgeUnit>,
    /// The share of its boards that came first or second.
    top2: f64,
}

/// The card, and the badge it belongs to as shares of the game's client area.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
pub struct CollabCard<'a> {
    badge: &'a CollabBadge,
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
    badge: CollabBadge,
    /// Every champion, to name the ones on the boards to end on.
    catalog: Arc<Catalog>,
}

struct Known {
    group: Option<Group>,
    badge: Option<CollabBadge>,
    /// The game's client area and the badge's place while the pointer is over it: its card is up.
    pointed: Option<(Rect, Rect)>,
}

static POPUP: Popup = Popup::control(LABEL, "TFT Buddy Collab badge")
    .dragged(|settings, client, at| settings.windows.collab_pos = Some(centre_of(client, at)));

/// Taken after the planner's locks and before the stats'; never under [`POPUP`]'s lock.
static KNOWN: Mutex<Known> = Mutex::new(Known {
    group: None,
    badge: None,
    pointed: None,
});
/// Whether the screen reader sees a match, not the lobby, the queue or a loading screen. Without a
/// reader nothing says otherwise.
static MATCH_ON: AtomicBool = AtomicBool::new(true);
/// When the player's dock was last on the screen, Unix ms.
static DOCK_SEEN_MS: AtomicU64 = AtomicU64::new(0);

pub fn create(app: &AppHandle) -> tauri::Result<()> {
    POPUP.create(app, (WIDTH, HEIGHT))
}

/// Where the match's Collab group stands now.
pub fn group(app: &AppHandle, status: &CollabStatus, catalog: &Arc<Catalog>) {
    let mut known = lock(&KNOWN);
    known.group = of_group(status, catalog);
    sync(app, &mut known);
}

/// Whether a match is on the screen: the badge shows over nothing else.
pub fn match_on(on: bool) {
    MATCH_ON.store(on, Ordering::Relaxed);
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
        events::COLLAB_BADGE.send_to(app, LABEL, &badge);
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
    let badge = CollabBadge {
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
    fn with(&self, late: Option<Late>, finishes: &[Finish]) -> CollabBadge {
        let finish = |f: &Finish| {
            let mut units = named(&f.unit_ids, &self.unit_ids, &self.catalog);
            units.sort_by(|a, b| (!a.grouped, a.cost, &a.name).cmp(&(!b.grouped, b.cost, &b.name)));
            BadgeFinish {
                units,
                top2: f.top2,
            }
        };
        CollabBadge {
            late,
            finishes: finishes.iter().take(FINISHES).map(finish).collect(),
            ..self.badge.clone()
        }
    }
}

/// Shows the badge over this client area while there is one and the dock is up, or hides it.
pub fn follow(app: &AppHandle, client: Option<Rect>) {
    let playing = MATCH_ON.load(Ordering::Relaxed)
        && dock_there(DOCK_SEEN_MS.load(Ordering::Relaxed), now_ms());
    let badge = lock(&KNOWN).badge.as_ref().map(|b| b.late.is_none());
    let bare = badge.filter(|_| playing);
    let change = POPUP.follow(app, |settings| {
        let client = client.filter(|_| settings.collab_badge)?;
        Some(rect(client, bare?, settings))
    });
    if change == Some(Change::Hide) {
        // Its window won't hear the pointer leave.
        let mut known = lock(&KNOWN);
        known.pointed = None;
        send_card(app, &known);
    }
}

/// Where the badge goes: its centre at the spot it was left at, or the first one, inside the client
/// area.
fn rect(client: Rect, bare: bool, settings: &Settings) -> Rect {
    let unit = unit(client);
    let width = (if bare { WIDTH_BARE } else { WIDTH } * unit).round() as u32;
    let height = (HEIGHT * unit).round() as u32;
    let first = Spot {
        x: (0.5 + RIGHT_OF_MIDDLE * unit / f64::from(client.width)) as f32,
        y: (DOWN / 1440.0) as f32,
    };
    let spot = settings.windows.collab_pos.unwrap_or(first);
    let (x, y) = centred_at(client, spot, width, height);
    Rect {
        x,
        y,
        width,
        height,
    }
}

fn send_card(app: &AppHandle, known: &Known) {
    events::COLLAB_CARD.send_to(app, overlay::LABEL, &known.card());
}

impl Known {
    /// The card to draw, while the pointer is over the badge.
    fn card(&self) -> Option<CollabCard<'_>> {
        let (client, at) = self.pointed?;
        Some(card(self.badge.as_ref()?, client, at))
    }
}

/// The badge as it is now, for a window that just loaded.
#[tauri::command(rename_all = "snake_case")]
pub fn collab_badge() -> Option<CollabBadge> {
    lock(&KNOWN).badge.clone()
}

/// The pointer is over the badge, or has left it.
#[tauri::command(rename_all = "snake_case")]
pub fn collab_card(app: AppHandle, shared: tauri::State<'_, Arc<Shared>>, on: bool) {
    let client = game_rect(&shared).filter(|_| on);
    let mut known = lock(&KNOWN);
    known.pointed = client.zip(POPUP.shown());
    send_card(&app, &known);
}

fn card(badge: &CollabBadge, client: Rect, at: Rect) -> CollabCard<'_> {
    let (cw, ch) = (f64::from(client.width), f64::from(client.height));
    CollabCard {
        badge,
        x: f64::from(at.x - client.x) / cw,
        y: f64::from(at.y - client.y) / ch,
        w: f64::from(at.width) / cw,
        h: f64::from(at.height) / ch,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Windows;
    use crate::windows::native_window::rect_at;
    use buddy_set::CollabGroups;

    const CLIENT: Rect = rect_at(100, 50, 3440, 1440);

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
            let client = Rect { width, ..CLIENT };
            let at = rect(client, false, &Settings::default());
            let off_middle = at.x + at.width as i32 / 2 - (100 + width as i32 / 2);
            // The lock is 608 to 711 right of the middle, and its top 1173 down.
            assert!(off_middle > 608 && off_middle < 711);
            assert!(at.y + at.height as i32 <= 50 + 1173);
        }
    }

    #[test]
    fn it_stays_where_it_was_left_with_a_number_or_without() {
        let first = rect(CLIENT, false, &Settings::default());
        assert_eq!((first.width, first.height), (112, 46));
        let dragged = Rect {
            x: first.x + 700,
            y: first.y - 300,
            ..first
        };
        let settings = Settings {
            windows: Windows {
                collab_pos: Some(centre_of(CLIENT, dragged)),
                ..Windows::default()
            },
            ..Settings::default()
        };
        assert_eq!(rect(CLIENT, false, &settings), dragged);
        let bare = rect(CLIENT, true, &settings);
        let middle = |r: Rect| (r.x + r.width as i32 / 2, r.y);
        assert_eq!(middle(bare), middle(dragged));
    }

    #[test]
    fn the_card_knows_where_the_badge_is_in_the_game() {
        let group = of_group(&status(Some(0)), &Arc::new(Catalog::bundled())).unwrap();
        let card = card(
            &group.badge,
            CLIENT,
            rect_at(100 + 1720, 50 + 360, 344, 144),
        );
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
        known.pointed = Some((CLIENT, rect_at(100, 50, 112, 46)));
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
