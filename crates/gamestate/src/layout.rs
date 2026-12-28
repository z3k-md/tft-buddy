//! Where the game's UI sits on screen.
//!
//! The UI scales with the window's height, so every spot is written in a 1440-pixel-tall
//! reference frame (`buddy_vision::layout::REF_HEIGHT`). Its x is measured from the place the
//! element hangs from, which stays put as the window gets wider or narrower:
//! - [`Anchor::Left`] and [`Anchor::Right`]: the window's left or right edge (the trait list, the
//!   player list);
//! - [`Anchor::Center`]: the window's centre (the round bar at the top);
//! - [`Anchor::Hud`]: the bottom HUD's centre. The game doesn't always draw the HUD at the
//!   window's centre (it has been seen ~90 px left of it), so its offset is found on each frame
//!   by the shop reader and passed in as [`Screen::hud_dx`].
//!
//! The numbers were measured on 3440×1440 frames (Dec 22, 2026), where one reference unit is one
//! pixel.

pub use buddy_vision::layout::{Bbox, Px, Screen};

/// What a spot's x is measured from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Anchor {
    Left,
    Center,
    Hud,
    Right,
}

/// A rectangle in reference units: x from its [`Anchor`], y from the window's top.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Spot {
    pub anchor: Anchor,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Spot {
    pub const fn new(anchor: Anchor, x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { anchor, x, y, w, h }
    }

    /// The same spot moved by reference units.
    pub const fn offset(self, dx: f32, dy: f32) -> Self {
        Self {
            x: self.x + dx,
            y: self.y + dy,
            ..self
        }
    }

    /// The spot in frame pixels.
    pub fn bbox(self, screen: &Screen) -> Bbox {
        let origin = match self.anchor {
            Anchor::Left => 0.0,
            Anchor::Center => screen.centre_x(),
            Anchor::Hud => screen.hud_x(),
            Anchor::Right => screen.width as f32,
        };
        screen.place(origin, self.x, self.y, self.w, self.h)
    }

    /// The spot in whole frame pixels, clipped to the frame (empty when wholly outside it): each
    /// edge rounded to the nearest pixel ([`Bbox::rounded`]).
    pub fn px(self, screen: &Screen) -> Px {
        self.bbox(screen).rounded(screen.width, screen.height)
    }
}

// ---------------------------------------------------------------------------------------------
// The regions the ingress cuts out, one per pipeline (`Region::px`). A pipeline that reads
// several spots in its region finds them in its own crop with `Cut::spot`.

/// The stage and round ("2-1"), at the left end of the round bar at the top centre. The label
/// moves with the bar's layout: about -296..-261 when the bar is collapsed, -254..-215 when it's
/// expanded (after a person icon at -289..-266), and -176..-141 on stage 1's shorter bar. The
/// spot holds all three; the stage pipeline finds the label in it.
pub const STAGE: Spot = Spot::new(Anchor::Center, -310.0, 4.0, 180.0, 42.0);
/// The phase timer's seconds, at the right end of the round bar. The number sits about +235..+272
/// on the expanded and collapsed bars, and +150..+190 on stage 1's shorter bar; the spot holds
/// both, and the timer pipeline finds the number in it.
pub const TIMER: Spot = Spot::new(Anchor::Center, 120.0, 4.0, 185.0, 42.0);

/// "Lvl. 3", at the left end of the strip over the shop.
pub const LEVEL: Spot = Spot::new(Anchor::Hud, -830.0, 1170.0, 100.0, 48.0);
/// XP toward the next level, "2/6", right of the level.
pub const XP: Spot = Spot::new(Anchor::Hud, -690.0, 1170.0, 100.0, 48.0);
/// Gold and its coin. The two are centred together, so the number drifts as its digits change.
pub const GOLD: Spot = Spot::new(Anchor::Hud, 40.0, 1170.0, 135.0, 48.0);
/// The win or loss streak, right of the flame.
pub const STREAK: Spot = Spot::new(Anchor::Hud, 220.0, 1170.0, 70.0, 48.0);

// The shop's band is cut by `buddy_vision::shop::rows`, which the shop reader is built around.

/// The player list down the right edge: eight rows at a fixed pitch, ordered by HP. The local
/// player's row is drawn larger (a big HP number and no name) but keeps its slot.
pub const PLAYER_SLOTS: usize = 8;
/// The centre of the first row, and the pitch between rows.
pub const PLAYER_FIRST_Y: f32 = 265.0;
pub const PLAYER_PITCH: f32 = 107.3;
/// One row's name and HP, centred on its row: the name ends just left of the HP box.
pub const PLAYER_ROW: Spot = Spot::new(Anchor::Right, -300.0, -24.0, 222.0, 48.0);
/// The whole list, with room left of the rows' spots for the longest names (16 characters; one
/// with a couple of "W"s already reaches past them).
pub const PLAYER_LIST: Spot = Spot::new(
    Anchor::Right,
    -380.0,
    PLAYER_FIRST_Y - 30.0,
    302.0,
    PLAYER_PITCH * PLAYER_SLOTS as f32,
);

/// The row for slot `i`, inside [`PLAYER_LIST`].
pub fn player_row(i: usize) -> Spot {
    PLAYER_ROW.offset(0.0, PLAYER_FIRST_Y + PLAYER_PITCH * i as f32)
}

/// The trait list down the left edge, right of the item bench: a row a trait at a fixed pitch, the
/// active ones first, and under a full list a badge with how many more there are ("3+").
pub const TRAIT_ROWS: usize = 9;
/// The middle of the first row, and the pitch between rows.
pub const TRAIT_FIRST_Y: f32 = 378.0;
pub const TRAIT_PITCH: f32 = 70.9;
/// The rows and the badge, and the longest names.
pub const TRAITS: Spot = Spot::new(Anchor::Left, 80.0, 340.0, 340.0, 710.0);

/// The player's augments, a strip of square cells over the item bench left of the board. It hangs
/// by its middle, which on another player's board is 18 further right.
pub const AUGMENT_CELL: f32 = 50.7;
pub const AUGMENT_MIDDLE: f32 = -599.0;
pub const AUGMENT_TOP: f32 = 303.0;
/// The most there is room for: three picks, and what a few of them and other players' give.
pub const MAX_AUGMENTS: usize = 6;
pub const AUGMENTS: Spot = Spot::new(Anchor::Center, -760.0, 290.0, 322.0, 76.0);

/// The board and bench, with the near rows of the far half: the player's units' health bars and
/// bodies, and room to see a unit cross the middle in a fight.
pub const BOARD: Spot = Spot::new(Anchor::Center, -900.0, 250.0, 1800.0, 860.0);

/// The loading screen's cards, one a player, in two rows of four: the middle of each card's
/// name, x from the window's centre, y from its top.
pub const LOADING_COLUMNS: [f32; 4] = [-573.0, -191.0, 191.0, 573.0];
pub const LOADING_ROWS: [f32; 2] = [446.0, 1088.0];
/// The room a name has around that point: the card's width, less its frame.
pub const LOADING_NAME: Spot = Spot::new(Anchor::Center, -160.0, -18.0, 320.0, 36.0);
/// The small round portrait under a name: its middle from the name's, and the radius of its
/// gold rim.
pub const LOADING_PORTRAIT_DY: f32 = 64.0;
pub const LOADING_PORTRAIT_R: f32 = 33.0;
/// Every name and portrait.
pub const LOADING: Spot = Spot::new(Anchor::Center, -735.0, 425.0, 1470.0, 770.0);

/// A trait's tooltip beside the trait list, wherever down the list its trait is, and one beside a
/// unit's panel. Its left edge is a few units in.
pub const TRAIT_TIP: Spot = Spot::new(Anchor::Left, 328.0, 340.0, 456.0, 1060.0);
pub const UNIT_TIP: Spot = Spot::new(Anchor::Right, -789.0, 200.0, 456.0, 900.0);
/// The traits and the name in a unit's panel, its left edge a few units in.
pub const UNIT_PANEL: Spot = Spot::new(Anchor::Right, -337.0, 290.0, 280.0, 216.0);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn anchors_place_spots_from_their_edge() {
        let s = Screen::new(3440, 1440);
        assert_eq!(Spot::new(Anchor::Left, 10.0, 0.0, 5.0, 5.0).px(&s).x, 10);
        assert_eq!(
            Spot::new(Anchor::Center, -10.0, 0.0, 5.0, 5.0).px(&s).x,
            1710
        );
        assert_eq!(
            Spot::new(Anchor::Right, -10.0, 0.0, 5.0, 5.0).px(&s).x,
            3430
        );
        let hud = s.with_hud(-86.0);
        assert_eq!(Spot::new(Anchor::Hud, 0.0, 0.0, 5.0, 5.0).px(&hud).x, 1634);
    }

    #[test]
    fn spots_scale_with_height_and_clip() {
        let s = Screen::new(1920, 1080);
        let p = Spot::new(Anchor::Right, -100.0, 100.0, 200.0, 40.0).px(&s);
        assert_eq!((p.x, p.y, p.w, p.h), (1845, 75, 75, 30));
    }

    #[test]
    fn player_rows_sit_inside_the_list() {
        let s = Screen::new(3440, 1440).with_hud(-88.0);
        let inside = |outer: Spot, inner: Spot| {
            let (o, i) = (outer.px(&s), inner.px(&s));
            i.x >= o.x && i.y >= o.y && i.x + i.w <= o.x + o.w && i.y + i.h <= o.y + o.h
        };
        for i in 0..PLAYER_SLOTS {
            assert!(inside(PLAYER_LIST, player_row(i)), "player row {i}");
        }
    }
}
