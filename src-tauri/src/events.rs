//! What Rust tells the windows unasked: each event's name and what it carries. The UI's copy of the
//! list is generated from this one (`contract.rs`).

use std::marker::PhantomData;

use buddy_planner::{BoardSeen, CollabStatus, PlanState, PlanStrip};
use serde::Serialize;
use tauri::{AppHandle, Emitter};

use crate::planner::SentMarks;
use crate::status::Status;
use crate::windows::collab_badge::{CollabBadge, CollabCard};
use crate::windows::stats_window::StatePayload;
use crate::windows::ticks::TickBox;
use crate::windows::update_toast::Countdown;

/// An event that carries a `T`.
pub struct Event<T> {
    name: &'static str,
    carries: PhantomData<T>,
}

impl<T: Serialize> Event<T> {
    const fn new(name: &'static str) -> Self {
        Self {
            name,
            carries: PhantomData,
        }
    }

    /// Sends it to every window. One that can't be reached has nothing to update.
    pub fn send(&self, app: &AppHandle, payload: &T) {
        let _ = app.emit(self.name, payload);
    }

    pub fn send_to(&self, app: &AppHandle, window: &str, payload: &T) {
        let _ = app.emit_to(window, self.name, payload);
    }
}

macro_rules! events {
    ($($(#[doc = $doc:literal])+ $event:ident: $payload:ty = $name:literal;)+) => {
        $($(#[doc = $doc])+ pub const $event: Event<$payload> = Event::new($name);)+

        /// Every event, for the UI's copy of the list.
        #[cfg(test)]
        pub fn declare(contract: &mut crate::contract::Contract) {
            $(contract.event::<$payload>(&[$($doc),+], $name);)+
        }
    };
}

events! {
    /// Once a second, and at once when a setting changes.
    STATUS: Status = "status";
    /// Newer icons are on disk: ask for the manifest again.
    ART: () = "art";
    /// Newer game text is in use: ask again.
    GAMEDATA: () = "gamedata";
    /// The stats' overview changed: ask again.
    STATS: () = "stats";

    /// After any change: edits, and `dirty` or `error` changing.
    PLANNER_STATE: PlanState = "planner://state";
    /// To the overlay when they change, now and then while they don't, and on a watchdog clear.
    PLANNER_MARKS: SentMarks<'static> = "planner://marks";
    /// When what the game has shown of its Collab group or the player's pick changes, and when a new
    /// game starts.
    PLANNER_COLLAB: CollabStatus = "planner://collab";
    /// The champions ticked off, when they change, a new match's empty list included.
    PLANNER_DONE: Vec<String> = "planner://done";
    /// When the board Snapshot would copy gains or loses a unit, and when it's forgotten as its match
    /// is over.
    PLANNER_BOARD: BoardSeen = "planner://board";
    /// To the plan strip when it changes or hides, and now and then while it shows.
    PLANNER_STRIP: PlanStrip = "planner://strip";
    /// To the panel each time it opens, so it focuses and selects its search box.
    PLANNER_OPENED: () = "planner://opened";
    /// To the panel each time it closes: its page goes on behind the hidden window.
    PLANNER_CLOSED: () = "planner://closed";
    /// To the panel when the board chord opens it, so it takes a snapshot.
    PLANNER_SNAPSHOT: () = "planner://snapshot";
    /// To the panel, after `planner://opened`: show Settings.
    PANEL_SETTINGS: () = "panel://settings";

    /// The boxes to draw, to the ticks window.
    TICKS: Vec<TickBox> = "ticks://boxes";
    /// To the badge's own window; null while the match's group isn't known.
    COLLAB_BADGE: Option<CollabBadge> = "collab://badge";
    /// The card to draw over the game, or null, to the overlay.
    COLLAB_CARD: Option<CollabCard<'static>> = "collab://card";
    /// To the update card, while it counts down.
    UPDATE_COUNTDOWN: Countdown<'static> = "update://countdown";

    /// To dev builds' stats window.
    GAME_STATE: StatePayload<'static> = "gamestate://state";
    /// `true` every window of the performance log, for what was timed since the last; `false` when the
    /// log closes.
    PERF_BEAT: bool = "perf://beat";
}
