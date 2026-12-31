//! The match being played ([`Match`]): the champions the player ticked off, its Collab group, and when
//! all of it is forgotten.
//!
//! That is as soon as the match is known to be over, not on a capture restart mid-match. TFT plays
//! match after match in one game process, so a new process is only one sign of it. Another is a
//! loading screen, and the last is the shop: away longer than it ever is within a match
//! ([`NEW_MATCH_AFTER_MS`]), the match is over, and the shop's return is the next one's start.
//! Whatever the player said while the shop was away (a Collab pick in the loading screen) belongs to
//! the match that follows.
//!
//! Each match also starts with an empty board. The board empties with the rest, not at the next
//! match's first shop, so a comp built in the queue stays ([`Match::take_ended`]). It empties again
//! when a new game process opens, so a comp left active after the last game's matches isn't taken for
//! one built in this one's queue. The app may restart at any point, so it keeps [`Match::last_game`]
//! on disk and starts from it ([`Match::resume`]).

use std::collections::BTreeSet;
use std::fmt;
use std::str::FromStr;
use std::sync::Arc;

use buddy_match::{CollabSign, Latest};
use buddy_set::{Catalog, CollabGroups};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::collab::{Collab, CollabStatus};
use crate::shop::ShopFrame;
use crate::shop_away::ShopAway;

/// How long the shop must have been away, in captured time, for its return to start a new match:
/// longer than a carousel or a look at another board, shorter than the lobby, the queue and the
/// load between two matches.
const NEW_MATCH_AFTER_MS: u64 = 75_000;
/// How long after the app's start the game may take to be found: past it, a match under way when
/// the app last ran is over.
const STARTUP_MS: u64 = 5_000;

/// What is known of the match being played, or the one about to be.
#[derive(Debug)]
pub struct Match {
    catalog: Arc<Catalog>,
    /// `None` when the set's aren't known.
    groups: Option<CollabGroups>,
    /// The game process the match is in, or the last one seen.
    game: Option<u32>,
    /// When the game's window was first found gone, Unix ms; `None` while it's there.
    gone_since: Option<u64>,
    /// From the match's first shop until it's over.
    in_play: bool,
    /// A match ended and [`Match::take_ended`] hasn't told of it yet.
    ended: bool,
    shop: ShopAway,
    /// The next match's loading screen was seen since the shop was last shown.
    loaded: bool,
    /// The player's word given since the shop was last shown: on a new match it belongs to the
    /// new one, so it outlives forgetting the last.
    said_away: Vec<Said>,
    collab: Collab,
    /// The champions the player ticked off: unit ids.
    done: BTreeSet<String>,
    /// When the last match was forgotten, Unix ms: what the game's panels showed before was its.
    forgotten_ms: u64,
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
    pub fn resume(catalog: Arc<Catalog>, last: Option<LastGame>, now_ms: u64) -> Match {
        let in_play = last.is_some_and(|game| game.in_play);
        Match {
            groups: CollabGroups::for_catalog(&catalog),
            catalog,
            game: last.map(|game| game.pid),
            gone_since: in_play.then(|| now_ms.saturating_sub(NEW_MATCH_AFTER_MS - STARTUP_MS)),
            in_play,
            ended: false,
            // Its shop was on screen, so a lobby from here on counts.
            shop: if in_play {
                ShopAway::just_shown()
            } else {
                ShopAway::default()
            },
            loaded: false,
            said_away: Vec::new(),
            collab: Collab::default(),
            done: BTreeSet::new(),
            forgotten_ms: 0,
        }
    }

    /// The last game process seen; `None` before the first.
    pub fn last_game(&self) -> Option<LastGame> {
        let in_play = self.in_play;
        self.game.map(|pid| LastGame { pid, in_play })
    }

    /// Whether a match ended, or a new game process opened, since this was last asked: the board
    /// should be emptied now.
    pub fn take_ended(&mut self) -> bool {
        std::mem::take(&mut self.ended)
    }

    /// There is no game window at `now_ms`. Gone for [`NEW_MATCH_AFTER_MS`], its match is over; a
    /// shorter time may be a crash and a reconnect.
    pub fn no_game(&mut self, now_ms: u64) {
        let since = *self.gone_since.get_or_insert(now_ms);
        if now_ms.saturating_sub(since) >= NEW_MATCH_AFTER_MS {
            self.end(now_ms);
        }
    }

    /// The game process in front at `now_ms`. A new one is a new match, and the last game's is
    /// forgotten with its board, even one made active after its last match. (The first game ever
    /// seen keeps those set before it.) Returns whether anything was forgotten.
    pub fn game(&mut self, pid: u32, now_ms: u64) -> bool {
        self.gone_since = None;
        let last = self.game.replace(pid);
        if last.is_none_or(|last| last == pid) {
            return false;
        }
        self.in_play = false;
        self.ended = true;
        self.loaded = false;
        self.said_away.clear();
        self.shop.next_match();
        self.forget(now_ms);
        true
    }

    /// A loading screen is up at `t_ms`: a new match, whose shop is still to come. Returns whether it
    /// was the first sight of it.
    pub fn loading(&mut self, t_ms: u64) -> bool {
        if std::mem::replace(&mut self.loaded, true) {
            return false;
        }
        self.end(t_ms);
        self.forget(t_ms);
        self.shop.next_match();
        true
    }

    /// A shop read. Once the shop has been away for [`NEW_MATCH_AFTER_MS`] the match is over, and
    /// its return is a new one, unless a loading screen already began that. Returns how long the shop
    /// was away, ms, when a new match began.
    pub fn shop_read(&mut self, frame: &ShopFrame) -> Option<u64> {
        let away_ms = self.shop.read(frame);
        let over = away_ms >= NEW_MATCH_AFTER_MS;
        if over {
            self.end(frame.t_ms);
        }
        if !self.shop.shown() {
            return None;
        }
        if over {
            self.forget(frame.t_ms);
        }
        self.loaded = false;
        self.said_away.clear();
        self.in_play = self.game.is_some();
        over.then_some(away_ms)
    }

    /// The player's word on the match: kept, and remembered if the shop is away, in case a new
    /// match is found when it comes back.
    pub fn say(&mut self, said: Said) {
        self.keep(&said);
        if !self.shop.shown() {
            self.said_away.push(said);
        }
    }

    /// The champions the player ticked off this match: unit ids.
    pub fn done(&self) -> &BTreeSet<String> {
        &self.done
    }

    /// Where this game's Collab group stands; `None` when the set's groups aren't known.
    pub fn collab(&self) -> Option<CollabStatus> {
        let groups = self.groups.as_ref()?;
        Some(self.collab.status(groups, &self.catalog))
    }

    /// The trait lines on the shop's cards could still say something of the Collab group.
    pub fn wants_traits(&self) -> bool {
        self.groups.is_some() && !self.collab.settled()
    }

    /// Takes what the shop's cards say of the Collab group. Returns whether that's news.
    pub fn note_cards(&mut self, frame: &ShopFrame) -> bool {
        let Some(groups) = &self.groups else {
            return false;
        };
        self.collab.note_shop(groups, &self.catalog, frame)
    }

    /// Takes what the game's own panels have told of the Collab group, but for what the last match's
    /// did. Returns whether that's news.
    pub fn note_signs(&mut self, signs: &[Latest<CollabSign>]) -> bool {
        let Some(groups) = &self.groups else {
            return false;
        };
        let mut news = false;
        for sign in signs
            .iter()
            .filter_map(|sign| sign.since(self.forgotten_ms))
        {
            news |= match sign {
                CollabSign::Everyone(ids) => {
                    let shown = groups.groups.iter().position(|group| group == ids);
                    shown.is_some_and(|group| self.collab.note_tooltip(group))
                }
                CollabSign::Unit { unit_id, has } => self.collab.note_panel(groups, unit_id, *has),
            };
        }
        news
    }

    /// The match under way, if there was one, is over at `t_ms`.
    fn end(&mut self, t_ms: u64) {
        if std::mem::take(&mut self.in_play) {
            self.ended = true;
            self.forget(t_ms);
        }
    }

    /// The Collab group and the ticks go, but for what the player said since the shop went away.
    fn forget(&mut self, t_ms: u64) {
        self.forgotten_ms = t_ms;
        self.collab = Collab::default();
        self.done.clear();
        for said in self.said_away.clone() {
            self.keep(&said);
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
}

#[cfg(test)]
mod tests {
    use std::sync::LazyLock;

    use super::*;
    use crate::shop::{NormRect, ShopSlot, SlotKind};

    static CATALOG: LazyLock<Arc<Catalog>> = LazyLock::new(|| Arc::new(Catalog::bundled()));

    /// The app's first start.
    fn first() -> Match {
        Match::resume(CATALOG.clone(), None, 0)
    }

    /// A match in game process 1, its shop seen at 0.
    fn playing() -> Match {
        let mut g = first();
        g.game(1, 0);
        assert!(g.shop_read(&shop(0)).is_none());
        g
    }

    fn pick(g: &mut Match, group: usize) {
        g.say(Said::Collab(Some(group)));
    }

    fn picked(g: &Match) -> Option<usize> {
        g.collab().unwrap().picked
    }

    fn in_play(g: &Match) -> bool {
        g.last_game().is_some_and(|game| game.in_play)
    }

    /// The Collab tooltip shows a group at `t_ms`: whether it was heard.
    fn told(g: &mut Match, group: usize, t_ms: u64) -> bool {
        let ids = CollabGroups::bundled().groups[group].clone();
        g.note_signs(&[Latest {
            value: CollabSign::Everyone(ids),
            as_of_ms: t_ms,
        }])
    }

    #[test]
    fn a_new_game_process_forgets_the_last_matchs_pick() {
        let mut g = first();
        // Set before the app's first game: kept into it.
        pick(&mut g, PICK);
        assert!(!g.game(1, 0));
        assert_eq!(picked(&g), Some(PICK));
        // No game window, or the same game after a capture restart: nothing forgotten.
        g.no_game(1_000);
        assert!(!g.game(1, 0));
        assert_eq!(picked(&g), Some(PICK));
        // The next game, with no shop read between the two: forgotten at once.
        assert!(g.game(2, 0));
        assert_eq!(picked(&g), None);
        // Set early in a game: kept while it lasts.
        pick(&mut g, PICK);
        assert!(!g.game(2, 0));
        assert_eq!(picked(&g), Some(PICK));
    }

    #[test]
    fn what_the_last_match_showed_of_collab_isnt_the_next_ones() {
        let panel = |g: &mut Match, t_ms| {
            g.note_signs(&[Latest {
                value: CollabSign::Unit {
                    unit_id: "DA_Jinx19".into(),
                    has: true,
                },
                as_of_ms: t_ms,
            }])
        };
        let mut g = first();
        assert!(told(&mut g, 3, 100));
        assert!(g.loading(500));
        assert!(!told(&mut g, 3, 100), "told again");
        assert!(!panel(&mut g, 499));
        assert!(panel(&mut g, 500));
        assert!(told(&mut g, 4, 600));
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
        let mut g = first();
        assert!(!g.game(1, 0));
        // Before the first shop, however long: nothing to forget.
        pick(&mut g, PICK);
        assert!(!reads(&mut g, 0, 200_000, hidden));
        assert!(g.shop_read(&shop(200_000)).is_none());
        assert_eq!(picked(&g), Some(PICK));
        // A carousel: the same match.
        assert!(!reads(&mut g, 200_500, 250_000, hidden));
        assert!(g.shop_read(&shop(250_000)).is_none());
        assert_eq!(picked(&g), Some(PICK));
        // Minimized for minutes (no reads) from a shown shop, then a few reads without it: the
        // same match.
        assert!(!reads(&mut g, 600_000, 610_000, hidden));
        assert!(g.shop_read(&shop(610_000)).is_none());
        assert_eq!(picked(&g), Some(PICK));
        // The lobby, the queue and the load, in the same process: a new match, once.
        assert!(!reads(&mut g, 610_500, 700_000, hidden));
        assert!(g.shop_read(&shop(700_000)).is_some());
        assert_eq!(picked(&g), None);
        pick(&mut g, PICK);
        assert!(g.shop_read(&shop(700_500)).is_none());
        assert_eq!(picked(&g), Some(PICK));
    }

    /// A shop bought out, or whose names don't read, is still on screen: the match goes on.
    #[test]
    fn a_bought_out_or_unread_shop_is_not_away() {
        for kind in [SlotKind::Empty, SlotKind::Unknown] {
            let mut g = playing();
            pick(&mut g, PICK);
            assert!(!reads(&mut g, 500, 200_000, |t| read_at(t, kind, 0.25)));
            assert!(g.shop_read(&shop(200_000)).is_none(), "{kind:?}");
            assert_eq!(picked(&g), Some(PICK));
        }
    }

    /// The dark bottom of the lobby passing the visibility check now and then, even where the
    /// shop was, isn't the shop: the next match is still found.
    #[test]
    fn lobby_blips_are_not_the_shop() {
        let mut g = playing();
        pick(&mut g, PICK);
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
        assert_eq!(picked(&g), None);
    }

    /// Minimized from the lobby or the load and back to it: the whole time was away.
    #[test]
    fn minimized_through_the_lobby_is_away() {
        let mut g = playing();
        pick(&mut g, PICK);
        assert!(!reads(&mut g, 500, 10_000, hidden));
        // No reads for minutes, then the loading screen, then the next match's shop.
        assert!(!reads(&mut g, 200_000, 205_000, hidden));
        assert!(g.shop_read(&shop(205_000)).is_some());
        assert_eq!(picked(&g), None);
    }

    /// What the player says while the shop is away (a Collab pick in the loading screen) is
    /// the next match's: it outlives forgetting the last. What they said during the last
    /// match goes with it.
    #[test]
    fn what_the_player_says_while_the_shop_is_away_is_the_next_matchs() {
        let mut g = playing();
        pick(&mut g, 3);
        // A pick in a carousel: no new match, and it stays.
        assert!(!reads(&mut g, 500, 20_000, hidden));
        pick(&mut g, 4);
        assert!(g.shop_read(&shop(20_000)).is_none());
        assert_eq!(picked(&g), Some(4));
        // The lobby, with a pick in the loading screen.
        assert!(!reads(&mut g, 20_500, 60_000, hidden));
        pick(&mut g, 7);
        assert!(!reads(&mut g, 60_000, 120_000, hidden));
        assert!(g.shop_read(&shop(120_000)).is_some());
        assert_eq!(picked(&g), Some(7));
        // Said during this match: forgotten with it.
        pick(&mut g, 9);
        assert!(!reads(&mut g, 120_500, 250_000, hidden));
        assert!(g.shop_read(&shop(250_000)).is_some());
        assert_eq!(picked(&g), None);
    }

    /// The board empties once, when the shop has been away too long for the match to go on: what is
    /// built after that, in the queue, is the next match's.
    #[test]
    fn the_board_is_over_once_in_the_lobby() {
        let mut g = first();
        g.game(1, 0);
        // Built before the app's first match: kept into it.
        assert!(!reads(&mut g, 0, 100_000, hidden));
        assert!(g.shop_read(&shop(100_000)).is_none());
        assert!(!g.take_ended());
        assert!(in_play(&g));
        // A carousel.
        assert!(!reads(&mut g, 100_500, 150_000, hidden));
        assert!(g.shop_read(&shop(150_000)).is_none());
        assert!(!g.take_ended());
        // The lobby: over before the next shop, and not again at it.
        assert!(!reads(&mut g, 150_500, 224_500, hidden));
        assert!(!g.take_ended());
        assert!(!reads(&mut g, 224_500, 226_000, hidden));
        assert!(g.take_ended());
        assert!(!in_play(&g));
        assert!(!reads(&mut g, 226_000, 300_000, hidden));
        assert!(g.shop_read(&shop(300_000)).is_some());
        assert!(!g.take_ended());
        assert!(in_play(&g));
    }

    /// The last match's Collab and ticks are gone while the next one is still being waited for, and
    /// the reader, which may still tell of them, isn't heard.
    #[test]
    fn a_match_is_forgotten_in_the_lobby_not_at_the_next_shop() {
        let mut g = playing();
        pick(&mut g, PICK);
        assert!(told(&mut g, 3, 100));
        assert!(!reads(&mut g, 500, 70_000, hidden));
        assert!(!g.wants_traits());
        pick(&mut g, 7);
        assert!(!reads(&mut g, 70_000, 80_000, hidden));
        assert!(g.wants_traits());
        assert_eq!(picked(&g), Some(7), "said in the queue");
        assert!(!told(&mut g, 3, 100), "told again");
    }

    /// However short the queue, and what's seen before the first shop is the new match's.
    #[test]
    fn a_loading_screen_starts_a_new_match() {
        let mut g = playing();
        pick(&mut g, PICK);
        assert!(told(&mut g, 3, 100));
        assert!(!reads(&mut g, 500, 40_000, hidden));
        assert!(g.loading(40_000));
        assert!(g.take_ended());
        assert!(g.wants_traits());
        assert_eq!(picked(&g), None);
        assert!(!told(&mut g, 3, 100), "told again");
        // Picked while it's still up, and hovered in the first round: both stay.
        pick(&mut g, 7);
        assert!(!g.loading(41_000), "the same one");
        assert!(told(&mut g, 4, 100_000));
        assert!(!reads(&mut g, 41_000, 160_000, hidden));
        assert!(g.shop_read(&shop(160_000)).is_none(), "already begun");
        assert!(!g.wants_traits());
        assert_eq!(picked(&g), Some(7));
        assert!(!g.take_ended());
        assert!(g.loading(300_000), "the next one");
        assert_eq!(picked(&g), None);
    }

    /// The last stretch away ends at the shop itself: the board is over there.
    #[test]
    fn the_board_is_over_at_the_shop_when_no_read_came_before_it() {
        let mut g = playing();
        assert!(!reads(&mut g, 500, 73_000, hidden));
        assert!(!g.take_ended());
        assert!(g.shop_read(&shop(76_000)).is_some());
        assert!(g.take_ended());
        assert!(in_play(&g));
    }

    #[test]
    fn the_board_is_over_when_the_game_is_gone() {
        let mut g = playing();
        // Gone for a moment, and back.
        g.no_game(1_000);
        g.no_game(70_000);
        assert!(!g.game(1, 0));
        g.no_game(80_000);
        g.no_game(150_000);
        assert!(!g.take_ended());
        // Closed: over, and over again when the next game opens, so what was made active in between
        // doesn't linger into it.
        g.no_game(155_000);
        assert!(g.take_ended());
        g.no_game(400_000);
        assert!(!g.take_ended());
        assert!(g.game(2, 0));
        assert!(g.take_ended());
        // Built in its queue: kept.
        assert!(!reads(&mut g, 400_500, 499_000, hidden));
        assert!(!g.game(2, 0));
        assert!(!g.take_ended());
        // The next game right after the last: over at once.
        assert!(g.shop_read(&shop(500_000)).is_none());
        assert!(g.game(3, 0));
        assert!(g.take_ended());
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
        let mut g = Match::resume(CATALOG.clone(), playing(1), 1_000_000);
        g.no_game(1_000_100);
        assert!(!g.game(1, 0));
        assert!(g.shop_read(&shop(1_002_000)).is_none());
        assert!(!g.take_ended());
        assert_eq!(g.last_game(), playing(1));
        // It came back in the lobby after the match.
        let mut g = Match::resume(CATALOG.clone(), playing(1), 0);
        g.game(1, 0);
        assert!(!reads(&mut g, 0, 80_000, hidden));
        assert!(g.take_ended());
        assert_eq!(g.last_game(), over(1));
        // Another game is running, or none is.
        let mut g = Match::resume(CATALOG.clone(), playing(1), 0);
        g.game(2, 0);
        assert!(g.take_ended());
        let mut g = Match::resume(CATALOG.clone(), playing(1), 1_000_000);
        g.no_game(1_000_100);
        assert!(!g.take_ended());
        g.no_game(1_006_000);
        assert!(g.take_ended());
        // It restarted in the queue: what was built there stays.
        let mut g = Match::resume(CATALOG.clone(), over(1), 1_000_000);
        assert!(!g.game(1, 0));
        assert!(g.shop_read(&shop(1_100_000)).is_none());
        assert!(!g.take_ended());
        // A comp made active after the last game's matches isn't the next game's.
        let mut g = Match::resume(CATALOG.clone(), over(1), 1_000_000);
        g.no_game(2_000_000);
        assert!(!g.take_ended());
        assert!(g.game(2, 0));
        assert!(g.take_ended());
        assert_eq!(g.last_game(), over(2));
        // The first game ever: the board stays.
        let mut g = Match::resume(CATALOG.clone(), None, 1_000_000);
        g.no_game(1_000_100);
        g.no_game(2_000_000);
        assert!(!g.game(2, 0));
        assert!(!g.take_ended());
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
        let done = |g: &Match| g.done().iter().cloned().collect::<Vec<_>>();
        let mut g = playing();
        g.say(tick("DA_Jinx19", true));
        g.say(tick("DA_Lux19", true));
        g.say(tick("DA_Lux19", false));
        // Through a carousel and a capture restart.
        assert!(!reads(&mut g, 500, 20_000, hidden));
        assert!(g.shop_read(&shop(20_000)).is_none());
        assert!(!g.game(1, 0));
        assert_eq!(done(&g), ["DA_Jinx19"]);
        // The next match, in the same process or another.
        assert!(!reads(&mut g, 20_500, 120_000, hidden));
        assert!(g.shop_read(&shop(120_000)).is_some());
        assert!(g.done().is_empty());
        g.say(tick("DA_Jinx19", true));
        assert!(g.game(2, 0));
        assert!(g.done().is_empty());
    }
}
