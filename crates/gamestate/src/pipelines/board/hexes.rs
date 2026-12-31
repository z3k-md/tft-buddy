//! The hexes of the player's half, by where the bars of units on them put their feet. In reference
//! units: x from the window's centre, y from its top. Fitted to the bars of ~3,000 units on planning
//! boards in four 3440×1440 Set 19 recordings.

use crate::state::Spot;

pub const ROWS: usize = 4;
pub const COLUMNS: usize = 7;
/// Feet y of the rows, 0 nearest the middle of the board.
pub const ROW_Y: [f32; ROWS] = [575.0, 680.0, 785.0, 902.0];
/// Where the player's half meets the far half: halfway between the front row and the row beyond it.
pub const MIDLINE: f32 = ROW_Y[0] - (ROW_Y[1] - ROW_Y[0]) / 2.0;

/// x of the middle hex of the even rows; the odd rows sit half a hex to its right.
const MIDDLE_X: f32 = -80.0;
/// The hexes' pitch in the front row, and how much it grows with each row nearer the camera.
const PITCH: f32 = 160.0;
const PITCH_GROWTH: f32 = 5.5;

/// How far a unit's feet may sit from its hex's centre and still stand on it: across (90% of units
/// sit within 18), and up and down, where a tall model's bar puts its feet well above its hex and a
/// short one's up to 70 below.
const ACROSS: f32 = 35.0;
const ABOVE: f32 = 110.0;
const BELOW: f32 = 75.0;
/// The same for the one unit that may stand taller than any champion, the Training Dummy that grows
/// with its health (the Tower's).
const TALL_ACROSS: f32 = 40.0;
const TALL_ABOVE: f32 = 230.0;

fn all() -> impl Iterator<Item = (usize, usize)> {
    (0..ROWS).flat_map(|row| (0..COLUMNS).map(move |column| (row, column)))
}

pub fn spot((row, column): (usize, usize)) -> Spot {
    Spot::Hex {
        row: row as u8,
        column: column as u8,
    }
}

pub fn x((row, column): (usize, usize)) -> f32 {
    let half = if row % 2 == 1 { 0.5 } else { 0.0 };
    MIDDLE_X + (PITCH + PITCH_GROWTH * row as f32) * (column as f32 - 3.0 + half)
}

/// The hex nearest where a unit's feet are, and whether it stands on it. Neighbouring rows' hexes sit
/// half a hex apart sideways, so how far across a unit is off tells its row where a tall or short
/// model's bar would not.
pub fn nearest((feet_x, feet_y): (f32, f32)) -> (Spot, bool) {
    let off = |hex: (usize, usize)| {
        let dy = feet_y - ROW_Y[hex.0];
        let past_its_row = (-ABOVE - dy).max(dy - BELOW).max(0.0);
        (past_its_row, (feet_x - x(hex)).abs())
    };
    // Rows its feet could be in come first, then the hex nearest across.
    let far = |hex: (usize, usize)| {
        let (past_its_row, across) = off(hex);
        past_its_row * 10.0 + across
    };
    let hex = all()
        .min_by(|&a, &b| far(a).total_cmp(&far(b)))
        .unwrap_or_default();
    let (past_its_row, across) = off(hex);
    (spot(hex), past_its_row == 0.0 && across <= ACROSS)
}

/// The hex under a unit too tall for [`nearest`]: the first row whose hex is right under it. In the
/// back rows that may be the row two before its own, whose hexes are in line with it: no matter, as a
/// dummy's hex says nothing to anyone.
pub fn under_a_tall_one((feet_x, feet_y): (f32, f32)) -> Option<Spot> {
    let under = |&hex: &(usize, usize)| {
        (ABOVE..=TALL_ABOVE).contains(&(ROW_Y[hex.0] - feet_y))
            && (feet_x - x(hex)).abs() <= TALL_ACROSS
    };
    all().find(under).map(spot)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_hex_is_its_own_spot_and_the_floor_around_the_board_is_none() {
        for hex in all() {
            // However tall or short its model.
            for dy in [-100.0, 0.0, 70.0] {
                let feet = (x(hex) + 15.0, ROW_Y[hex.0] + dy);
                assert_eq!(nearest(feet), (spot(hex), true), "{dy}");
            }
        }
        for y in ROW_Y {
            assert!(!nearest((-750.0, y)).1, "left of the row at {y}");
            assert!(!nearest((650.0, y)).1, "right of the row at {y}");
        }
        // Between two hexes of the second row, too far from the rows above and below.
        assert!(!nearest((x((1, 3)) + 40.0, ROW_Y[1])).1);
        // Across the middle, where the other player's units stand.
        assert!(!nearest((x((0, 3)), MIDLINE - 120.0)).1);
    }
}
