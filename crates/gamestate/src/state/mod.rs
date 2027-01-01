//! What is known of the match by the readings so far ([`GameState`]).

mod augments;
mod board;
mod reading;

use std::collections::BTreeMap;
use std::time::Instant;

use buddy_match::{Latest, Unit};
use serde::Serialize;
use ts_rs::TS;

// What every source of match state has in common with this one.
pub use buddy_match::{Place, Spot, Stage, Xp};

pub use augments::Augment;
use augments::AugmentsKnown;
pub(crate) use board::units_shown;
pub use board::{BoardRead, BoardUnit};
pub(crate) use reading::Fresh;
pub use reading::{
    Field, Loading, LoadingCard, PanelUnit, Player, Reading, ShopSlot, TraitRow, TraitsRead,
};

use crate::cut::Region;
use crate::gate::Scene;
use crate::known::{Known, Since, Visibility};
use crate::match_state::instrument;
use crate::matches::{Cause, Epoch, NewMatch};
use crate::odds::{self, Odds};
use crate::players::standings::{self, Standings};
use crate::rules;
use crate::set;
use crate::units::{Followed, Instruments, Units};

/// The game state: what is known of every field, by the readings so far ([`Known`]).
#[derive(Debug, Clone, Default, PartialEq, Serialize, TS)]
pub struct GameState {
    /// What the newest frame showed.
    pub scene: Scene,
    /// When that frame was captured, Unix ms.
    pub scene_ms: u64,
    pub stage: Known<Stage>,
    /// Seconds left in the current phase. Never held: out of sight, it has no value.
    pub timer: Known<u32>,
    pub level: Known<u32>,
    pub xp: Known<Xp>,
    /// The shop odds by cost, percent, 1-cost first: by the trusted level, so as good as it is.
    pub odds: Option<Odds>,
    pub gold: Known<u32>,
    /// The streak shown by the flame, as a count.
    pub streak: Known<u32>,
    pub shop: Known<Vec<ShopSlot>>,
    /// The player list, a row for each place from the top.
    pub players: Standings,
    /// The loading screen this match began with, if it was seen: every player and their name.
    pub loading: Option<Loading>,
    /// The player's units as last seen on a planning board: held through fights, scouting and
    /// anything else that hides it.
    pub board: Known<BoardRead>,
    /// The player's trait list, as last read whole.
    pub traits: Known<TraitsRead>,
    /// The player's augments, in the order they came.
    pub augments: Known<Vec<Augment>>,
    /// Who has Collab this match, so far as the game has shown it.
    pub collab: CollabSeen,
    #[serde(skip)]
    pub(crate) augments_known: Option<AugmentsKnown>,
    /// Which champion each unit is, followed from board to board.
    #[serde(skip)]
    pub(crate) units: Units,
    /// The instruments on the board, followed the same way.
    #[serde(skip)]
    pub(crate) instruments: Instruments,
    /// Each region's pipeline.
    #[ts(as = "BTreeMap<String, Lane>")]
    pub lanes: BTreeMap<Region, Lane>,
    /// When and why the readings last started over: a capture restart or a new match.
    pub epoch: Epoch,
}

impl GameState {
    /// A new match began in the same run: forget every reading, the board too, and keep the
    /// lanes' counts. A loading screen seen since the old match was last under way is the new
    /// match's: the new match only shows in the player list, after it.
    pub fn new_match(&mut self, m: NewMatch) {
        let lanes = std::mem::take(&mut self.lanes);
        let loading = self.loading.take().filter(|l| l.since_ms > m.since_ms);
        *self = Self {
            lanes,
            loading,
            epoch: Epoch {
                generation: self.epoch.generation.next(),
                cause: Cause::NewMatch(m),
            },
            ..Self::default()
        };
    }

    /// The units of the last planning board, with what the shop and their pictures say of each.
    pub fn followed(&self) -> impl Iterator<Item = Followed> {
        self.units.followed()
    }

    /// The player's units and the instruments, each with where it stands: what [`rules::BOARD`]
    /// calls the same board may have them elsewhere.
    pub(crate) fn placed(&self) -> Vec<Unit> {
        let units = self.board.value.iter().flat_map(|b| &b.units);
        let instruments = self.instruments.placed().into_iter().map(instrument);
        units.map(Unit::from).chain(instruments).collect()
    }

    /// Since when each field `region` gives has been as it is: one for each place in the player
    /// list, and none for what's kept as something else (the loading screen, the tooltips).
    pub fn since(&self, region: Region) -> Vec<Since> {
        match region {
            Region::Stage => vec![(&self.stage).into()],
            Region::Timer => vec![(&self.timer).into()],
            Region::Level => vec![(&self.level).into()],
            Region::Xp => vec![(&self.xp).into()],
            Region::Gold => vec![(&self.gold).into()],
            Region::Streak => vec![(&self.streak).into()],
            Region::Shop => vec![(&self.shop).into()],
            Region::Players => self.players.iter().map(Since::from).collect(),
            Region::Board => vec![(&self.board).into()],
            Region::Traits => vec![(&self.traits).into()],
            Region::Augments => vec![(&self.augments).into()],
            Region::Loading | Region::TraitTip | Region::UnitTip | Region::UnitPanel => vec![],
        }
    }

    /// Whether the screen showed a match less than `within_ms` ago: by its scene
    /// ([`crate::gate`]), a round, or a row of the player list. The lobby and the loading screen
    /// have none of them, though TFT keeps its window open between matches; a held round says nothing.
    pub fn in_match(&self, now_ms: u64, within_ms: u64) -> bool {
        (self.scene != Scene::Off && now_ms.saturating_sub(self.scene_ms) < within_ms)
            || self.stage.fresh(now_ms, within_ms).is_some()
            || self
                .players
                .iter()
                .any(|p| p.fresh(now_ms, within_ms).is_some())
    }

    /// Whether a loading screen was up less than `within_ms` ago.
    pub fn loading_shown(&self, now_ms: u64, within_ms: u64) -> bool {
        let lane = self.lanes.get(&Region::Loading);
        lane.is_some_and(|l| now_ms.saturating_sub(l.seen_ms) < within_ms)
    }

    /// The round as the stage lane last saw it, once it has taken a cut. It's what the lane sees
    /// now, not a round held from before: none while the bar is covered, and nothing at all while
    /// the round is in doubt.
    pub fn round_seen(&self) -> Option<RoundSeen> {
        let lane = self.lanes.get(&Region::Stage)?;
        (self.stage.sight != Visibility::Doubted).then(|| RoundSeen {
            stage: self.stage.now().copied(),
            t_ms: lane.seen_ms,
        })
    }

    /// Takes in what was read of a cut: the match that began with it, its lane's progress and the
    /// reading itself, which may leave a field in doubt ([`Self::apply`]).
    pub(crate) fn take(&mut self, fresh: Fresh) -> bool {
        if let Some(m) = fresh.new_match {
            self.new_match(m);
        }
        let region = fresh.reading.region();
        let lane = self.lanes.entry(region).or_default();
        lane.took(fresh.t_ms, fresh.ms);
        self.apply(fresh.reading, fresh.t_ms)
    }

    /// Takes in a pipeline's newest reading, of a cut captured at `t_ms`. Says whether it left a
    /// field in doubt: the region's next cut should be read even if it looks unchanged, for the
    /// second read that settles it.
    pub fn apply(&mut self, reading: Reading, t_ms: u64) -> bool {
        match reading {
            Reading::Stage { stage } => self.stage.read(stage, t_ms, &rules::ROUND),
            Reading::Timer { timer } => {
                let doubt = self.timer.read(timer, t_ms, &rules::free());
                self.timer.drop_unseen();
                doubt
            }
            Reading::Level { level } => {
                // A 10 with its 0 covered reads as 1, which no level goes back to.
                let past_1 = self.level.value > Some(1);
                let level = level.map(|f| Field {
                    value: f.value.filter(|&level| level > 1 || !past_1),
                    ..f
                });
                let doubt = self.level.read(level, t_ms, &rules::LEVEL);
                self.odds = self.level.value.and_then(odds::at);
                doubt
            }
            Reading::Xp { xp } => {
                let xp = xp.map(|f| Field {
                    value: f.value.filter(rules::possible_xp),
                    ..f
                });
                self.xp.read(xp, t_ms, &rules::XP)
            }
            Reading::Gold { gold } => self.gold.read(gold, t_ms, &rules::free()),
            Reading::Streak { streak } => self.streak.read(streak, t_ms, &rules::STREAK),
            Reading::Shop { shop } => {
                if let Some(slots) = &shop {
                    self.units.shop(slots, t_ms);
                }
                // A card that's changing is bought, or still coming in: the next read says which.
                let changing = shop.iter().flatten().any(|s| s.changed);
                let shop = shop.map(Field::from);
                self.shop.read(shop, t_ms, &rules::free()) || changing
            }
            // A list with a row covered says too little to replace a whole one.
            Reading::Traits { traits } => {
                let traits = traits.map(|t| Field::new("", t.whole().then_some(t)));
                self.traits.read(traits, t_ms, &rules::free())
            }
            Reading::Augments { augments } => self.read_augments(augments, t_ms),
            Reading::Players { players } => standings::read(&mut self.players, players, t_ms),
            Reading::Board { board, phase, .. } => self.read_board(board, phase, t_ms),
            // It stands for the match it leads into.
            Reading::Loading { loading } => {
                self.loading = loading.or(self.loading.take());
                false
            }
            Reading::TraitTip { portraits } | Reading::UnitTip { portraits } => {
                self.collab.tooltip(&portraits.unwrap_or_default(), t_ms);
                false
            }
            Reading::UnitPanel { unit } => {
                if let Some(PanelUnit {
                    unit_id,
                    collab: Some(has),
                }) = unit
                {
                    self.collab.panel(unit_id, has, t_ms);
                }
                false
            }
        }
    }

    /// Notes a cut of `region` captured at `t_ms` that looks the same as the last one read: what
    /// that one showed is still so. Not for the timer, which moves on by itself: a digit's
    /// change can be too small to see, so only a read confirms it.
    pub(crate) fn still(&mut self, region: Region, t_ms: u64) {
        match region {
            Region::Stage => self.stage.still(t_ms),
            Region::Timer => {}
            Region::Level => self.level.still(t_ms),
            Region::Xp => self.xp.still(t_ms),
            Region::Gold => self.gold.still(t_ms),
            Region::Streak => self.streak.still(t_ms),
            Region::Shop => {
                self.shop.still(t_ms);
                self.units.shop_unchanged(t_ms);
            }
            Region::Players => self.players.iter_mut().for_each(|p| p.still(t_ms)),
            Region::Loading | Region::TraitTip | Region::UnitTip | Region::UnitPanel => {}
            Region::Board => self.board.still(t_ms),
            Region::Traits => self.traits.still(t_ms),
            Region::Augments => self.augments.still(t_ms),
        }
    }

    /// Notes that `region` wasn't worth reading in the newest frame: covered, or not on screen.
    pub fn out_of_sight(&mut self, region: Region) {
        self.lose(region, Visibility::Hidden);
    }

    /// Notes a cut of `region` whose read failed: it showed something, and nothing came of it.
    pub(crate) fn failed(&mut self, region: Region) {
        self.lose(region, Visibility::Unreadable);
    }

    fn lose(&mut self, region: Region, sight: Visibility) {
        match region {
            Region::Stage => self.stage.lost(sight),
            Region::Timer => {
                self.timer.lost(sight);
                self.timer.drop_unseen();
            }
            Region::Level => self.level.lost(sight),
            Region::Xp => self.xp.lost(sight),
            Region::Gold => self.gold.lost(sight),
            Region::Streak => self.streak.lost(sight),
            Region::Shop => self.shop.lost(sight),
            Region::Players => self.players.iter_mut().for_each(|p| p.lost(sight)),
            Region::Loading | Region::TraitTip | Region::UnitTip | Region::UnitPanel => {}
            Region::Board => self.board.lost(sight),
            Region::Traits => self.traits.lost(sight),
            Region::Augments => self.augments.lost(sight),
        }
    }
}

/// The round as the stage lane last saw it, and when: what tells a PvE round's monsters from
/// another player's units on the board.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RoundSeen {
    /// The round read, or `None` when the lane read none: the round bar can be covered or
    /// garbled, or not yet shown at a match's opening.
    pub stage: Option<Stage>,
    /// The capture time of the newest stage cut the lane took, read or skipped as unchanged,
    /// Unix ms.
    pub t_ms: u64,
}

/// Who has Collab, as the game's own panels have shown it this match.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, TS)]
pub struct CollabSeen {
    /// Everyone with it, off its tooltip.
    pub everyone: Option<Latest<Vec<String>>>,
    /// Whether a unit has it, off the unit's panel.
    pub units: BTreeMap<String, Latest<bool>>,
}

impl CollabSeen {
    /// Takes in who a tooltip showed. Another trait's shows no group.
    fn tooltip(&mut self, shown: &[Option<String>], t_ms: u64) {
        let groups = set::collab();
        if let Some(group) = groups.and_then(|g| Some(&g.groups[g.shown_by(shown)?])) {
            self.everyone = Some(Latest {
                value: group.clone(),
                as_of_ms: t_ms,
            });
        }
    }

    /// Takes in whether a unit's panel showed it has Collab.
    fn panel(&mut self, unit_id: String, has: bool, t_ms: u64) {
        let has = Latest {
            value: has,
            as_of_ms: t_ms,
        };
        self.units.insert(unit_id, has);
    }
}

/// How one region's pipeline is doing.
#[derive(Debug, Clone, Default, PartialEq, Serialize, TS)]
pub struct Lane {
    /// The capture time of the frame its latest reading came from, Unix ms.
    pub t_ms: u64,
    /// The capture time of the newest cut it took, read or skipped as unchanged, Unix ms.
    pub seen_ms: u64,
    /// How long its latest read took, ms.
    pub ms: f32,
    /// Cuts read, and cuts skipped because they hadn't changed since the last read.
    pub reads: u64,
    pub skipped: u64,
    /// Reads that panicked; the pipeline is made anew after each.
    pub panics: u32,
    /// Why the lane last failed, if it has; it stops reading once it keeps failing.
    pub error: Option<String>,
    /// When its value last became another here, for the performance log.
    #[serde(skip)]
    pub landed: Option<Instant>,
}

impl Lane {
    /// Notes a read of the cut captured at `t_ms` that took `ms`.
    fn took(&mut self, t_ms: u64, ms: f32) {
        self.t_ms = t_ms;
        self.seen_ms = t_ms;
        self.ms = ms;
        self.reads += 1;
        self.error = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::matches::Generation;
    use crate::pipelines::board::{Phase, RoundKind};

    #[test]
    fn a_loading_screen_counts_for_a_moment_after_it_was_seen() {
        let mut s = GameState::default();
        assert!(!s.loading_shown(5_000, 2_000));
        s.lanes.entry(Region::Loading).or_default().seen_ms = 5_000;
        assert!(s.loading_shown(6_999, 2_000));
        assert!(!s.loading_shown(7_000, 2_000));
    }

    fn stage(stage: u8, round: u8) -> Reading {
        Reading::Stage {
            stage: Some(Stage { stage, round }.into()),
        }
    }

    fn level(level: u32) -> Reading {
        Reading::Level {
            level: Some(level.into()),
        }
    }

    fn list(hp: u32) -> Reading {
        Reading::Players {
            players: Some(vec![Player::local(0, Some(hp))]),
        }
    }

    #[test]
    fn only_what_is_on_screen_now_shows_a_match() {
        let garbled = Reading::Stage {
            stage: Some(Field::new("?-?", None)),
        };
        let mut s = GameState::default();
        assert!(!s.in_match(0, 2_000));
        s.apply(garbled, 1_000);
        assert!(!s.in_match(1_000, 2_000), "a garbled read is no round");
        s.apply(stage(2, 1), 2_000);
        assert!(s.in_match(2_100, 2_000));
        assert!(!s.in_match(4_000, 2_000), "the lane stopped");
        s.apply(Reading::Stage { stage: None }, 2_200);
        assert_eq!(s.stage.value, Some(Stage { stage: 2, round: 1 }));
        assert!(!s.in_match(2_200, 2_000), "a held round is no evidence");
        s.apply(list(100), 2_300);
        assert!(s.in_match(2_300, 2_000));
        s.apply(Reading::Players { players: None }, 2_400);
        assert!(s.players[0].value.is_some());
        assert!(!s.in_match(2_400, 2_000), "nor is a held player list");
    }

    #[test]
    fn who_has_collab_comes_off_its_tooltip_and_the_panels() {
        let mut s = GameState::default();
        let shown = |ids: &[String]| ids.iter().cloned().map(Some).collect::<Vec<_>>();
        let groups = set::collab().expect("the set's groups");
        let group = &groups.groups[4];
        // Another trait's.
        let portraits = Some(shown(&group[1..]));
        s.apply(Reading::TraitTip { portraits }, 1);
        assert_eq!(s.collab, CollabSeen::default());
        let portraits = Some(shown(&[group.as_slice(), &groups.always].concat()));
        s.apply(Reading::UnitTip { portraits }, 2);
        s.apply(Reading::TraitTip { portraits: None }, 3);
        let everyone = Latest {
            value: group.clone(),
            as_of_ms: 2,
        };
        assert_eq!(s.collab.everyone, Some(everyone));
        for (collab, t_ms) in [(None, 4), (Some(true), 5)] {
            let unit_id = "DA_Zeri19".to_owned();
            let unit = Some(PanelUnit { unit_id, collab });
            s.apply(Reading::UnitPanel { unit }, t_ms);
        }
        let zeri = Latest {
            value: true,
            as_of_ms: 5,
        };
        assert_eq!(s.collab.units, [("DA_Zeri19".into(), zeri)].into());
    }

    #[test]
    fn a_shop_with_a_card_changing_is_read_again() {
        let mut s = GameState::default();
        let shop = |changed| Reading::Shop {
            shop: Some(vec![ShopSlot {
                name: None,
                unread: false,
                changed,
            }]),
        };
        assert!(s.apply(shop(true), 1));
        assert!(!s.apply(shop(false), 2));
    }

    #[test]
    fn the_round_seen_is_the_one_on_screen_with_the_lanes_newest_cut() {
        let mut s = GameState::default();
        assert_eq!(s.round_seen(), None, "no stage cut taken yet");
        s.apply(stage(3, 7), 5_000);
        s.lanes.entry(Region::Stage).or_default().seen_ms = 5_000;
        assert_eq!(
            s.round_seen(),
            Some(RoundSeen {
                stage: Some(Stage { stage: 3, round: 7 }),
                t_ms: 5_000
            })
        );
        // Held, but not seen.
        s.apply(Reading::Stage { stage: None }, 5_100);
        assert_eq!(s.round_seen().map(|r| r.stage), Some(None));
        s.apply(stage(2, 1), 5_200);
        assert_eq!(s.round_seen(), None, "in doubt, it's no round and no blank");
    }

    #[test]
    fn xp_that_fills_its_bar_is_no_value() {
        let xp = |current, needed| Reading::Xp {
            xp: Some(Xp { current, needed }.into()),
        };
        let mut s = GameState::default();
        s.apply(xp(2, 18), 1);
        for t in [2, 3] {
            assert!(!s.apply(xp(18, 18), t));
        }
        assert_eq!(s.xp.sight, Visibility::Unreadable);
        assert_eq!(s.xp.value.map(|x| x.current), Some(2));
    }

    #[test]
    fn the_timer_is_gone_once_out_of_sight() {
        let timer = |value| Reading::Timer {
            timer: Some(Field::new("", value)),
        };
        let mut s = GameState::default();
        s.apply(timer(Some(12)), 1_000);
        // A new phase starts anywhere.
        assert!(!s.apply(timer(Some(30)), 1_100));
        // A cut that looks the same doesn't say the same second is still on.
        s.still(Region::Timer, 2_500);
        assert_eq!((s.timer.now(), s.timer.confirmed_ms), (Some(&30), 1_100));
        s.apply(Reading::Timer { timer: None }, 2_600);
        assert_eq!(s.timer, Known::default());
        s.apply(timer(Some(28)), 2_700);
        s.apply(timer(None), 2_800);
        assert_eq!(
            (s.timer.value, s.timer.sight),
            (None, Visibility::Unreadable)
        );
    }

    #[test]
    fn the_odds_follow_the_trusted_level() {
        let mut s = GameState::default();
        assert_eq!(s.odds, None);
        s.apply(level(5), 1);
        assert_eq!(s.odds, odds::at(5));
        s.apply(Reading::Level { level: None }, 2);
        s.apply(level(8), 3);
        assert_eq!(s.odds, odds::at(5), "held, and 8 is in doubt");
        s.apply(level(8), 4);
        assert_eq!(s.odds, odds::at(8));
    }

    #[test]
    fn gold_goes_from_any_amount_to_any_other_at_once() {
        let mut s = GameState::default();
        for (t_ms, gold) in [(1, 15), (2, 3), (3, 60)] {
            let read = Field::new("", Some(gold));
            s.apply(Reading::Gold { gold: Some(read) }, t_ms);
            assert_eq!(s.gold.now(), Some(&gold));
        }
    }

    #[test]
    fn a_10_with_its_0_covered_is_no_level_1() {
        let mut s = GameState::default();
        s.apply(level(1), 1);
        assert_eq!(s.level.now(), Some(&1));
        s.apply(level(9), 2);
        s.apply(level(9), 3);
        s.apply(level(1), 4);
        s.apply(level(1), 5);
        assert_eq!(s.level.value, Some(9));
    }

    #[test]
    fn a_failed_read_confirms_nothing() {
        let mut s = GameState::default();
        s.apply(level(5), 1);
        s.failed(Region::Level);
        s.still(Region::Level, 9);
        assert_eq!((s.level.value, s.level.confirmed_ms), (Some(5), 1));
        assert_eq!(s.level.sight, Visibility::Unreadable);
    }

    #[test]
    fn a_new_match_forgets_everything_but_the_lanes() {
        let mut s = GameState::default();
        s.apply(stage(6, 5), 1);
        s.apply(level(9), 1);
        s.apply(level(2), 2);
        s.apply(list(12), 1);
        let board = Reading::Board {
            board: Some(BoardRead::default()),
            phase: Phase::Planning,
            round: RoundKind::Unknown,
        };
        s.apply(board, 1);
        s.lanes.entry(Region::Level).or_default().reads = 2;
        let m = NewMatch {
            since_ms: 1,
            at_ms: 2,
        };
        s.new_match(m);
        let lanes = s.lanes.clone();
        assert_eq!(lanes[&Region::Level].reads, 2);
        assert_eq!(
            s,
            GameState {
                lanes,
                epoch: Epoch {
                    generation: Generation(1),
                    cause: Cause::NewMatch(m),
                },
                ..GameState::default()
            }
        );
        // The new match's first reads are trusted at once, and no old doubt seconds them.
        assert!(!s.apply(stage(1, 1), 3) && !s.apply(list(100), 3));
        assert_eq!(s.players[0].now().and_then(|p| p.hp), Some(100));
    }

    #[test]
    fn a_field_is_sent_with_its_value_its_times_and_how_it_looks_now() {
        let mut s = GameState::default();
        s.apply(level(4), 1_000);
        s.apply(Reading::Level { level: None }, 2_000);
        assert_eq!(
            serde_json::to_value(&s).expect("json")["level"],
            serde_json::json!({
                "value": 4,
                "confirmed_ms": 1_000,
                "changed_ms": 1_000,
                "sight": "hidden",
                "raw": "",
                "doubt": null,
            })
        );
    }

    #[test]
    fn a_new_match_keeps_the_loading_screen_that_led_into_it() {
        let loading = |since_ms| Reading::Loading {
            loading: Some(Loading {
                since_ms,
                seen_ms: since_ms,
                cards: Vec::new(),
            }),
        };
        // The old match was last under way at 5 000.
        let new_match = NewMatch {
            since_ms: 5_000,
            at_ms: 9_000,
        };
        for (since_ms, kept) in [(7_000, true), (1_000, false)] {
            let mut s = GameState::default();
            s.apply(loading(since_ms), since_ms);
            // A cut without one doesn't undo it.
            s.apply(Reading::Loading { loading: None }, since_ms + 1);
            s.new_match(new_match);
            assert_eq!(s.loading.is_some(), kept, "seen at {since_ms}");
        }
    }
}
