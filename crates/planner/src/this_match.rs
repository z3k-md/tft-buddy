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
//! The last match's plans go with the rest. It's known to be over only a while after it was played, and
//! by then the player may have built a comp for the next one, so a plan touched since its shop was last
//! shown stays ([`Change::played_until`]). None does when a new game process opens, so a comp left
//! active after the last game's matches isn't taken for one built in this one's queue. The app may
//! restart at any point, so it keeps [`Match::last_game`] on disk and starts from it
//! ([`Match::resume`]).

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
    /// With the game's window gone, when its match is over unless it's back, Unix ms; `None` while
    /// it's there.
    back_by: Option<u64>,
    phase: Phase,
    shop: ShopAway,
    /// The player's word given since the shop was last shown: on a new match it belongs to the
    /// new one, so it outlives forgetting the last.
    said_away: Vec<Said>,
    collab: Collab,
    /// The champions the player ticked off: unit ids.
    done: BTreeSet<String>,
    /// When the last match was forgotten, Unix ms: what the game's panels showed before was its.
    forgotten_ms: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    /// No match is under way: in the lobby or the queue, or the app just started.
    Between,
    /// The next one's loading screen was seen; its first shop is still to come.
    Loading,
    /// From a match's first shop until it's over.
    Playing {
        /// When its shop was last shown, Unix ms.
        shop_ms: u64,
    },
}

/// What something seen of the game did to the match. Whatever it was, what was known of the last one is
/// forgotten.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Change {
    /// The last match is found to be over, and it was played until then, Unix ms: the plans not
    /// touched since are its, and go ([`crate::PlanStore::end_match`]). `None` when it was over before.
    pub played_until: Option<u64>,
    /// What's seen from now on is a new match's, or a new game process's.
    pub began: bool,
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

/// `planner_set_done`'s arguments: the player ticks a champion off (they have the stars they want,
/// so its marks stop for the rest of the match), or takes the tick back.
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
            back_by: in_play.then_some(now_ms + STARTUP_MS),
            phase: if in_play {
                Phase::Playing { shop_ms: now_ms }
            } else {
                Phase::Between
            },
            // Its shop was on screen, so a lobby from here on counts.
            shop: if in_play {
                ShopAway::just_shown()
            } else {
                ShopAway::default()
            },
            said_away: Vec::new(),
            collab: Collab::default(),
            done: BTreeSet::new(),
            forgotten_ms: 0,
        }
    }

    /// The last game process seen; `None` before the first.
    pub fn last_game(&self) -> Option<LastGame> {
        let in_play = self.in_play();
        self.game.map(|pid| LastGame { pid, in_play })
    }

    /// A match is under way: from its first shop until that has been gone a while.
    pub fn in_play(&self) -> bool {
        matches!(self.phase, Phase::Playing { .. })
    }

    /// There is no game window at `now_ms`. Gone for [`NEW_MATCH_AFTER_MS`], its match is over; a
    /// shorter time may be a crash and a reconnect.
    pub fn no_game(&mut self, now_ms: u64) -> Option<Change> {
        let back_by = *self.back_by.get_or_insert(now_ms + NEW_MATCH_AFTER_MS);
        (now_ms >= back_by).then(|| self.end(now_ms)).flatten()
    }

    /// The game process in front at `now_ms`. A new one is a new match, and every plan
    /// from before it is the last game's, even one made after its last match. (The first game ever seen
    /// keeps those.)
    pub fn game(&mut self, pid: u32, now_ms: u64) -> Option<Change> {
        self.back_by = None;
        let last = self.game.replace(pid);
        if last.is_none_or(|last| last == pid) {
            return None;
        }
        self.said_away.clear();
        self.shop.next_match();
        let began = self.begin(Phase::Between, now_ms);
        Some(Change {
            played_until: Some(now_ms),
            ..began
        })
    }

    /// A loading screen is up at `t_ms`: a new match, whose shop is still to come. The same one seen
    /// again is no change.
    pub fn loading(&mut self, t_ms: u64) -> Option<Change> {
        if self.phase == Phase::Loading {
            return None;
        }
        self.shop.next_match();
        Some(self.begin(Phase::Loading, t_ms))
    }

    /// A read of the shop, in a frame of the game process `pid`. Once the shop has been away for
    /// [`NEW_MATCH_AFTER_MS`] the match is over, and its return is a new one, unless a loading screen
    /// already began that.
    pub fn shop_read(&mut self, pid: u32, frame: &ShopFrame) -> Option<Change> {
        let new_game = self.game(pid, frame.t_ms);
        let over = self.shop.read(frame) >= NEW_MATCH_AFTER_MS;
        if !self.shop.shown() {
            let ended = over.then(|| self.end(frame.t_ms)).flatten();
            return new_game.or(ended);
        }
        let playing = Phase::Playing {
            shop_ms: frame.t_ms,
        };
        let began = over.then(|| self.begin(playing, frame.t_ms));
        self.phase = playing;
        self.said_away.clear();
        new_game.or(began)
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
                    let shown = groups.made_of(ids);
                    shown.is_some_and(|group| self.collab.note_tooltip(group))
                }
                CollabSign::Unit { unit_id, has } => self.collab.note_panel(groups, unit_id, *has),
            };
        }
        news
    }

    /// The match under way, if there was one, is over at `t_ms`.
    fn end(&mut self, t_ms: u64) -> Option<Change> {
        let Phase::Playing { shop_ms } = self.phase else {
            return None;
        };
        self.phase = Phase::Between;
        self.forget(t_ms);
        Some(Change {
            played_until: Some(shop_ms),
            began: false,
        })
    }

    /// A new match is in `phase` at `t_ms`.
    fn begin(&mut self, phase: Phase, t_ms: u64) -> Change {
        let last = std::mem::replace(&mut self.phase, phase);
        self.forget(t_ms);
        Change {
            played_until: match last {
                Phase::Playing { shop_ms } => Some(shop_ms),
                Phase::Between | Phase::Loading => None,
            },
            began: true,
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
    use crate::testing::{bought, card, hidden, shop_of};

    static CATALOG: LazyLock<Arc<Catalog>> = LazyLock::new(|| Arc::new(Catalog::bundled()));
    const JINX: &str = "DA_Jinx19";
    /// A Collab group the player picked: what a match keeps until the next one.
    const PICK: usize = 2;

    /// The app's first start.
    fn first() -> Match {
        Match::resume(CATALOG.clone(), None, 0)
    }

    /// A match in game process 1, its shop seen at 0.
    fn playing() -> Match {
        let mut g = first();
        assert_eq!(read(&mut g, shop(0)), None);
        g
    }

    /// The app started at `now_ms`, with game process 1 the last one seen.
    fn resumed(in_play: bool, now_ms: u64) -> Match {
        Match::resume(CATALOG.clone(), Some(LastGame { pid: 1, in_play }), now_ms)
    }

    /// The match played until `played_until` is over, and the next one is still to begin.
    fn ended(played_until: u64) -> Change {
        Change {
            played_until: Some(played_until),
            began: false,
        }
    }

    /// The next one began, with the last over before.
    const BEGAN: Change = Change {
        played_until: None,
        began: true,
    };

    /// The next one began at once.
    fn ended_and_began(played_until: u64) -> Change {
        Change {
            began: true,
            ..ended(played_until)
        }
    }

    fn pick(g: &mut Match, group: usize) {
        g.say(Said::Collab(Some(group)));
    }

    fn picked(g: &Match) -> Option<usize> {
        g.collab().unwrap().picked
    }

    /// The Collab tooltip shows a group at `t_ms`: whether it was heard.
    fn told(g: &mut Match, group: usize, t_ms: u64) -> bool {
        let ids = CollabGroups::bundled().groups[group].clone();
        g.note_signs(&[Latest {
            value: CollabSign::Everyone(ids),
            as_of_ms: t_ms,
        }])
    }

    fn shop(t_ms: u64) -> ShopFrame {
        shop_of(t_ms, &card(&[JINX]))
    }

    /// A read in the game that's running.
    fn read(g: &mut Match, frame: ShopFrame) -> Option<Change> {
        let pid = g.last_game().map_or(1, |game| game.pid);
        g.shop_read(pid, &frame)
    }

    /// What came of reads every half second from `from` to `to`, each made by `frame`.
    fn reads(g: &mut Match, from: u64, to: u64, frame: impl Fn(u64) -> ShopFrame) -> Vec<Change> {
        let times = (from..to).step_by(500);
        times.filter_map(|t| read(g, frame(t))).collect()
    }

    #[test]
    fn a_new_game_process_forgets_the_last_matchs_pick() {
        let mut g = first();
        // Set before the app's first game: kept into it.
        pick(&mut g, PICK);
        assert_eq!(g.game(1, 0), None);
        // No game window, or the same game after a capture restart: nothing forgotten.
        assert_eq!(g.no_game(1_000), None);
        assert_eq!(g.game(1, 0), None);
        assert_eq!(picked(&g), Some(PICK));
        // The next game, with no shop read between the two: forgotten at once.
        assert_eq!(g.game(2, 2_000), Some(ended_and_began(2_000)));
        assert_eq!(picked(&g), None);
        // Set early in a game: kept while it lasts.
        pick(&mut g, PICK);
        assert_eq!(g.game(2, 3_000), None);
        assert_eq!(picked(&g), Some(PICK));
        // Seen first by a read of its shop.
        let change = g.shop_read(3, &shop(4_000));
        assert_eq!(change, Some(ended_and_began(4_000)));
        assert_eq!(picked(&g), None);
        assert!(g.in_play());
    }

    #[test]
    fn everyone_with_collab_is_a_group_in_any_order_with_or_without_those_who_always_have_it() {
        let groups = CollabGroups::bundled();
        let hears = |ids: Vec<String>| {
            let mut g = playing();
            let value = CollabSign::Everyone(ids);
            g.note_signs(&[Latest { value, as_of_ms: 1 }]);
            g.collab().unwrap().group
        };
        let group = &groups.groups[PICK];
        let turned: Vec<String> = group.iter().rev().cloned().collect();
        assert_eq!(hears(turned.clone()), Some(PICK));
        assert_eq!(hears([turned, groups.always].concat()), Some(PICK));
        assert_eq!(hears(group[1..].to_vec()), None);
    }

    #[test]
    fn what_the_last_match_showed_of_collab_isnt_the_next_ones() {
        let panel = |g: &mut Match, t_ms| {
            g.note_signs(&[Latest {
                value: CollabSign::Unit {
                    unit_id: JINX.into(),
                    has: true,
                },
                as_of_ms: t_ms,
            }])
        };
        let mut g = first();
        assert!(told(&mut g, 3, 100));
        assert!(g.loading(500).is_some());
        assert!(!told(&mut g, 3, 100), "told again");
        assert!(!panel(&mut g, 499));
        assert!(panel(&mut g, 500));
        assert!(told(&mut g, 4, 600));
    }

    /// The board is emptied when the last match is known to be over, so what's built in the queue after
    /// that is the next one's.
    #[test]
    fn a_match_is_over_in_the_lobby_and_the_next_begins_at_its_shop() {
        let mut g = first();
        // Before the first shop, however long: nothing to forget.
        pick(&mut g, PICK);
        assert_eq!(reads(&mut g, 0, 200_000, hidden), []);
        assert_eq!(read(&mut g, shop(200_000)), None);
        assert!(g.in_play());
        // A carousel: the same match.
        assert_eq!(reads(&mut g, 200_500, 250_000, hidden), []);
        assert_eq!(read(&mut g, shop(250_000)), None);
        // Minimized for minutes (no reads) from a shown shop, then a few reads without it: the
        // same match.
        assert_eq!(reads(&mut g, 600_000, 610_000, hidden), []);
        assert_eq!(read(&mut g, shop(610_000)), None);
        assert_eq!(picked(&g), Some(PICK));
        // The lobby, the queue and the load, in the same process.
        assert_eq!(reads(&mut g, 610_500, 685_000, hidden), []);
        assert_eq!(reads(&mut g, 685_000, 700_000, hidden), [ended(610_000)]);
        assert!(!g.in_play());
        assert_eq!(picked(&g), None);
        assert_eq!(read(&mut g, shop(700_000)), Some(BEGAN));
        assert!(g.in_play());
        pick(&mut g, PICK);
        assert_eq!(read(&mut g, shop(700_500)), None);
        assert_eq!(picked(&g), Some(PICK));
    }

    /// A shop bought out, or whose names don't read, is still on screen: the match goes on.
    #[test]
    fn a_bought_out_or_unread_shop_is_not_away() {
        for slot in [bought(), card(&[])] {
            let mut g = playing();
            assert_eq!(reads(&mut g, 500, 200_000, |t| shop_of(t, &slot)), []);
            assert_eq!(read(&mut g, shop(200_000)), None, "{slot:?}");
        }
    }

    /// The dark bottom of the lobby passing the visibility check now and then, even where the
    /// shop was, isn't the shop: the next match is still found.
    #[test]
    fn lobby_blips_are_not_the_shop() {
        let mut g = playing();
        let elsewhere = || {
            let mut slot = bought();
            slot.rect.x -= 0.05;
            slot
        };
        let lobby = |t: u64| match t % 10_000 {
            0 => shop_of(t, &bought()),
            5_000 => shop_of(t, &elsewhere()),
            _ => hidden(t),
        };
        assert_eq!(reads(&mut g, 500, 120_000, lobby), [ended(0)]);
        assert_eq!(read(&mut g, shop(120_000)), Some(BEGAN));
    }

    /// Minimized from the lobby or the load and back to it: the whole time was away.
    #[test]
    fn minimized_through_the_lobby_is_away() {
        let mut g = playing();
        assert_eq!(reads(&mut g, 500, 10_000, hidden), []);
        // No reads for minutes, then the loading screen, then the next match's shop.
        assert_eq!(reads(&mut g, 200_000, 205_000, hidden), [ended(0)]);
        assert_eq!(read(&mut g, shop(205_000)), Some(BEGAN));
    }

    /// What the player says while the shop is away (a Collab pick in the loading screen) is
    /// the next match's: it outlives forgetting the last. What they said during the last
    /// match goes with it.
    #[test]
    fn what_the_player_says_while_the_shop_is_away_is_the_next_matchs() {
        let mut g = playing();
        pick(&mut g, 3);
        // A pick in a carousel: no new match, and it stays.
        reads(&mut g, 500, 20_000, hidden);
        pick(&mut g, 4);
        read(&mut g, shop(20_000));
        assert_eq!(picked(&g), Some(4));
        // The lobby, with a pick in the loading screen.
        reads(&mut g, 20_500, 60_000, hidden);
        pick(&mut g, 7);
        reads(&mut g, 60_000, 120_000, hidden);
        assert_eq!(read(&mut g, shop(120_000)), Some(BEGAN));
        assert_eq!(picked(&g), Some(7));
        // Said during this match: forgotten with it.
        pick(&mut g, 9);
        reads(&mut g, 120_500, 250_000, hidden);
        assert_eq!(read(&mut g, shop(250_000)), Some(BEGAN));
        assert_eq!(picked(&g), None);
    }

    /// The last match's Collab and ticks are gone while the next one is still being waited for, and
    /// the reader, which may still tell of them, isn't heard.
    #[test]
    fn a_match_is_forgotten_in_the_lobby_not_at_the_next_shop() {
        let mut g = playing();
        pick(&mut g, PICK);
        assert!(told(&mut g, 3, 100));
        reads(&mut g, 500, 70_000, hidden);
        assert!(!g.wants_traits());
        pick(&mut g, 7);
        assert_eq!(reads(&mut g, 70_000, 80_000, hidden), [ended(0)]);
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
        assert_eq!(reads(&mut g, 500, 40_000, hidden), []);
        assert_eq!(g.loading(40_000), Some(ended_and_began(0)));
        assert!(g.wants_traits());
        assert_eq!(picked(&g), None);
        assert!(!told(&mut g, 3, 100), "told again");
        // Picked while it's still up, and hovered in the first round: both stay.
        pick(&mut g, 7);
        assert_eq!(g.loading(41_000), None, "the same one");
        assert!(told(&mut g, 4, 100_000));
        assert_eq!(reads(&mut g, 41_000, 160_000, hidden), []);
        assert_eq!(read(&mut g, shop(160_000)), None, "already begun");
        assert!(!g.wants_traits());
        assert_eq!(picked(&g), Some(7));
        // The next one, after a lobby.
        reads(&mut g, 160_500, 290_000, hidden);
        assert_eq!(g.loading(300_000), Some(BEGAN));
        assert_eq!(picked(&g), None);
    }

    /// The last stretch away ends at the shop itself: the board is over there.
    #[test]
    fn a_match_is_over_at_the_next_ones_shop_when_no_read_came_before_it() {
        let mut g = playing();
        assert_eq!(reads(&mut g, 500, 73_000, hidden), []);
        assert_eq!(read(&mut g, shop(76_000)), Some(ended_and_began(0)));
        assert!(g.in_play());
    }

    #[test]
    fn a_match_is_over_when_the_game_is_gone() {
        let mut g = playing();
        // Gone for a moment, and back.
        assert_eq!(g.no_game(1_000), None);
        assert_eq!(g.no_game(70_000), None);
        assert_eq!(g.game(1, 0), None);
        assert_eq!(g.no_game(80_000), None);
        assert_eq!(g.no_game(150_000), None);
        // Closed: over, and the next game's opening ends what was made active in between.
        assert_eq!(g.no_game(155_000), Some(ended(0)));
        assert_eq!(g.no_game(400_000), None);
        assert_eq!(g.game(2, 400_000), Some(ended_and_began(400_000)));
        // Built in its queue: kept.
        assert_eq!(reads(&mut g, 400_500, 499_000, hidden), []);
        assert_eq!(read(&mut g, shop(500_000)), None);
        // The next game right after the last: over at once.
        assert_eq!(g.game(3, 500_500), Some(ended_and_began(500_500)));
    }

    /// However long it took.
    #[test]
    fn a_match_outlives_an_app_restart() {
        let mut g = resumed(true, 1_000_000);
        assert_eq!(g.no_game(1_000_100), None);
        assert_eq!(g.game(1, 0), None);
        assert_eq!(read(&mut g, shop(1_002_000)), None);
        assert!(g.in_play());
    }

    #[test]
    fn a_match_that_ended_while_the_app_was_away_is_over_in_the_lobby() {
        let mut g = resumed(true, 0);
        assert_eq!(reads(&mut g, 0, 80_000, hidden), [ended(0)]);
    }

    #[test]
    fn a_match_is_over_when_the_app_comes_back_to_another_game() {
        let mut g = resumed(true, 0);
        assert_eq!(g.game(2, 100), Some(ended_and_began(100)));
    }

    #[test]
    fn a_match_is_over_when_the_app_comes_back_to_no_game() {
        let mut g = resumed(true, 1_000_000);
        assert_eq!(g.no_game(1_000_100), None);
        assert_eq!(g.no_game(1_006_000), Some(ended(1_000_000)));
    }

    #[test]
    fn what_was_built_in_the_queue_outlives_an_app_restart() {
        let mut g = resumed(false, 1_000_000);
        assert_eq!(g.game(1, 0), None);
        assert_eq!(read(&mut g, shop(1_100_000)), None);
    }

    #[test]
    fn a_comp_from_after_the_last_games_matches_isnt_the_next_games() {
        let mut g = resumed(false, 1_000_000);
        assert_eq!(g.no_game(2_000_000), None);
        assert_eq!(g.game(2, 2_000_000), Some(ended_and_began(2_000_000)));
        let between = LastGame {
            pid: 2,
            in_play: false,
        };
        assert_eq!(g.last_game(), Some(between));
    }

    #[test]
    fn the_first_game_ever_leaves_the_board() {
        let mut g = first();
        assert_eq!(g.no_game(1_000_100), None);
        assert_eq!(g.no_game(2_000_000), None);
        assert_eq!(g.game(2, 0), None);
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
        g.say(tick(JINX, true));
        g.say(tick("DA_Lux19", true));
        g.say(tick("DA_Lux19", false));
        // Through a carousel.
        reads(&mut g, 500, 20_000, hidden);
        read(&mut g, shop(20_000));
        assert_eq!(done(&g), [JINX]);
        // The next match.
        reads(&mut g, 20_500, 120_000, hidden);
        assert!(g.done().is_empty());
    }
}
