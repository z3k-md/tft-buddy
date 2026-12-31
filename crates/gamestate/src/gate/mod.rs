//! The gate: what a frame shows, decided before anything is cut from it, so the pipelines only
//! get what is worth reading.
//!
//! The board is let through only as the player's own, while planning, with nothing over it. The
//! rest of a match's display (gold, XP, the shop, the player list) is let through in fights too:
//! the player buys during them, and HP changes as they end. Of a carousel only the round and the
//! timer are. Nothing is of a choice or a menu that dims the screen, or of the result screen. The
//! loading screen says itself whether it's there, so it's never held back here. A region that
//! isn't let through is out of sight, and the game state holds what it last knew of it.

mod signs;

use serde::Serialize;
use ts_rs::TS;

pub use self::signs::{Badge, Cues, covered, look};
use crate::cut::Region;
use crate::state::Stage;

/// What a frame shows.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum Scene {
    /// No match.
    #[default]
    Off,
    /// A match, dimmed by a menu or a choice.
    Dimmed,
    /// A match, but the player list is out of sight, so nothing says which part of it.
    Unsure,
    Carousel,
    Fight,
    /// Another player's board while planning.
    Away,
    /// The player's own board while planning.
    Home,
}

/// The signs of the rounds that are carousels, from the window's centre: the middle one of a
/// stage's seven, and the first of stage 1's four.
const CAROUSEL_X: [f32; 2] = [0.0, -75.0];
const SIGN_REACH: f32 = 10.0;
/// The round of a stage that is a carousel.
const CAROUSEL_ROUND: u8 = 4;
/// The list's lettering is dimmed under this.
const LIT: f32 = 0.9;

impl Scene {
    /// What a frame with these signs shows by itself. `round` is the round last read off the bar.
    fn of(cues: &Cues, round: Option<Stage>) -> Self {
        let rows = cues.badges.len();
        if rows == 0 && !cues.bar {
            return Scene::Off;
        }
        if rows > 0 && cues.light < LIT {
            return Scene::Dimmed;
        }
        let sign = |x: f32| CAROUSEL_X.iter().any(|c| (x - c).abs() < SIGN_REACH);
        let carousel = match cues.round_x {
            Some(x) => sign(x),
            None => round.is_some_and(|r| r.round == CAROUSEL_ROUND && r.stage > 1),
        };
        if carousel {
            return Scene::Carousel;
        }
        if rows == 0 {
            return Scene::Unsure;
        }
        // The damage chart leaves only the local player's row.
        let fights = cues.badges.iter().flatten().filter(|&&b| b != Badge::Next);
        if cues.banner || fights.count() >= rows.min(2) {
            Scene::Fight
        } else if cues.watching {
            Scene::Away
        } else {
            Scene::Home
        }
    }
}

/// What to make of a frame.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Verdict {
    pub scene: Scene,
    /// The player's own board is on screen while planning, with nothing over it.
    pub board: bool,
}

impl Verdict {
    /// Whether a region is worth cutting.
    pub fn opens(&self, region: Region) -> bool {
        match region {
            Region::Board => self.board,
            // Another player's traits and augments show while their board does, and the board in a
            // fight is the one that was planned.
            Region::Traits | Region::Augments => self.scene == Scene::Home,
            // It says itself whether it's on screen.
            Region::Loading => true,
            // Carousels show the round too, and only the round says a carousel is over.
            Region::Stage | Region::Timer => !matches!(self.scene, Scene::Off | Scene::Dimmed),
            _ => !matches!(self.scene, Scene::Off | Scene::Dimmed | Scene::Carousel),
        }
    }
}

/// How long a fight stands after its last badge was seen: its dots all go dark for over a second
/// every few seconds, and once it's over the units take a moment to come back.
const FIGHT_LINGERS_MS: u64 = 3_000;
/// How long the player's own board must have been on screen: the camera travels to it.
const SETTLE_MS: u64 = 300;

/// Decides on each frame in turn.
#[derive(Debug, Default)]
pub struct Gate {
    /// When a sign of a fight was last seen, Unix ms.
    fight_ms: Option<u64>,
    /// Since when every frame showed the player's own board, Unix ms.
    home_since: Option<u64>,
}

impl Gate {
    /// What to make of a frame captured at `t_ms`. `round` is the last one read off the bar.
    /// `covered` says whether a panel lies over the board ([`covered`]): it's only asked when that
    /// decides something.
    pub fn judge(
        &mut self,
        cues: &Cues,
        round: Option<Stage>,
        t_ms: u64,
        covered: impl FnOnce() -> bool,
    ) -> Verdict {
        let mut scene = Scene::of(cues, round);
        if scene == Scene::Fight {
            self.fight_ms = Some(t_ms);
        }
        let lingers = |since: u64| t_ms.saturating_sub(since) < FIGHT_LINGERS_MS;
        if matches!(scene, Scene::Home | Scene::Away) && self.fight_ms.is_some_and(lingers) {
            scene = Scene::Fight;
        }
        if scene != Scene::Home {
            self.home_since = None;
            return Verdict {
                scene,
                board: false,
            };
        }
        let since = *self.home_since.get_or_insert(t_ms);
        Verdict {
            scene,
            board: t_ms.saturating_sub(since) >= SETTLE_MS && !covered(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOME: Stage = Stage { stage: 2, round: 5 };

    /// The signs of a planning screen on the player's own board, for the tests to change.
    fn planning() -> Cues {
        Cues {
            badges: vec![None; 8],
            light: 1.0,
            round_x: Some(35.0),
            bar: true,
            ..Cues::default()
        }
    }

    fn fighting() -> Cues {
        Cues {
            badges: vec![Some(Badge::Fighting); 8],
            ..planning()
        }
    }

    #[test]
    fn each_scene_has_its_signs() {
        let scene = |c: Cues| Scene::of(&c, Some(HOME));
        assert_eq!(scene(planning()), Scene::Home);
        assert_eq!(scene(Cues::default()), Scene::Off);
        assert_eq!(scene(fighting()), Scene::Fight);
        let mut swords = planning();
        swords.badges = vec![Some(Badge::Next); 8];
        assert_eq!(scene(swords), Scene::Home, "swords are for planning");
        let mut one = planning();
        one.badges[3] = Some(Badge::Won);
        assert_eq!(scene(one.clone()), Scene::Home, "one badge is a misread");
        one.badges = vec![Some(Badge::Won)];
        assert_eq!(scene(one), Scene::Fight, "the damage chart hides the rest");
        let with = |change: fn(&mut Cues)| {
            let mut c = planning();
            change(&mut c);
            scene(c)
        };
        assert_eq!(with(|c| c.banner = true), Scene::Fight);
        assert_eq!(with(|c| c.watching = true), Scene::Away);
        assert_eq!(with(|c| c.light = 0.5), Scene::Dimmed);
        assert_eq!(with(|c| c.round_x = Some(1.0)), Scene::Carousel);
        assert_eq!(with(|c| c.round_x = Some(-75.0)), Scene::Carousel);
        assert_eq!(with(|c| c.badges.clear()), Scene::Unsure);
    }

    #[test]
    fn a_folded_round_bar_leaves_the_carousel_to_its_round() {
        let folded = Cues {
            round_x: None,
            ..planning()
        };
        let at = |stage, round| Scene::of(&folded, Some(Stage { stage, round }));
        assert_eq!(at(3, 4), Scene::Carousel);
        assert_eq!(at(3, 5), Scene::Home);
        assert_eq!(at(1, 4), Scene::Home, "stage 1 opens with its carousel");
        assert_eq!(Scene::of(&folded, None), Scene::Home);
    }

    #[test]
    fn the_board_opens_once_the_players_own_has_settled() {
        let mut gate = Gate::default();
        let v = gate.judge(&planning(), Some(HOME), 1_000, || panic!("not settled"));
        assert!(!v.board);
        let v = gate.judge(&planning(), Some(HOME), 1_000 + SETTLE_MS, || true);
        assert!(!v.board && v.opens(Region::Gold), "only the board");
        let mut at = |c: &Cues, t| gate.judge(c, Some(HOME), t, || false);
        assert!(at(&planning(), 2_000).board, "and it opens right after");
        let away = Cues {
            watching: true,
            ..planning()
        };
        assert!(!at(&away, 3_000).board);
        assert!(!at(&planning(), 3_100).board, "the camera is on its way");
        assert!(at(&planning(), 3_100 + SETTLE_MS).board);
    }

    #[test]
    fn a_fight_outlasts_its_badges() {
        let mut gate = Gate::default();
        let unasked = || panic!("a fight's board is closed, covered or not");
        gate.judge(&fighting(), Some(HOME), 1_000, unasked);
        let dark = gate.judge(&planning(), Some(HOME), 3_900, unasked);
        assert_eq!((dark.scene, dark.board), (Scene::Fight, false));
        let over = gate.judge(&planning(), Some(HOME), 1_000 + FIGHT_LINGERS_MS, || false);
        assert_eq!(over.scene, Scene::Home);
    }

    #[test]
    fn what_each_scene_lets_through() {
        let open = |c: &Cues| {
            let mut gate = Gate::default();
            gate.judge(c, Some(HOME), 0, || false);
            let v = gate.judge(c, Some(HOME), 10_000, || false);
            Region::ALL
                .into_iter()
                .filter(|&r| v.opens(r))
                .collect::<Vec<_>>()
        };
        assert_eq!(open(&planning()), Region::ALL);
        let fight = open(&fighting());
        assert_eq!(fight.len(), Region::ALL.len() - 3, "all but the board's");
        for closed in [Region::Board, Region::Traits, Region::Augments] {
            assert!(!fight.contains(&closed));
        }
        let carousel = Cues {
            round_x: Some(0.0),
            ..planning()
        };
        assert_eq!(open(&carousel).len(), 3, "the round, timer and loading");
        assert_eq!(open(&Cues::default()), [Region::Loading]);
    }
}
