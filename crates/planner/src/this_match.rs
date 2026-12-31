//! What the app knows of the match being played: its Collab group and the champions the player ticked
//! off ([`Match`]), and when all of it is forgotten.
//!
//! That is as soon as the match is known to be over, not on a capture restart mid-match. TFT plays
//! match after match in one game process, so a new process is only one sign of it. Another is a
//! loading screen ([`Match::loading`]), and the last is the shop: away longer than it ever is within
//! a match ([`NEW_MATCH_AFTER_MS`]), the match is over, and the shop's return is the next one's
//! start. Away means not on screen, not merely unread: a bought-out shop, or one whose names don't
//! read, is still there. Whatever the player said while the shop was away (a Collab pick in the
//! loading screen) belongs to the match that follows.
//!
//! Each match also starts with an empty board. The board empties with the rest, not at the next
//! match's first shop, so a comp built in the queue stays ([`Match::take_over`]). It empties again when a
//! new game process opens, so a comp left active after the last game's matches isn't taken for one
//! built in this one's queue. The app may restart at any point, so it keeps [`Match::last_game`] on
//! disk and starts from it ([`Match::resume`]).

use std::collections::BTreeSet;
use std::fmt;
use std::str::FromStr;

use buddy_set::{Catalog, CollabGroups};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::collab::{Collab, CollabStatus};
use crate::shop::{ShopFrame, ShopSlot};

/// How long the shop must have been away, in captured time, for its return to start a new match:
/// longer than a carousel or a look at another board, shorter than the lobby, the queue and the
/// load between two matches.
const NEW_MATCH_AFTER_MS: u64 = 75_000;
/// The most one gap between reads adds to the shop's time away: a longer one is the capture
/// stopped (the game minimized), not the shop hidden. Unless the shop was away on both sides of
/// it: minimized from the lobby or the load and back to it, the whole gap was away.
const MAX_READ_GAP_MS: u64 = 5_000;
/// A shorter glimpse of a shop without a champion may be the dark bottom of a lobby or loading
/// screen passing for it.
const STEADY_MS: u64 = 100;
/// How long after the app's start the game may take to be found: past it, a match under way when
/// the app last ran is over.
const STARTUP_MS: u64 = 5_000;
/// How far a frame's shop may sit from the last real one and still count as it, as a share of
/// the client area: a pixel or two of read noise, not a different HUD offset.
const SPOT_TOLERANCE: f32 = 0.002;

/// What the match has shown of its Collab group, what the player ticked off, and when it started.
#[derive(Debug, Default)]
pub struct Match {
    /// The game process the match is in, or the last one seen.
    game: Option<u32>,
    /// Captured time since a read last showed the shop, ms; `None` before this match's first.
    shop_away_ms: Option<u64>,
    /// The last read's capture time, Unix ms.
    last_read_ms: Option<u64>,
    /// The last read showed the shop.
    shop_shown: bool,
    /// The cards' top-left corner when a champion was last read in the shop.
    spot: Option<(f32, f32)>,
    /// First consecutive sighting of the shop at `spot`.
    steady_since: Option<u64>,
    /// The next match's loading screen was seen since the shop was last shown.
    loaded: bool,
    /// The player's word given since the shop was last shown: on a new match it belongs to the
    /// new one, so it outlives forgetting the last.
    said_away: Vec<Said>,
    /// What this match has shown of its Collab group, and the player's pick.
    collab: Collab,
    /// When it began, Unix ms: what the game's panels showed before is the last match's.
    began_ms: u64,
    /// The champions the player ticked off this match: unit ids.
    done: BTreeSet<String>,
    /// The board is from a match under way: set by the match's first shop, until it's over.
    in_play: bool,
    /// The board's match is over and the board hasn't been emptied yet.
    board_over: bool,
    /// When the game's window was first found gone, Unix ms; `None` while it's there.
    gone_since: Option<u64>,
}

/// The last game process seen, kept on disk as text: its id, and [`OVER`] after it between matches.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LastGame {
    pub pid: u32,
    /// A match is under way in it.
    pub in_play: bool,
}

/// What follows the id of a [`LastGame`] with no match under way.
const OVER: &str = " over";

impl fmt::Display for LastGame {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}{}", self.pid, if self.in_play { "" } else { OVER })
    }
}

impl FromStr for LastGame {
    type Err = std::num::ParseIntError;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let text = text.trim();
        let over = text.strip_suffix(OVER);
        Ok(LastGame {
            pid: over.unwrap_or(text).parse()?,
            in_play: over.is_none(),
        })
    }
}

/// `planner_done`'s arguments: the player ticks a champion off (they have the stars they want, so
/// its marks stop for the rest of the match), or takes the tick back.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct DoneArgs {
    /// A [`buddy_set::CatalogUnit`] id.
    pub unit_id: String,
    pub done: bool,
}

/// One thing the player said about the match.
#[derive(Debug, Clone, PartialEq)]
pub enum Said {
    /// This game's Collab group; `None` goes back to what the game shows.
    Collab(Option<usize>),
    /// A champion ticked off, or its tick taken back.
    Done(DoneArgs),
}

impl Match {
    /// The game the app last saw when it last ran ([`Match::last_game`]), and the match under way in
    /// it, taken up again at `now_ms`.
    pub fn resume(last: Option<LastGame>, now_ms: u64) -> Match {
        let game = last.map(|g| g.pid);
        if !last.is_some_and(|g| g.in_play) {
            return Match {
                game,
                ..Match::default()
            };
        }
        Match {
            game,
            in_play: true,
            // Its shop was on screen, so a lobby from here on counts.
            shop_away_ms: Some(0),
            gone_since: Some(now_ms.saturating_sub(NEW_MATCH_AFTER_MS - STARTUP_MS)),
            ..Match::default()
        }
    }

    /// The last game process seen; `None` before the first.
    pub fn last_game(&self) -> Option<LastGame> {
        let in_play = self.in_play;
        self.game.map(|pid| LastGame { pid, in_play })
    }

    /// Whether a match is over, or a new game process opened: its Collab and ticks are forgotten, and
    /// the board should be emptied now. True once for each.
    pub fn take_over(&mut self) -> bool {
        std::mem::take(&mut self.board_over)
    }

    /// There is no game window at `now_ms`. Gone for [`NEW_MATCH_AFTER_MS`], its match is over; a
    /// shorter time may be a crash and a reconnect.
    pub fn no_game(&mut self, now_ms: u64) {
        let since = *self.gone_since.get_or_insert(now_ms);
        if now_ms.saturating_sub(since) >= NEW_MATCH_AFTER_MS {
            self.end(now_ms);
        }
    }

    /// A loading screen is up at `t_ms`: a new match, whose shop is still to come. Returns whether it
    /// was the first sight of it.
    pub fn loading(&mut self, t_ms: u64) -> bool {
        if std::mem::replace(&mut self.loaded, true) {
            return false;
        }
        self.shop_shown = false;
        self.end(t_ms);
        self.forget();
        // The shop's return is this match's first, however long the load.
        self.shop_away_ms = None;
        true
    }

    /// The game process now in front. A new one is a new match: the last game's Collab and ticks
    /// are done, and so is the board, even one made active after its last match. (The first game
    /// ever seen keeps those set before it.) Returns whether anything was forgotten.
    pub fn new_game(&mut self, game: Option<u32>) -> bool {
        if game.is_none() {
            return false;
        }
        self.gone_since = None;
        if game == self.game {
            return false;
        }
        let forget = self.game.is_some();
        if forget {
            self.in_play = false;
            self.board_over = true;
            self.loaded = false;
            self.said_away.clear();
            self.forget();
            self.shop_away_ms = None;
        }
        self.game = game;
        forget
    }

    /// The player's word on the match: kept, and remembered if the shop is away, in case a new
    /// match is found when it comes back.
    pub fn say(&mut self, said: Said) {
        self.keep(&said);
        if !self.shop_shown {
            self.said_away.push(said);
        }
    }

    fn keep(&mut self, said: &Said) {
        match said {
            Said::Collab(group) => self.collab.pick(*group),
            Said::Done(DoneArgs { unit_id, done }) => {
                if *done {
                    self.done.insert(unit_id.clone());
                } else {
                    self.done.remove(unit_id);
                }
            }
        }
    }

    /// A shop read. Once the shop has been away for [`NEW_MATCH_AFTER_MS`] the match is over, and
    /// its return is a new one, unless a loading screen already began that: the last one's Collab and
    /// ticks are done, though what the player said since the shop went away stays. Returns how long
    /// the shop was away, ms, when a new match began.
    pub fn shop_read(&mut self, frame: &ShopFrame) -> Option<u64> {
        let t_ms = frame.t_ms;
        let shown = self.shows_shop(frame);
        let gap = self
            .last_read_ms
            .map_or(0, |last| t_ms.saturating_sub(last));
        // A long gap is the capture stopped; it was all away only if the shop was away on both sides.
        let away_gap = if gap > MAX_READ_GAP_MS && (shown || self.shop_shown) {
            MAX_READ_GAP_MS
        } else {
            gap
        };
        self.last_read_ms = Some(t_ms);
        let was_shown = std::mem::replace(&mut self.shop_shown, shown);
        if !shown {
            if let Some(away) = &mut self.shop_away_ms {
                *away += away_gap;
                if *away >= NEW_MATCH_AFTER_MS {
                    self.end(t_ms);
                }
            }
            return None;
        }
        let away = self.shop_away_ms.replace(0).unwrap_or(0) + if was_shown { 0 } else { away_gap };
        let new_match = away >= NEW_MATCH_AFTER_MS;
        if new_match {
            self.end(t_ms);
            self.forget();
        }
        self.loaded = false;
        self.said_away.clear();
        self.in_play = self.game.is_some();
        new_match.then_some(away)
    }

    /// Where this game's Collab group stands.
    pub fn collab(&self, groups: &CollabGroups, catalog: &Catalog) -> CollabStatus {
        self.collab.status(groups, catalog)
    }

    /// Takes what a shop read says of the Collab group. Returns whether the evidence changed.
    pub fn note_collab(
        &mut self,
        groups: &CollabGroups,
        catalog: &Catalog,
        frame: &ShopFrame,
    ) -> bool {
        self.collab.note_shop(groups, catalog, frame)
    }

    /// This game's Collab group is known past doubt.
    pub fn collab_settled(&self) -> bool {
        self.collab.settled()
    }

    /// The match began at `t_ms`: what was seen earlier isn't this one's.
    pub fn began(&mut self, t_ms: u64) {
        self.began_ms = t_ms;
    }

    /// Takes the group that Collab's tooltip showed at `t_ms`. Returns whether the evidence changed.
    pub fn note_collab_tooltip(&mut self, group: usize, t_ms: u64) -> bool {
        t_ms >= self.began_ms && self.collab.note_tooltip(group)
    }

    /// Takes whether a unit has Collab, as its panel said at `t_ms`. Returns whether the evidence
    /// changed.
    pub fn note_collab_panel(
        &mut self,
        groups: &CollabGroups,
        unit_id: &str,
        has: bool,
        t_ms: u64,
    ) -> bool {
        t_ms >= self.began_ms && self.collab.note_panel(groups, unit_id, has)
    }

    /// The champions the player ticked off this match: unit ids.
    pub fn done(&self) -> &BTreeSet<String> {
        &self.done
    }

    /// The frame shows the shop: a trusted read of a champion card, or a few reads in a row of a
    /// shop where the last one with a champion was (bought out, or its names unread). The
    /// visibility check alone isn't enough: before the first shop (1-1) and in the lobby, the
    /// dark bottom of the screen can pass it now and then.
    fn shows_shop(&mut self, frame: &ShopFrame) -> bool {
        if !frame.visible {
            self.steady_since = None;
            return false;
        }
        let corner = shop_corner(frame);
        if frame.slots.iter().any(ShopSlot::named) {
            self.spot = Some(corner);
            self.steady_since.get_or_insert(frame.t_ms);
            return true;
        }
        if !self.spot.is_some_and(|s| near(s, corner)) {
            self.steady_since = None;
            return false;
        }
        let since = *self.steady_since.get_or_insert(frame.t_ms);
        frame.t_ms.saturating_sub(since) >= STEADY_MS
    }

    /// The match under way, if there was one, is over at `t_ms`: what it showed is forgotten, and
    /// the game's panels, which may still be telling of it, aren't taken at their word.
    fn end(&mut self, t_ms: u64) {
        if std::mem::take(&mut self.in_play) {
            self.board_over = true;
            self.began(t_ms);
            self.forget();
        }
    }

    /// The Collab group and the ticks go, but for what the player said since the shop went away.
    fn forget(&mut self) {
        self.collab.clear();
        self.done.clear();
        let said = std::mem::take(&mut self.said_away);
        for s in &said {
            self.keep(s);
        }
        self.said_away = said;
    }
}

/// Two shops sit in the same place, within [`SPOT_TOLERANCE`].
fn near(a: (f32, f32), b: (f32, f32)) -> bool {
    (a.0 - b.0).abs() <= SPOT_TOLERANCE && (a.1 - b.1).abs() <= SPOT_TOLERANCE
}

/// The top-left corner of a frame's five cards.
fn shop_corner(frame: &ShopFrame) -> (f32, f32) {
    let rects = frame.slots.iter().map(|s| s.rect);
    rects.fold((1.0, 1.0), |(x, y), r| (r.x.min(x), r.y.min(y)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shop::{NormRect, SlotKind};

    #[test]
    fn a_new_game_process_forgets_the_last_matchs_pick() {
        let mut g = Match::default();
        let pick = |g: &mut Match| g.collab.pick(Some(PICK));
        // Set before the app's first game: kept into it.
        pick(&mut g);
        assert!(!g.new_game(Some(1)));
        assert_eq!(g.collab.picked, Some(PICK));
        // No game window, or the same game after a capture restart: nothing forgotten.
        assert!(!g.new_game(None));
        assert!(!g.new_game(Some(1)));
        assert_eq!(g.collab.picked, Some(PICK));
        // The next game, with no shop read between the two: forgotten at once.
        assert!(g.new_game(Some(2)));
        assert_eq!(g.collab.picked, None);
        // Set early in a game: kept while it lasts.
        pick(&mut g);
        assert!(!g.new_game(Some(2)));
        assert_eq!(g.collab.picked, Some(PICK));
    }

    #[test]
    fn what_the_last_match_showed_of_collab_isnt_the_next_ones() {
        let groups = CollabGroups::bundled();
        let mut g = Match::default();
        assert!(g.note_collab_tooltip(3, 100));
        g.forget();
        g.began(500);
        assert!(!g.note_collab_tooltip(3, 100), "told again");
        assert!(!g.note_collab_panel(&groups, "DA_Jinx19", true, 499));
        assert!(g.note_collab_panel(&groups, "DA_Jinx19", true, 500));
        assert!(g.note_collab_tooltip(4, 600));
    }

    /// A shop read at `t_ms`: every card `kind` (a resolved one is Jinx), the shop at `x`.
    fn read_at(t_ms: u64, kind: SlotKind, x: f32) -> ShopFrame {
        ShopFrame {
            epoch: 1,
            seq: 0,
            t_ms,
            visible: true,
            slots: std::array::from_fn(|i| ShopSlot {
                kind,
                candidate_ids: if kind == SlotKind::Resolved {
                    vec!["DA_Jinx19".into()]
                } else {
                    vec![]
                },
                changed: false,
                rect: NormRect {
                    x: x + i as f32 * 0.1,
                    y: 0.86,
                    w: 0.09,
                    h: 0.12,
                },
                traits: None,
                confirmed: false,
            }),
        }
    }

    fn shop(t_ms: u64) -> ShopFrame {
        read_at(t_ms, SlotKind::Resolved, 0.25)
    }

    #[test]
    fn a_fast_glimpse_of_an_unread_shop_is_still_a_blip() {
        let mut g = Match::default();
        assert!(g.shows_shop(&shop(0)));
        assert!(!g.shows_shop(&hidden(50)));
        for t in [100, 117, 134, 199, 200] {
            let read = read_at(t, SlotKind::Unknown, 0.25);
            assert_eq!(g.shows_shop(&read), t >= 200);
        }
    }

    fn hidden(t_ms: u64) -> ShopFrame {
        ShopFrame {
            visible: false,
            ..read_at(t_ms, SlotKind::Unknown, 0.25)
        }
    }

    /// Reads every half second from `from` to `to`, each made by `read`: whether any of them
    /// started a new match.
    fn reads(g: &mut Match, from: u64, to: u64, read: impl Fn(u64) -> ShopFrame) -> bool {
        (from..to)
            .step_by(500)
            .map(|t| g.shop_read(&read(t)))
            .fold(false, |a, f| a | f.is_some())
    }

    /// A Collab group the player picked: what a match keeps until the next one.
    const PICK: usize = 2;

    #[test]
    fn the_shop_back_after_the_lobby_starts_a_new_match() {
        let mut g = Match::default();
        let pick = |g: &mut Match| g.collab.pick(Some(PICK));
        assert!(!g.new_game(Some(1)));
        // Before the first shop, however long: nothing to forget.
        pick(&mut g);
        assert!(!reads(&mut g, 0, 200_000, hidden));
        assert!(g.shop_read(&shop(200_000)).is_none());
        assert_eq!(g.collab.picked, Some(PICK));
        // A carousel: the same match.
        assert!(!reads(&mut g, 200_500, 250_000, hidden));
        assert!(g.shop_read(&shop(250_000)).is_none());
        assert_eq!(g.collab.picked, Some(PICK));
        // Minimized for minutes (no reads) from a shown shop, then a few reads without it: the
        // same match.
        assert!(!reads(&mut g, 600_000, 610_000, hidden));
        assert!(g.shop_read(&shop(610_000)).is_none());
        assert_eq!(g.collab.picked, Some(PICK));
        // The lobby, the queue and the load, in the same process: a new match, once.
        assert!(!reads(&mut g, 610_500, 700_000, hidden));
        assert!(g.shop_read(&shop(700_000)).is_some());
        assert_eq!(g.collab.picked, None);
        pick(&mut g);
        assert!(g.shop_read(&shop(700_500)).is_none());
        assert_eq!(g.collab.picked, Some(PICK));
    }

    /// A shop bought out, or whose names don't read, is still on screen: the match goes on.
    #[test]
    fn a_bought_out_or_unread_shop_is_not_away() {
        for kind in [SlotKind::Empty, SlotKind::Unknown] {
            let mut g = Match::default();
            g.new_game(Some(1));
            assert!(g.shop_read(&shop(0)).is_none());
            g.collab.pick(Some(PICK));
            assert!(!reads(&mut g, 500, 200_000, |t| read_at(t, kind, 0.25)));
            assert!(g.shop_read(&shop(200_000)).is_none(), "{kind:?}");
            assert_eq!(g.collab.picked, Some(PICK));
        }
    }

    /// The dark bottom of the lobby passing the visibility check now and then, even where the
    /// shop was, isn't the shop: the next match is still found.
    #[test]
    fn lobby_blips_are_not_the_shop() {
        let mut g = Match::default();
        g.new_game(Some(1));
        assert!(g.shop_read(&shop(0)).is_none());
        g.collab.pick(Some(PICK));
        let lobby = |t: u64| {
            if t.is_multiple_of(10_000) {
                read_at(t, SlotKind::Empty, 0.25)
            } else if t % 10_000 == 5_000 {
                read_at(t, SlotKind::Empty, 0.2)
            } else {
                hidden(t)
            }
        };
        assert!(!reads(&mut g, 500, 120_000, lobby));
        assert!(g.shop_read(&shop(120_000)).is_some());
        assert_eq!(g.collab.picked, None);
    }

    /// Minimized from the lobby or the load and back to it: the whole time was away.
    #[test]
    fn minimized_through_the_lobby_is_away() {
        let mut g = Match::default();
        g.new_game(Some(1));
        assert!(g.shop_read(&shop(0)).is_none());
        g.collab.pick(Some(PICK));
        assert!(!reads(&mut g, 500, 10_000, hidden));
        // No reads for minutes, then the loading screen, then the next match's shop.
        assert!(!reads(&mut g, 200_000, 205_000, hidden));
        assert!(g.shop_read(&shop(205_000)).is_some());
        assert_eq!(g.collab.picked, None);
    }

    /// What the player says while the shop is away (a Collab pick in the loading screen) is
    /// the next match's: it outlives forgetting the last. What they said during the last
    /// match goes with it.
    #[test]
    fn what_the_player_says_while_the_shop_is_away_is_the_next_matchs() {
        let mut g = Match::default();
        g.new_game(Some(1));
        assert!(g.shop_read(&shop(0)).is_none());
        g.say(Said::Collab(Some(3)));
        // A pick in a carousel: no new match, and it stays.
        assert!(!reads(&mut g, 500, 20_000, hidden));
        g.say(Said::Collab(Some(4)));
        assert!(g.shop_read(&shop(20_000)).is_none());
        assert_eq!(g.collab.picked, Some(4));
        // The lobby, with a pick in the loading screen.
        assert!(!reads(&mut g, 20_500, 60_000, hidden));
        g.say(Said::Collab(Some(7)));
        assert!(!reads(&mut g, 60_000, 120_000, hidden));
        assert!(g.shop_read(&shop(120_000)).is_some());
        assert_eq!(g.collab.picked, Some(7));
        // Said during this match: forgotten with it.
        g.say(Said::Collab(Some(9)));
        assert!(!reads(&mut g, 120_500, 250_000, hidden));
        assert!(g.shop_read(&shop(250_000)).is_some());
        assert_eq!(g.collab.picked, None);
    }

    /// The board empties once, when the shop has been away too long for the match to go on: what is
    /// built after that, in the queue, is the next match's.
    #[test]
    fn the_board_is_over_once_in_the_lobby() {
        let mut g = Match::default();
        g.new_game(Some(1));
        // Built before the app's first match: kept into it.
        assert!(!reads(&mut g, 0, 100_000, hidden));
        assert!(g.shop_read(&shop(100_000)).is_none());
        assert!(!g.take_over());
        assert!(g.in_play);
        // A carousel.
        assert!(!reads(&mut g, 100_500, 150_000, hidden));
        assert!(g.shop_read(&shop(150_000)).is_none());
        assert!(!g.take_over());
        // The lobby: over before the next shop, and not again at it.
        assert!(!reads(&mut g, 150_500, 224_500, hidden));
        assert!(!g.take_over());
        assert!(!reads(&mut g, 224_500, 226_000, hidden));
        assert!(g.take_over());
        assert!(!g.in_play);
        assert!(!reads(&mut g, 226_000, 300_000, hidden));
        assert!(g.shop_read(&shop(300_000)).is_some());
        assert!(!g.take_over());
        assert!(g.in_play);
    }

    /// The last match's Collab and ticks are gone while the next one is still being waited for, and
    /// the reader, which may still tell of them, isn't heard.
    #[test]
    fn a_match_is_forgotten_in_the_lobby_not_at_the_next_shop() {
        let mut g = Match::default();
        g.new_game(Some(1));
        assert!(g.shop_read(&shop(0)).is_none());
        g.say(Said::Collab(Some(PICK)));
        assert!(g.note_collab_tooltip(3, 100));
        assert!(!reads(&mut g, 500, 70_000, hidden));
        assert!(g.collab_settled());
        g.say(Said::Collab(Some(7)));
        assert!(!reads(&mut g, 70_000, 80_000, hidden));
        assert!(!g.collab_settled());
        assert_eq!(g.collab.picked, Some(7), "said in the queue");
        assert!(!g.note_collab_tooltip(3, 100), "told again");
    }

    /// However short the queue, and what's seen before the first shop is the new match's.
    #[test]
    fn a_loading_screen_starts_a_new_match() {
        let mut g = Match::default();
        g.new_game(Some(1));
        assert!(g.shop_read(&shop(0)).is_none());
        g.say(Said::Collab(Some(PICK)));
        assert!(g.note_collab_tooltip(3, 100));
        assert!(!reads(&mut g, 500, 40_000, hidden));
        assert!(g.loading(40_000));
        assert!(g.take_over());
        assert!(!g.collab_settled());
        assert_eq!(g.collab.picked, None);
        assert!(!g.note_collab_tooltip(3, 100), "told again");
        // Picked while it's still up, and hovered in the first round: both stay.
        g.say(Said::Collab(Some(7)));
        assert!(!g.loading(41_000), "the same one");
        assert!(g.note_collab_tooltip(4, 100_000));
        assert!(!reads(&mut g, 41_000, 160_000, hidden));
        assert!(g.shop_read(&shop(160_000)).is_none(), "already begun");
        assert!(g.collab_settled());
        assert_eq!(g.collab.picked, Some(7));
        assert!(!g.take_over());
        assert!(g.loading(300_000), "the next one");
        assert_eq!(g.collab.picked, None);
    }

    /// The last stretch away ends at the shop itself: the board is over there.
    #[test]
    fn the_board_is_over_at_the_shop_when_no_read_came_before_it() {
        let mut g = Match::default();
        g.new_game(Some(1));
        assert!(g.shop_read(&shop(0)).is_none());
        assert!(!reads(&mut g, 500, 73_000, hidden));
        assert!(!g.take_over());
        assert!(g.shop_read(&shop(76_000)).is_some());
        assert!(g.take_over());
        assert!(g.in_play);
    }

    #[test]
    fn the_board_is_over_when_the_game_is_gone() {
        let mut g = Match::default();
        g.new_game(Some(1));
        assert!(g.shop_read(&shop(0)).is_none());
        // Gone for a moment, and back.
        g.no_game(1_000);
        g.no_game(70_000);
        assert!(!g.new_game(Some(1)));
        g.no_game(80_000);
        g.no_game(150_000);
        assert!(!g.take_over());
        // Closed: over, and over again when the next game opens, so what was made active in between
        // doesn't linger into it.
        g.no_game(155_000);
        assert!(g.take_over());
        g.no_game(400_000);
        assert!(!g.take_over());
        assert!(g.new_game(Some(2)));
        assert!(g.take_over());
        // Built in its queue: kept.
        assert!(!reads(&mut g, 400_500, 499_000, hidden));
        assert!(!g.new_game(Some(2)));
        assert!(!g.take_over());
        // The next game right after the last: over at once.
        assert!(g.shop_read(&shop(500_000)).is_none());
        assert!(g.new_game(Some(3)));
        assert!(g.take_over());
    }

    #[test]
    fn a_match_outlives_an_app_restart() {
        let playing = |pid| Some(LastGame { pid, in_play: true });
        let over = |pid| {
            Some(LastGame {
                pid,
                in_play: false,
            })
        };
        // The app restarted mid-match, however long it took.
        let mut g = Match::resume(playing(1), 1_000_000);
        g.no_game(1_000_100);
        assert!(!g.new_game(Some(1)));
        assert!(g.shop_read(&shop(1_002_000)).is_none());
        assert!(!g.take_over());
        assert_eq!(g.last_game(), playing(1));
        // It came back in the lobby after the match.
        let mut g = Match::resume(playing(1), 0);
        g.new_game(Some(1));
        assert!(!reads(&mut g, 0, 80_000, hidden));
        assert!(g.take_over());
        assert_eq!(g.last_game(), over(1));
        // Another game is running, or none is.
        let mut g = Match::resume(playing(1), 0);
        g.new_game(Some(2));
        assert!(g.take_over());
        let mut g = Match::resume(playing(1), 1_000_000);
        g.no_game(1_000_100);
        assert!(!g.take_over());
        g.no_game(1_006_000);
        assert!(g.take_over());
        // It restarted in the queue: what was built there stays.
        let mut g = Match::resume(over(1), 1_000_000);
        assert!(!g.new_game(Some(1)));
        assert!(g.shop_read(&shop(1_100_000)).is_none());
        assert!(!g.take_over());
        // A comp made active after the last game's matches isn't the next game's.
        let mut g = Match::resume(over(1), 1_000_000);
        g.no_game(2_000_000);
        assert!(!g.take_over());
        assert!(g.new_game(Some(2)));
        assert!(g.take_over());
        assert_eq!(g.last_game(), over(2));
        // The first game ever: the board stays.
        let mut g = Match::resume(None, 1_000_000);
        g.no_game(1_000_100);
        g.no_game(2_000_000);
        assert!(!g.new_game(Some(2)));
        assert!(!g.take_over());
    }

    #[test]
    fn the_last_game_reads_back_as_written() {
        for (text, in_play) in [("24772", true), ("24772 over", false)] {
            let last = LastGame {
                pid: 24772,
                in_play,
            };
            assert_eq!(last.to_string(), text);
            assert_eq!(text.parse(), Ok(last));
        }
        assert!("".parse::<LastGame>().is_err());
    }

    #[test]
    fn ticks_last_the_match() {
        let tick = |unit_id: &str, done| {
            Said::Done(DoneArgs {
                unit_id: unit_id.into(),
                done,
            })
        };
        let done = |g: &Match| g.done.iter().cloned().collect::<Vec<_>>();
        let mut g = Match::default();
        g.new_game(Some(1));
        assert!(g.shop_read(&shop(0)).is_none());
        g.say(tick("DA_Jinx19", true));
        g.say(tick("DA_Lux19", true));
        g.say(tick("DA_Lux19", false));
        // Through a carousel and a capture restart.
        assert!(!reads(&mut g, 500, 20_000, hidden));
        assert!(g.shop_read(&shop(20_000)).is_none());
        assert!(!g.new_game(Some(1)));
        assert_eq!(done(&g), ["DA_Jinx19"]);
        // The next match, in the same process or another.
        assert!(!reads(&mut g, 20_500, 120_000, hidden));
        assert!(g.shop_read(&shop(120_000)).is_some());
        assert!(g.done.is_empty());
        g.say(tick("DA_Jinx19", true));
        assert!(g.new_game(Some(2)));
        assert!(g.done.is_empty());
    }
}
