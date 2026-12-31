//! The match being played: when one begins and is over, the champions ticked off in it, and its
//! Collab group.
//!
//! Ticks and Collab are forgotten when the match is over (`buddy_planner::this_match`), the units
//! held when the next one starts, and an empty plan becomes active when the last one is over and
//! when a new game process opens. No read of an ended capture arrives (`crate::live::handoff`), so
//! the last game's can't land in the next one's.
//!
//! What is sent of it is sent under its lock, so the windows get it in the order it was decided.

use std::path::Path;

use buddy_match::{CollabSign, Latest, Sight};
use buddy_planner::api::events;
use buddy_planner::{
    CollabPickArgs, CollabStatus, DoneArgs, LastGame, Match, PlanStore, Said, ShopFrame,
};
use tauri::Emitter;

use super::Planner;
use crate::locks::lock;
use crate::status::now_ms;
use crate::windows::{collab_badge, panel};

/// The last game process seen and whether a match is under way in it ([`LastGame`]), for the app's
/// next start.
pub(super) const MATCH_FILE: &str = "match-in-play";

pub(super) struct ThisMatch {
    pub(super) known: Match,
    /// The Collab status last sent as `planner://collab`.
    collab_sent: Option<CollabStatus>,
    /// The game [`MATCH_FILE`] has.
    on_disk: Option<LastGame>,
}

impl ThisMatch {
    /// The match that was under way when the app last ran, if the file at `path` tells of one.
    pub(super) fn resume(path: &Path) -> Self {
        let text = std::fs::read_to_string(path).ok();
        let on_disk = text.and_then(|text| text.parse().ok());
        Self {
            known: Match::resume(on_disk, now_ms()),
            collab_sent: None,
            on_disk,
        }
    }
}

/// When [`Planner::sync_collab`] sends.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Notify {
    Always,
    IfChanged,
}

impl Planner {
    /// The game process the follow thread sees (`None`: no game window). A new one starts a new
    /// match at once, whether or not the shop is being read, so nothing the player set last game
    /// carries over and nothing set early in this one is forgotten at its first read.
    pub fn note_game(&self, game: Option<u32>) {
        {
            let mut this_match = lock(&self.this_match);
            if game.is_none() {
                this_match.known.no_game(now_ms());
            }
            if this_match.known.new_game(game) {
                self.match_began(&mut this_match, now_ms());
            }
        }
        self.follow_match();
    }

    /// Takes in a read of the shop, in frames of the game process `pid`.
    pub(super) fn note_shop(&self, frame: &ShopFrame, pid: u32) {
        {
            let mut this_match = lock(&self.this_match);
            let new_game = this_match.known.new_game(Some(pid));
            let away_ms = this_match.known.shop_read(frame);
            if let Some(ms) = away_ms {
                log::info!("planner: a new match (the shop was away {}s)", ms / 1000);
            }
            if new_game || away_ms.is_some() {
                // The cleared status first, so the windows see the new match start empty.
                self.match_began(&mut this_match, frame.t_ms);
            }
            // The status is worked out again only when the evidence changed.
            if let Some(groups) = &self.collab_groups
                && this_match.known.note_collab(groups, &self.catalog, frame)
            {
                self.sync_collab(&mut this_match, Notify::IfChanged);
            }
        }
        if let Some(log) = &self.star_log {
            let _span = buddy_perf::span("star_log.shop");
            lock(log).shop(frame);
        }
    }

    /// Whether a match is under way: from its first shop until that has been gone a while.
    pub fn match_on(&self) -> bool {
        let last = lock(&self.this_match).known.last_game();
        last.is_some_and(|game| game.in_play)
    }

    /// Brings [`MATCH_FILE`] in step with the match, and makes an empty plan active once the
    /// active one's match is over or a new game process opened. Called with no lock held, after
    /// anything that may end a match.
    pub(super) fn follow_match(&self) {
        let over = {
            let mut this_match = lock(&self.this_match);
            let last = this_match.known.last_game();
            if let Some(game) = last
                && last != this_match.on_disk
            {
                this_match.on_disk = last;
                self.write_match(game);
            }
            let over = this_match.known.take_over();
            if over {
                self.sync_collab(&mut this_match, Notify::IfChanged);
                self.send_done(&this_match.known);
            }
            over
        };
        if !over {
            return;
        }
        self.forget_board(now_ms());
        if let Some(state) = self.change_if(|store| store.start_empty(now_ms())) {
            log::info!(
                "planner: a match is over or a new game opened; \"{}\" is active",
                state.active.name
            );
        }
    }

    fn write_match(&self, game: LastGame) {
        if let Err(e) = std::fs::write(&self.match_path, game.to_string()) {
            log::warn!("planner: couldn't update {MATCH_FILE}: {e}");
        }
    }

    /// The last match was just forgotten: the windows hear so, and the strip, the board Snapshot
    /// copies and the star log start over.
    fn match_began(&self, this_match: &mut ThisMatch, t_ms: u64) {
        this_match.known.began(t_ms);
        self.sync_collab(this_match, Notify::IfChanged);
        self.send_done(&this_match.known);
        lock(&self.strip).holding.clear();
        self.forget_board(t_ms);
        if let Some(log) = &self.star_log {
            lock(log).new_match(t_ms);
        }
    }

    /// The champions the player ticked off this match.
    pub fn done(&self) -> Vec<String> {
        lock(&self.this_match)
            .known
            .done()
            .iter()
            .cloned()
            .collect()
    }

    /// Ticks a champion off, or takes the tick back. The next shop read, moments away, has the
    /// marks to match.
    pub fn set_done(&self, args: DoneArgs) -> Vec<String> {
        let this_match = &mut lock(&self.this_match).known;
        let known = self.catalog.unit(&args.unit_id).is_some();
        if known && this_match.done().contains(&args.unit_id) != args.done {
            log::info!(
                "planner: {} ticked {}",
                args.unit_id,
                if args.done { "off" } else { "back on" }
            );
            if let Some(log) = &self.star_log {
                lock(log).tick(&args.unit_id, args.done, now_ms());
            }
            this_match.say(Said::Done(args));
        }
        self.send_done(this_match)
    }

    /// Sends `planner://done`, shows it on the plan strip, and returns it. Called with the match's
    /// lock held, as [`Planner::sync_collab`] is.
    fn send_done(&self, this_match: &Match) -> Vec<String> {
        let done: Vec<String> = this_match.done().iter().cloned().collect();
        let _ = self.app.emit(events::DONE, &done);
        self.tick_strip(this_match.done());
        done
    }

    /// What's seen of the live match, for the plan strip, Snapshot, the Collab badge and the star
    /// log. `show_strip`: the strip may show now.
    pub fn sight(&self, sight: Sight<'_>, show_strip: bool) {
        collab_badge::match_on(matches!(sight, Sight::Match(_)));
        let state = match sight {
            Sight::Match(state) => state,
            Sight::Loading => {
                self.loading();
                return self.hide_strip();
            }
            Sight::Nothing => return self.hide_strip(),
        };
        if let Some(level) = &state.level {
            collab_badge::dock_seen(level.as_of_ms);
        }
        self.sync_strip(state, show_strip);
        self.sync_board(state);
        self.note_collab(&state.collab);
        let Some(log) = &self.star_log else { return };
        let _span = buddy_perf::span("star_log.state");
        let wanted = self.wanted();
        lock(log).state(state, &wanted, now_ms());
    }

    /// A match's loading screen is up: everything of the last one goes now, not at the first shop,
    /// and so does a blank board left up beside a comp.
    fn loading(&self) {
        {
            let mut this_match = lock(&self.this_match);
            let now = now_ms();
            if !this_match.known.loading(now) {
                return;
            }
            log::info!("planner: a new match is loading");
            self.match_began(&mut this_match, now);
        }
        self.follow_match();
        // With the planner open, the player may be about to fill it.
        if panel::is_open() {
            return;
        }
        if let Some(state) = self.change_if(PlanStore::leave_unused) {
            log::info!(
                "planner: an unused board closed; \"{}\" is active",
                state.active.name
            );
        }
    }

    /// Takes what the game's own panels have told of Collab.
    fn note_collab(&self, signs: &[Latest<CollabSign>]) {
        let Some(groups) = &self.collab_groups else {
            return;
        };
        let mut this_match = lock(&self.this_match);
        let known = &mut this_match.known;
        let mut changed = false;
        for Latest { value, as_of_ms } in signs {
            changed |= match value {
                CollabSign::Everyone(ids) => groups
                    .groups
                    .iter()
                    .position(|group| group == ids)
                    .is_some_and(|group| known.note_collab_tooltip(group, *as_of_ms)),
                CollabSign::Unit { unit_id, has } => {
                    known.note_collab_panel(groups, unit_id, *has, *as_of_ms)
                }
            };
        }
        if changed {
            self.sync_collab(&mut this_match, Notify::IfChanged);
        }
    }

    /// Whether the cards' trait lines could still say something: only the Collab group comes from
    /// them, and once it's known it stays.
    pub(super) fn wants_traits(&self) -> bool {
        self.collab_groups.is_some() && !lock(&self.this_match).known.collab_settled()
    }

    /// Where this game's Collab group stands; `None` when the set has no known groups.
    pub fn collab(&self) -> Option<CollabStatus> {
        let groups = self.collab_groups.as_ref()?;
        Some(lock(&self.this_match).known.collab(groups, &self.catalog))
    }

    /// Picks this game's Collab group, or (`None`) goes back to what the game shows.
    pub fn pick_collab(&self, args: CollabPickArgs) -> Option<CollabStatus> {
        let mut this_match = lock(&self.this_match);
        this_match.known.say(Said::Collab(args.group));
        self.sync_collab(&mut this_match, Notify::Always)
    }

    /// Sends `planner://collab` (always, or only when it changed since the last send), and
    /// returns it. Called with the match's lock held, so the windows get the statuses in the
    /// order they were made: an older one never lands after a newer.
    fn sync_collab(&self, this_match: &mut ThisMatch, when: Notify) -> Option<CollabStatus> {
        let groups = self.collab_groups.as_ref()?;
        let status = this_match.known.collab(groups, &self.catalog);
        if when == Notify::IfChanged && this_match.collab_sent.as_ref() == Some(&status) {
            return Some(status);
        }
        // What the game has shown, each time it changes: the log says why a group was settled.
        log::info!(
            "planner: Collab group {:?}, told {:?} ({} left, {} against); with {:?}; without {:?}",
            status.group,
            status.told,
            status.left.len(),
            status.against,
            status.seen,
            status.ruled_out
        );
        this_match.collab_sent = Some(status.clone());
        let _ = self.app.emit(events::COLLAB, &status);
        collab_badge::group(&self.app, &status, &self.catalog);
        Some(status)
    }
}
