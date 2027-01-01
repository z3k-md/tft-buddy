//! The signs a frame's scene is told by. They are the game's own, not the arena's or the units':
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

use crate::layout::{Anchor, BOARD, PLAYER_LIST, STAGE, Screen, Spot};
use crate::panel;
use crate::pipelines::players::List;
use crate::pixel::{self, chroma, luma_fast};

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

/// The signs found in a frame.
#[derive(Debug, Clone, Default)]
pub struct Cues {
    /// The badge of each row of the player list in sight.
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

/// Finds a frame's signs.
pub fn look<'a>(frame: impl Into<Frame<'a>>, screen: &Screen) -> Cues {
    let frame = frame.into();
    if PLAYER_LIST.px(screen).is_empty() {
        return Cues::default();
    }
    let (round_x, bar) = round_bar(frame, screen);
    Cues {
        round_x,
        bar,
        banner: banner(frame, screen),
        ..player_list(frame, screen)
    }
}

/// Whether a panel lies over the board.
pub fn covered<'a>(frame: impl Into<Frame<'a>>, screen: &Screen) -> bool {
    let _span = buddy_perf::span("gate.covers");
    panel::covers_in(frame.into(), BOARD.px(screen), screen.scale)
}

fn player_list(frame: Frame<'_>, screen: &Screen) -> Cues {
    let _span = buddy_perf::span("gate.players");
    let (r, u) = (PLAYER_LIST.px(screen), screen.scale);
    let list = frame.part(r).to_image();
    let list = List::new(&list, r.x, screen);
    let rows = list.rows();
    let badges = rows.iter().map(|row| {
        let (x, y) = if row.you { YOUR_BADGE } else { BADGE };
        badge(list.image, list.x(x + row.dx), row.y + y * u, u)
    });
    Cues {
        badges: badges.collect(),
        watching: rows.iter().any(|r| r.dx != 0.0 && !r.you),
        light: rows.iter().map(|r| list.light(r)).fold(0.0, f32::max),
        ..Cues::default()
    }
}

/// The badge whose sign is around a point, if there is one: it lies on a dark tab.
///
/// The counts are of the 513 points looked at, whatever the window's size. They were checked against
/// 5,256 rows of 735 collected lists. 19 in 20 ticks and crosses had 37 or more of their colour, the rest
/// fading in, and a tab without one 14 at most. Swords had 28 or more bright points off the dots' line,
/// an empty tab 7 at most. One dot lit has 6. A tab is dark at 346 or more even behind swords, and
/// scenery seldom at more than 162.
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
    if green >= 15 && green > red {
        Some(Badge::Won)
    } else if red >= 15 {
        Some(Badge::Lost)
    } else if off >= 15 {
        Some(Badge::Next)
    } else if line >= 6 && off <= 2 {
        Some(Badge::Fighting)
    } else {
        None
    }
}

/// Where the round on is in the round bar ([`Cues::round_x`]), and whether the bar is on screen.
fn round_bar(frame: Frame<'_>, screen: &Screen) -> (Option<f32>, bool) {
    let _span = buddy_perf::span("gate.round");
    let x = round_x(frame, screen);
    (x, x.is_some() || label_lit(frame, screen))
}

/// The gold of the round on, in the round bar.
fn is_lit(p: &Rgba<u8>) -> bool {
    let [r, g, b, _] = p.0.map(i32::from);
    r > 200 && g > 130 && b < 90 && r > g
}

/// The middle of the gold sign in the round bar, from the window's centre in reference units. The signs
/// seen had 135 to 266 square units of that gold, and a bar with none lit had nothing of it.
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

/// Whether the round's label is there in its full brightness: cream letters, 237 square units of them or
/// more where it was seen and none where it wasn't, and most of what's around them dark.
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

/// The bright rule through the banner: its height, and how far from the window's centre its two
/// halves run.
const RULE_Y: f32 = 168.0;
const RULE_X: (i32, i32) = (90, 190);

/// Whether the banner is up. The rule fades in and out with it, a little up or down. Up, it lights all 25
/// points of a side; halfway it lit 10, and without it one at most was lit.
fn banner(frame: Frame<'_>, screen: &Screen) -> bool {
    let _span = buddy_perf::span("gate.banner");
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::fill;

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
