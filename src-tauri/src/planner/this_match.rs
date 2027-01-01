//! The match being played: when it begins and when it's over, the champions ticked off in it, and
//! its Collab group.
//!
//! When the match is over (`buddy_planner::this_match` says when), the ticks and the Collab group
//! are forgotten, and so are the unsaved plans the player hasn't changed since. The units the player
//! held are forgotten when the next match begins. A read
//! of a capture that has ended never gets here (`crate::live::handoff`), so no old game's shop
//! counts in a new one.
//!
//! The windows are told under the match's lock, so they hear things in the order they happened.
//! Logging is at debug level only, so a release build writes down nothing it read
//! (docs/compliance.md).

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use buddy_match::MatchUpdate;
use buddy_planner::{
    Change, CollabPickArgs, CollabStatus, DoneArgs, LastGame, Match, PlanStore, Said, ShopFrame,
};
use buddy_set::Catalog;
use buddy_system::{now_ms, write_atomic};

use super::Planner;
use super::news::News;
use crate::locks::lock;
use crate::windows::panel;

/// Where the planner keeps the last game process seen and the match under way in it ([`LastGame`]),
/// for the app's next start.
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
    /// How far the shop's time there may fall behind, ms, if the app is killed: a plan last changed
    /// then outlives the match it was for.
    const BEHIND_MS: u64 = 30_000;

    pub(super) fn open(path: PathBuf) -> Self {
        let text = std::fs::read_to_string(&path).ok();
        Self {
            path,
            on_disk: text.and_then(|text| text.parse().ok()),
            retry_at: None,
        }
    }

    /// Writes the last game seen, unless the file is close enough or just couldn't be written.
    fn keep(&mut self, game: LastGame, now: Instant) {
        if self.is_close(game) || self.retry_at.is_some_and(|at| now < at) {
            return;
        }
        self.write(game, now);
    }

    /// It has `game`, but for a shop's time within [`MatchFile::BEHIND_MS`].
    fn is_close(&self, game: LastGame) -> bool {
        self.on_disk.is_some_and(|there| {
            there.pid == game.pid
                && match (there.shop_ms, game.shop_ms) {
                    (Some(there), Some(now)) => now.abs_diff(there) < Self::BEHIND_MS,
                    (there, now) => there == now,
                }
        })
    }

    /// Writes the last game seen.
    pub(super) fn write(&mut self, game: LastGame, now: Instant) {
        let written = write_atomic(&self.path, game.to_string().as_bytes());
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
        let now = now_ms();
        let change = self.note_match(now, |known| match game {
            None => known.no_game(now),
            Some(pid) => known.game(pid, now),
        });
        self.settle(change);
    }

    /// Takes in a read of the shop, in frames of the game process `pid`. Returns what it did to the
    /// match, for [`Planner::settle`].
    pub(super) fn note_shop(&self, frame: &ShopFrame, pid: u32) -> Option<Change> {
        if frame.visible {
            (self.tell)(News::Dock(frame.t_ms));
        }
        let change = self.note_match(frame.t_ms, |known| known.shop_read(pid, frame));
        // After the cleared status, so the windows see the new match start empty.
        self.note_collab(|known| known.note_cards(frame));
        if let Some(log) = &self.star_log {
            let _span = buddy_perf::span("star_log.shop");
            lock(log).shop(frame);
        }
        change
    }

    /// Whether a match is under way: from its first shop until that has been gone a while.
    pub fn match_on(&self) -> bool {
        lock(&self.this_match).known.in_play()
    }

    /// Takes in what was seen of the game at `t_ms`. When that made it forget the last match, the
    /// windows hear so, and so does the board Snapshot copies; the strip and the star log start over
    /// with a new one. Returns what it did, for [`Planner::settle`].
    fn note_match(
        &self,
        t_ms: u64,
        note: impl FnOnce(&mut Match) -> Option<Change>,
    ) -> Option<Change> {
        let mut this_match = lock(&self.this_match);
        let change = note(&mut this_match.known)?;
        log::debug!("planner: match change: {change:?}");
        self.sync_collab(&mut this_match, Notify::IfChanged);
        self.send_done(&this_match.known);
        self.forget_board(t_ms);
        if change.began {
            lock(&self.strip).holding.clear();
            if let Some(log) = &self.star_log {
                lock(log).new_match(t_ms);
            }
        }
        Some(change)
    }

    /// What may wait on the disk after the match was noted, called with no lock held: its file is
    /// brought in step, and its plans go if it was over.
    pub(super) fn settle(&self, change: Option<Change>) {
        self.keep_game(MatchFile::keep);
        if let Some(played_until) = change.and_then(|change| change.played_until)
            && let Some(state) = self.change_if(|store| store.end_match(played_until, now_ms()))
        {
            log::debug!(
                "planner: a match is over; \"{}\" is active",
                state.active.name
            );
        }
    }

    /// Brings the match's file in step: with `write` the last game seen.
    pub(super) fn keep_game(&self, write: impl FnOnce(&mut MatchFile, LastGame, Instant)) {
        let mut file = lock(&self.match_file);
        let last = lock(&self.this_match).known.last_game();
        if let Some(game) = last {
            write(&mut file, game, Instant::now());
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
            log::debug!(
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
    pub fn match_update(&self, update: MatchUpdate<'_>, show_strip: bool) {
        (self.tell)(News::InMatch(matches!(update, MatchUpdate::Match(_))));
        let state = match update {
            MatchUpdate::Match(state) => state,
            MatchUpdate::Loading => {
                self.loading();
                return self.hide_strip();
            }
            MatchUpdate::Nothing => return self.hide_strip(),
        };
        if let Some(level) = &state.level {
            (self.tell)(News::Dock(level.as_of_ms));
        }
        self.sync_strip(state, show_strip);
        self.sync_board(state);
        self.note_collab(|known| known.note_signs(&state.collab));
        let Some(log) = &self.star_log else { return };
        let _span = buddy_perf::span("star_log.state");
        let wanted = self.wanted();
        lock(log).state(state, &wanted, now_ms());
    }

    /// A match's loading screen is up: everything of the last one goes now, not at the first shop,
    /// and so does a blank board left up beside a comp.
    fn loading(&self) {
        let now = now_ms();
        let change = self.note_match(now, |known| known.loading(now));
        if change.is_none() {
            return;
        }
        self.settle(change);
        // With the planner open, the player may be about to fill it.
        if panel::is_open() {
            return;
        }
        if let Some(state) = self.change_if(PlanStore::leave_unused) {
            log::debug!(
                "planner: an unused board closed; \"{}\" is active",
                state.active.name
            );
        }
    }

    /// Takes in what the shop's cards or the game's own panels tell of Collab. `note` says whether
    /// that's news: only then is the status worked out again.
    fn note_collab(&self, note: impl FnOnce(&mut Match) -> bool) {
        let mut this_match = lock(&self.this_match);
        if note(&mut this_match.known) {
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
        log::debug!(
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
            shop_ms: Some(1_000),
        };
        let kept = || MatchFile::open(folder.join(MatchFile::NAME)).on_disk;
        let start = Instant::now();
        std::fs::write(&folder, "in its way").unwrap();
        file.keep(game, start);
        std::fs::remove_file(&folder).unwrap();
        file.keep(game, start + Duration::from_millis(50));
        assert_eq!(kept(), None, "too soon");
        file.keep(game, start + MatchFile::RETRY);
        assert_eq!(kept(), Some(game));
    }

    /// The shop is read many times a second.
    #[test]
    fn the_shops_time_is_written_now_and_then() {
        let dir = TempDir::new("match-file-shop");
        let mut file = MatchFile::open(dir.join(MatchFile::NAME));
        let now = Instant::now();
        let mut kept = |pid, shop_ms| {
            file.keep(LastGame { pid, shop_ms }, now);
            MatchFile::open(dir.join(MatchFile::NAME)).on_disk.unwrap()
        };
        assert_eq!(kept(7, Some(1_000)).shop_ms, Some(1_000));
        assert_eq!(kept(7, Some(30_999)).shop_ms, Some(1_000));
        assert_eq!(kept(7, Some(31_000)).shop_ms, Some(31_000));
        // A reconnect, and the match's end.
        assert_eq!(kept(8, Some(31_000)).pid, 8);
        assert_eq!(kept(8, None).shop_ms, None);
    }
}
