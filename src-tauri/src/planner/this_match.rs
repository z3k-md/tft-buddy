//! The match being played: when one begins and is over, the champions ticked off in it, and its
//! Collab group.
//!
//! Ticks and Collab are forgotten when the match is over (`buddy_planner::this_match`), the units
//! held when the next one starts, and an empty plan becomes active when the last one is over and
//! when a new game process opens. No read of an ended capture arrives (`crate::live::handoff`), so
//! the last game's can't land in the next one's.
//!
//! What is sent of it is sent under its lock, so the windows get it in the order it was decided.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use buddy_link::now_ms;
use buddy_match::{CollabSign, Latest, Sight};
use buddy_planner::{
    CollabPickArgs, CollabStatus, DoneArgs, LastGame, Match, PlanStore, Said, ShopFrame,
};
use buddy_set::Catalog;

use super::Planner;
use super::news::News;
use crate::locks::lock;
use crate::windows::{collab_badge, panel};

/// Where the planner keeps the last game process seen and whether a match is under way in it
/// ([`LastGame`]), for the app's next start.
pub(super) struct MatchFile {
    path: PathBuf,
    /// What it holds, as far as is known.
    pub(super) on_disk: Option<LastGame>,
    /// When to try again after a write that failed.
    retry_at: Option<Instant>,
}

impl MatchFile {
    pub(super) const NAME: &str = "match-in-play";
    const RETRY: Duration = Duration::from_secs(30);

    pub(super) fn open(path: PathBuf) -> Self {
        let text = std::fs::read_to_string(&path).ok();
        Self {
            path,
            on_disk: text.and_then(|text| text.parse().ok()),
            retry_at: None,
        }
    }

    /// Writes the last game seen, unless the file has it or just couldn't be written.
    fn keep(&mut self, game: LastGame, now: Instant) {
        if self.on_disk == Some(game) || self.retry_at.is_some_and(|at| now < at) {
            return;
        }
        let written = std::fs::write(&self.path, game.to_string());
        self.on_disk = written.is_ok().then_some(game);
        self.retry_at = written.is_err().then(|| now + Self::RETRY);
        if let Err(e) = written {
            log::warn!("planner: couldn't update {}: {e}", Self::NAME);
        }
    }
}

pub(super) struct ThisMatch {
    pub(super) known: Match,
    /// The Collab status last sent as `planner://collab`.
    collab_sent: Option<CollabStatus>,
}

impl ThisMatch {
    /// The match that was under way when the app last ran, if `last` tells of one.
    pub(super) fn resume(catalog: Arc<Catalog>, last: Option<LastGame>) -> Self {
        Self {
            known: Match::resume(catalog, last, now_ms()),
            collab_sent: None,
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
        let ended = {
            let mut this_match = lock(&self.this_match);
            let now = now_ms();
            let began = match game {
                None => {
                    this_match.known.no_game(now);
                    false
                }
                Some(pid) => this_match.known.game(pid, now),
            };
            self.tell_reset(&mut this_match, began, now)
        };
        self.settle(ended);
    }

    /// Takes in a read of the shop, in frames of the game process `pid`. Returns whether a match was
    /// over with it, for [`Planner::settle`].
    pub(super) fn note_shop(&self, frame: &ShopFrame, pid: u32) -> bool {
        let ended = {
            let mut this_match = lock(&self.this_match);
            let new_game = this_match.known.game(pid, frame.t_ms);
            let away_ms = this_match.known.shop_read(frame);
            if let Some(ms) = away_ms {
                log::info!("planner: a new match (the shop was away {}s)", ms / 1000);
            }
            // The cleared status first, so the windows see the new match start empty.
            let began = new_game || away_ms.is_some();
            let ended = self.tell_reset(&mut this_match, began, frame.t_ms);
            // The status is worked out again only when the evidence changed.
            if this_match.known.note_cards(frame) {
                self.sync_collab(&mut this_match, Notify::IfChanged);
            }
            ended
        };
        if let Some(log) = &self.star_log {
            let _span = buddy_perf::span("star_log.shop");
            lock(log).shop(frame);
        }
        ended
    }

    /// Whether a match is under way: from its first shop until that has been gone a while.
    pub fn match_on(&self) -> bool {
        let last = lock(&self.this_match).known.last_game();
        last.is_some_and(|game| game.in_play)
    }

    /// Called after each input to the match, under its lock: `began` when a new one did with it, at
    /// `t_ms`. When that or the end of one has just made it forget the last, the windows hear so, and
    /// so does the board Snapshot copies; the strip and the star log start over with the new one.
    /// Returns whether one was over.
    fn tell_reset(&self, this_match: &mut ThisMatch, began: bool, t_ms: u64) -> bool {
        let ended = this_match.known.take_ended();
        if began || ended {
            self.sync_collab(this_match, Notify::IfChanged);
            self.send_done(&this_match.known);
            self.forget_board(t_ms);
        }
        if began {
            lock(&self.strip).holding.clear();
            if let Some(log) = &self.star_log {
                lock(log).new_match(t_ms);
            }
        }
        ended
    }

    /// What may wait on the disk after an input to the match, called with no lock held: its file is
    /// brought in step, and an empty plan becomes active if a match was over or a new game opened.
    pub(super) fn settle(&self, ended: bool) {
        {
            let mut file = lock(&self.match_file);
            let last = lock(&self.this_match).known.last_game();
            if let Some(game) = last {
                file.keep(game, Instant::now());
            }
        }
        if ended && let Some(state) = self.change_if(|store| store.start_empty(now_ms())) {
            log::info!(
                "planner: a match is over or a new game opened; \"{}\" is active",
                state.active.name
            );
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
        (self.tell)(News::Done(&done));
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
        let ended = {
            let mut this_match = lock(&self.this_match);
            let now = now_ms();
            if !this_match.known.loading(now) {
                return;
            }
            log::info!("planner: a new match is loading");
            self.tell_reset(&mut this_match, true, now)
        };
        self.settle(ended);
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
        let mut this_match = lock(&self.this_match);
        if this_match.known.note_signs(signs) {
            self.sync_collab(&mut this_match, Notify::IfChanged);
        }
    }

    /// Whether the cards' trait lines are worth reading: only the Collab group comes from them.
    pub(super) fn wants_traits(&self) -> bool {
        lock(&self.this_match).known.wants_traits()
    }

    /// Where this game's Collab group stands; `None` when the set has no known groups.
    pub fn collab(&self) -> Option<CollabStatus> {
        lock(&self.this_match).known.collab()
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
        let status = this_match.known.collab()?;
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
        (self.tell)(News::Collab(&status));
        Some(status)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::testing::TempDir;

    #[test]
    fn a_game_that_couldnt_be_written_is_tried_again_after_a_pause() {
        let dir = TempDir::new("match-file");
        let folder = dir.join("later");
        let mut file = MatchFile::open(folder.join(MatchFile::NAME));
        let game = LastGame {
            pid: 7,
            in_play: true,
        };
        let kept = || MatchFile::open(folder.join(MatchFile::NAME)).on_disk;
        let start = Instant::now();
        file.keep(game, start);
        std::fs::create_dir(&folder).unwrap();
        file.keep(game, start + Duration::from_millis(50));
        assert_eq!(kept(), None, "too soon");
        file.keep(game, start + MatchFile::RETRY);
        assert_eq!(kept(), Some(game));
    }
}
