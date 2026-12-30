//! The gate: what a frame shows, decided before anything is cut from it, so the pipelines only
//! get what is worth reading.
//!
//! The board is let through only as the player's own, while planning, with nothing over it. The
//! rest of a match's display (gold, XP, the shop, the player list) is let through in fights too:
//! the player buys during them, and HP changes as they end. Of a carousel only the round and the
//! timer are. Nothing is of a choice or a menu that dims the screen, or of the result screen. The
//! loading screen says itself whether it's there, so it's never held back here. A region that
//! isn't let through is out of sight, and the game state holds what it last knew of it.
//!
//! What a frame shows is told by the game's own signs, not by the arena or the units:
//! - the **badge** under each player's HP: dots, a tick or a cross while the fights are on,
//!   crossed swords or nothing while planning;
//! - the **banner** that opens a fight, up before the first badge;
//! - the player list's **row out of line**: whose board is being watched;
//! - the **round bar**: a carousel's sign is lit, or its round is on;
//! - how **bright** the list's lettering is: a choice or a menu dims it;
//! - the **panels** over the board ([`panel`]).
//!
//! In the seconds before a fight's banner the units travel to it, on a screen with none of these
//! signs. The board pipeline knows that by the units themselves.

use buddy_vision::Frame;
use image::{Rgba, RgbaImage};
use serde::Serialize;

use crate::cut::Region;
use crate::layout::{Anchor, BOARD, PLAYER_LIST, PLAYER_ROW, STAGE, Screen, Spot};
use crate::pipelines::board::panel;
use crate::pipelines::players;
use crate::pixel::{self, chroma, luma_fast};
use crate::state::Stage;

/// What hangs under a player's HP box.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Badge {
    /// Dots that take turns to light up: their fight is on.
    Fighting,
    /// A green tick: they won it.
    Won,
    /// A red cross: they lost it.
    Lost,
    /// Crossed swords: they may be the next opponent. Shown while planning.
    Next,
}

/// Where a badge's sign is, from the middle of its row's HP box, or of the local player's frame.
const BADGE: (f32, f32) = (195.0, 25.5);
const YOUR_BADGE: (f32, f32) = (175.0, 41.5);
/// Half the size of the box its sign is looked for in, and how far from its line the dots reach.
const SIGN: (f32, f32) = (13.0, 9.0);
const DOTS_REACH: f32 = 3.5;

/// The signs a frame's scene is told by.
#[derive(Debug, Clone, Default)]
pub struct Cues {
    /// The rows of the player list in sight.
    pub rows: usize,
    /// Each row's badge.
    pub badges: Vec<Option<Badge>>,
    /// Another player's row is out of line: theirs is the board on screen.
    pub watching: bool,
    /// How bright the list's lettering is, of 1.
    pub light: f32,
    /// Where the round on is in the round bar, from the window's centre.
    pub round_x: Option<f32>,
    /// The banner that opens a fight is up: the units have moved, and no badge shows yet.
    pub banner: bool,
    /// The round bar is on screen, undimmed.
    pub bar: bool,
}

/// What a frame shows.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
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
/// How long a fight stands after its last badge was seen: its dots all go dark for over a second
/// every few seconds, and once it's over the units take a moment to come back.
const FIGHT_LINGERS_MS: u64 = 3_000;
/// How long the player's own board must have been on screen: the camera travels to it.
const SETTLE_MS: u64 = 300;

impl Cues {
    /// What the frame shows by itself. `round` is the round last read off the bar.
    pub fn scene(&self, round: Option<Stage>) -> Scene {
        if self.rows == 0 && !self.bar {
            return Scene::Off;
        }
        if self.rows > 0 && self.light < LIT {
            return Scene::Dimmed;
        }
        let sign = |x: f32| CAROUSEL_X.iter().any(|c| (x - c).abs() < SIGN_REACH);
        let carousel = match self.round_x {
            Some(x) => sign(x),
            None => round.is_some_and(|r| r.round == CAROUSEL_ROUND && r.stage > 1),
        };
        if carousel {
            return Scene::Carousel;
        }
        if self.rows == 0 {
            return Scene::Unsure;
        }
        // The damage chart leaves only the local player's row.
        let fights = self.badges.iter().flatten().filter(|&&b| b != Badge::Next);
        if self.banner || fights.count() >= self.rows.min(2) {
            Scene::Fight
        } else if self.watching {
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
    /// The rest of a match's display is on screen: its bars, the shop and the player list.
    pub hud: bool,
}

impl Verdict {
    /// Whether a region is worth cutting.
    pub fn opens(&self, region: Region) -> bool {
        match region {
            Region::Board => self.board,
            // Another player's traits and augments show while their board does, and the board in a fight is the
            // one that was planned.
            Region::Traits | Region::Augments => self.scene == Scene::Home,
            // It says itself whether it's on screen.
            Region::Loading => true,
            // Carousels show the round too, and only the round says a carousel is over.
            Region::Stage | Region::Timer => !matches!(self.scene, Scene::Off | Scene::Dimmed),
            _ => self.hud,
        }
    }
}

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
        let mut scene = cues.scene(round);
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
                hud: !matches!(scene, Scene::Off | Scene::Dimmed | Scene::Carousel),
            };
        }
        let since = *self.home_since.get_or_insert(t_ms);
        Verdict {
            scene,
            board: t_ms.saturating_sub(since) >= SETTLE_MS && !covered(),
            hud: true,
        }
    }
}

/// Finds a frame's signs.
pub fn look<'a>(frame: impl Into<Frame<'a>>, screen: &Screen) -> Cues {
    let frame = frame.into();
    let r = PLAYER_LIST.px(screen);
    if r.is_empty() {
        return Cues::default();
    }
    let u = screen.scale;
    let players = buddy_perf::span("gate.players");
    let list = frame.part(r).to_image();
    let left = PLAYER_ROW.bbox(screen).x - r.x as f32;
    let rows = players::glance(&list, left, u);
    let badges = rows
        .iter()
        .map(|row| {
            let (x, y) = if row.you { YOUR_BADGE } else { BADGE };
            badge(&list, left + (x + row.dx) * u, row.y + y * u, u)
        })
        .collect();
    drop(players);
    let round = buddy_perf::span("gate.round");
    let round_x = round_x(frame, screen);
    let bar = round_x.is_some() || label_lit(frame, screen);
    drop(round);
    let _span = buddy_perf::span("gate.banner");
    Cues {
        rows: rows.len(),
        badges,
        watching: rows.iter().any(|r| r.dx != 0.0 && !r.you),
        light: rows.iter().map(|r| r.light).fold(0.0, f32::max),
        round_x,
        bar,
        banner: banner(frame, screen),
    }
}

/// Whether a panel lies over the board.
pub fn covered<'a>(frame: impl Into<Frame<'a>>, screen: &Screen) -> bool {
    let _span = buddy_perf::span("gate.covers");
    panel::covers_in(frame.into(), BOARD.px(screen), screen.scale)
}

/// The badge whose sign is around a point, if there is one: it lies on a dark tab.
fn badge(img: &RgbaImage, x: f32, y: f32, u: f32) -> Option<Badge> {
    let at = |dx: f32, dy: f32| pixel::at(img, x + dx * u, y + dy * u);
    let (mut n, mut dark, mut green, mut red, mut line, mut off) = (0, 0, 0, 0, 0, 0);
    let (rx, ry) = (SIGN.0 as i32, SIGN.1 as i32);
    for dy in -ry..=ry {
        for dx in -rx..=rx {
            let Some(p) = at(dx as f32, dy as f32) else {
                continue;
            };
            n += 1;
            let [r, g, b, _] = p.0.map(i32::from);
            dark += u32::from(luma_fast(p) < 48);
            if g > r + 60 && g > b {
                green += 1;
            } else if r > g + 70 && r > b + 60 {
                red += 1;
            } else if chroma(p) < 40 && luma_fast(p) > 90 {
                if (dy as f32).abs() <= DOTS_REACH {
                    line += 1;
                } else {
                    off += 1;
                }
            }
        }
    }
    if n == 0 || dark * 2 < n {
        return None;
    }
    match () {
        _ if green >= 15 && green > red => Some(Badge::Won),
        _ if red >= 15 => Some(Badge::Lost),
        _ if off >= 15 => Some(Badge::Next),
        _ if line >= 6 && off <= 2 => Some(Badge::Fighting),
        _ => None,
    }
}

/// The gold of the round on, in the round bar.
fn is_lit(p: &Rgba<u8>) -> bool {
    let [r, g, b, _] = p.0.map(i32::from);
    r > 200 && g > 130 && b < 90 && r > g
}

/// The middle of the gold sign in the round bar, from the window's centre in reference units.
fn round_x(frame: Frame<'_>, screen: &Screen) -> Option<f32> {
    let r = Spot::new(Anchor::Center, -200.0, 6.0, 400.0, 36.0).px(screen);
    let (mut sum, mut n) = (0.0f32, 0u32);
    for y in r.y..r.y + r.h {
        for x in r.x..r.x + r.w {
            if is_lit(frame.get_pixel(x, y)) {
                sum += x as f32;
                n += 1;
            }
        }
    }
    (n as f32 >= 60.0 * screen.scale * screen.scale)
        .then(|| (sum / n as f32 - screen.centre_x()) / screen.scale)
}

/// The bright rule through the banner: its height, and how far from the window's centre its two
/// halves run.
const RULE_Y: f32 = 168.0;
const RULE_X: (i32, i32) = (90, 190);

/// Whether the banner is up. The rule fades in and out with it, a little up or down.
fn banner(frame: Frame<'_>, screen: &Screen) -> bool {
    let lit = |x: f32, y: f32| {
        let (x, y) = (screen.centre_x() + x * screen.scale, y * screen.scale);
        let (x, y) = (x.round() as u32, y.round() as u32);
        x < frame.width() && y < frame.height() && {
            let [r, g, b, _] = frame.get_pixel(x, y).0.map(i32::from);
            b >= 200 && g >= 120 && b >= r + 30
        }
    };
    let side = |sign: f32| {
        let points = (RULE_X.0..RULE_X.1).step_by(4);
        let n = points.len();
        let on = points.filter(|&x| {
            (-4..=4).any(|dy| lit(sign * x as f32, RULE_Y + dy as f32))
                // A rule, not a bright sky: that goes on both above and below.
                && !(lit(sign * x as f32, RULE_Y - 16.0) && lit(sign * x as f32, RULE_Y + 16.0))
        });
        on.count() * 10 >= n * 8
    };
    side(-1.0) && side(1.0)
}

/// Whether the round's label is there in its full brightness: cream letters, most of what's
/// around them dark.
fn label_lit(frame: Frame<'_>, screen: &Screen) -> bool {
    let r = STAGE.px(screen);
    let (mut cream, mut dark) = (0, 0);
    for y in r.y..r.y + r.h {
        for x in r.x..r.x + r.w {
            let p = frame.get_pixel(x, y);
            let l = luma_fast(p);
            cream += u32::from(l > 170 && chroma(p) < 60 && p[0] > p[2]);
            dark += u32::from(l < 60);
        }
    }
    let least = 60.0 * screen.scale * screen.scale;
    cream as f32 >= least && dark * 3 >= r.w * r.h
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::fill;

    const HOME: Stage = Stage { stage: 2, round: 5 };

    /// The signs of a planning screen on the player's own board, for the tests to change.
    fn planning() -> Cues {
        Cues {
            rows: 8,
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
        let scene = |c: Cues| c.scene(Some(HOME));
        assert_eq!(scene(planning()), Scene::Home);
        assert_eq!(scene(Cues::default()), Scene::Off);
        assert_eq!(scene(fighting()), Scene::Fight);
        let mut swords = planning();
        swords.badges = vec![Some(Badge::Next); 8];
        assert_eq!(scene(swords), Scene::Home, "swords are for planning");
        let mut one = planning();
        one.badges[3] = Some(Badge::Won);
        assert_eq!(scene(one.clone()), Scene::Home, "one badge is a misread");
        (one.rows, one.badges) = (1, vec![Some(Badge::Won)]);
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
        assert_eq!(with(|c| c.rows = 0), Scene::Unsure);
    }

    #[test]
    fn a_folded_round_bar_leaves_the_carousel_to_its_round() {
        let folded = Cues {
            round_x: None,
            ..planning()
        };
        let at = |stage, round| folded.scene(Some(Stage { stage, round }));
        assert_eq!(at(3, 4), Scene::Carousel);
        assert_eq!(at(3, 5), Scene::Home);
        assert_eq!(at(1, 4), Scene::Home, "stage 1 opens with its carousel");
        assert_eq!(folded.scene(None), Scene::Home);
    }

    #[test]
    fn the_board_opens_once_the_players_own_has_settled() {
        let mut gate = Gate::default();
        let v = gate.judge(&planning(), Some(HOME), 1_000, || panic!("not settled"));
        assert!(!v.board);
        let v = gate.judge(&planning(), Some(HOME), 1_000 + SETTLE_MS, || true);
        assert!(!v.board && v.hud, "a panel closes only the board");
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
        assert_eq!(
            (dark.scene, dark.board, dark.hud),
            (Scene::Fight, false, true)
        );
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

    #[test]
    fn badges_are_told_by_colour_and_shape() {
        let tab = || RgbaImage::from_pixel(60, 40, Rgba([10, 16, 20, 255]));
        let read = |img: &RgbaImage| badge(img, 30.0, 20.0, 1.0);
        assert_eq!(read(&tab()), None);
        let mut dots = tab();
        for x in [22, 29, 36] {
            fill(&mut dots, x, 18, 3, 3, [200, 200, 190]);
        }
        assert_eq!(read(&dots), Some(Badge::Fighting));
        let mut won = tab();
        fill(&mut won, 26, 14, 6, 10, [40, 200, 90]);
        assert_eq!(read(&won), Some(Badge::Won));
        let mut lost = tab();
        fill(&mut lost, 26, 14, 6, 10, [210, 50, 50]);
        assert_eq!(read(&lost), Some(Badge::Lost));
        let mut swords = tab();
        fill(&mut swords, 28, 12, 4, 16, [200, 200, 190]);
        assert_eq!(read(&swords), Some(Badge::Next));
        let sky = RgbaImage::from_pixel(60, 40, Rgba([180, 190, 200, 255]));
        assert_eq!(read(&sky), None, "no dark tab");
    }

    #[test]
    fn the_banner_is_a_rule_and_not_a_sky() {
        let screen = Screen::new(3440, 1440);
        let blue = [120, 200, 255];
        let mut frame = RgbaImage::from_pixel(3440, 400, Rgba([20, 20, 30, 255]));
        assert!(!banner((&frame).into(), &screen));
        fill(&mut frame, 1720 - 200, 167, 400, 3, blue);
        assert!(banner((&frame).into(), &screen));
        // Bright art just above it.
        fill(&mut frame, 1720 - 200, 140, 400, 20, blue);
        assert!(banner((&frame).into(), &screen));
        fill(&mut frame, 1720 - 200, 100, 400, 150, blue);
        assert!(!banner((&frame).into(), &screen));
    }

    #[test]
    fn the_round_bars_gold_sign_is_found_from_the_centre() {
        let screen = Screen::new(3440, 1440);
        let mut frame = RgbaImage::new(3440, 100);
        assert_eq!(round_x((&frame).into(), &screen), None);
        fill(&mut frame, 1720 - 75 - 6, 16, 12, 12, [230, 170, 50]);
        let x = round_x((&frame).into(), &screen).expect("a sign");
        assert!((x + 75.0).abs() < 1.0, "{x}");
    }
}
