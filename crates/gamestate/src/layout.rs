//! Where the game's UI sits on screen, in reference units (`buddy_vision::layout`). The trait list
//! hangs from the window's left edge, the player list from its right, the round bar from its centre
//! and the strip over the shop from the bottom HUD's.
//!
//! The numbers were measured on 3440×1440 frames (Dec 22, 2026), where one reference unit is one
//! pixel.

pub use buddy_vision::layout::{Anchor, Bbox, Px, Screen, Spot};

// The regions the ingress cuts out (`Region::px`), and the spots a pipeline finds in its own crop
// with `Cut::spot`.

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

/// The rows of the player list down the right edge, at a fixed pitch and ordered by HP. The local
/// player's is drawn larger (a big HP number and no name) but keeps its slot.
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

/// The rows of the trait list down the left edge, right of the item bench: one a trait at a fixed
/// pitch, the active ones first. Under a full list a badge says how many more there are ("3+").
pub const TRAIT_ROWS: usize = 9;
/// The middle of the first row, and the pitch between rows.
pub const TRAIT_FIRST_Y: f32 = 378.0;
pub const TRAIT_PITCH: f32 = 70.9;
/// The rows and the badge, and the longest names.
pub const TRAITS: Spot = Spot::new(Anchor::Left, 80.0, 340.0, 340.0, 710.0);

/// A cell of the player's augments, a strip over the item bench left of the board. It hangs by its
/// middle, which on another player's board is 18 further right.
pub const AUGMENT_CELL: f32 = 50.7;
pub const AUGMENT_MIDDLE: f32 = -599.0;
pub const AUGMENT_TOP: f32 = 303.0;
/// The most there is room for: three picks, and what a few of them and other players' give.
pub const MAX_AUGMENTS: usize = 6;
pub const AUGMENTS: Spot = Spot::new(Anchor::Center, -760.0, 290.0, 322.0, 76.0);

/// The board and bench, with the near rows of the far half: the player's units' health bars and
/// bodies, and room to see a unit cross the middle in a fight.
pub const BOARD: Spot = Spot::new(Anchor::Center, -900.0, 250.0, 1800.0, 860.0);

/// The middle of each player's name on the loading screen's cards, two rows of four: x from the
/// window's centre, y from its top.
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
