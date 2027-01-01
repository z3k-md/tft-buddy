//! The hexes of the player's half, and where the bars of units on them put their feet. In reference
//! units: x from the window's centre, y from its top. Fitted to the bars of ~3,000 units on planning
//! boards in four 3440×1440 Set 19 recordings.
//!
//! The feet aren't where the hexes are drawn. A bar hangs nearer the camera than the floor, so the feet
//! right under it stand some 5% further apart than the hexes do. What looks at the floor has its own
//! measurements: [`super::grid`] of the edges it looks at, and [`super::instruments`] of the camera.

use crate::state::Spot;

const ROWS: usize = 4;
const COLUMNS: usize = 7;
/// Feet y of the rows, 0 nearest the middle of the board.
const ROW_Y: [f32; ROWS] = [575.0, 680.0, 785.0, 902.0];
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

/// A hex, numbered along the rows: the one nearest the middle of the board first, each from the left.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Hex(usize);

impl Hex {
    pub const COUNT: usize = ROWS * COLUMNS;

    #[cfg(test)]
    pub const fn at(row: usize, column: usize) -> Hex {
        Hex(row * COLUMNS + column)
    }

    pub fn all() -> impl Iterator<Item = Hex> {
        (0..Hex::COUNT).map(Hex)
    }

    pub fn index(self) -> usize {
        self.0
    }

    pub fn column(self) -> usize {
        self.0 % COLUMNS
    }

    /// How many rows it is from the one nearest the middle of the board.
    pub fn row(self) -> usize {
        self.0 / COLUMNS
    }

    /// How many rows it is from the one nearest the bench.
    pub fn rows_up(self) -> usize {
        ROWS - 1 - self.row()
    }

    /// Whether its row sits half a hex to the right of the others.
    pub fn is_shifted(self) -> bool {
        self.row() % 2 == 1
    }

    pub fn spot(self) -> Spot {
        Spot::Hex {
            row: self.row() as u8,
            column: self.column() as u8,
        }
    }

    /// Where the feet of a unit on it are.
    pub fn feet(self) -> (f32, f32) {
        let half = if self.is_shifted() { 0.5 } else { 0.0 };
        let pitch = PITCH + PITCH_GROWTH * self.row() as f32;
        let x = MIDDLE_X + pitch * (self.column() as f32 - 3.0 + half);
        (x, ROW_Y[self.row()])
    }
}

/// The hex nearest where a unit's feet are, and whether it stands on it. Neighbouring rows' hexes sit
/// half a hex apart sideways, so how far across a unit is off tells its row where a tall or short
/// model's bar would not.
pub fn nearest((feet_x, feet_y): (f32, f32)) -> (Spot, bool) {
    let off = |hex: Hex| {
        let (x, y) = hex.feet();
        let dy = feet_y - y;
        let past_its_row = (-ABOVE - dy).max(dy - BELOW).max(0.0);
        (past_its_row, (feet_x - x).abs())
    };
    // Rows its feet could be in come first, then the hex nearest across.
    let far = |hex: Hex| {
        let (past_its_row, across) = off(hex);
        past_its_row * 10.0 + across
    };
    let hex = Hex::all().min_by(|&a, &b| far(a).total_cmp(&far(b)));
    let hex = hex.expect("the board has hexes");
    let (past_its_row, across) = off(hex);
    (hex.spot(), past_its_row == 0.0 && across <= ACROSS)
}

/// The hex under a unit too tall for [`nearest`]: the first row whose hex is right under it. In the
/// back rows that may be the row two before its own, whose hexes are in line with it: no matter, as a
/// dummy's hex says nothing to anyone.
pub fn under_a_tall_one((feet_x, feet_y): (f32, f32)) -> Option<Spot> {
    let under = |hex: &Hex| {
        let (x, y) = hex.feet();
        (ABOVE..=TALL_ABOVE).contains(&(y - feet_y)) && (feet_x - x).abs() <= TALL_ACROSS
    };
    Hex::all().find(under).map(Hex::spot)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_hex_is_its_own_spot_and_the_floor_around_the_board_is_none() {
        for hex in Hex::all() {
            let (x, y) = hex.feet();
            // However tall or short its model.
            for dy in [-100.0, 0.0, 70.0] {
                assert_eq!(nearest((x + 15.0, y + dy)), (hex.spot(), true), "{dy}");
            }
        }
        for y in ROW_Y {
            assert!(!nearest((-750.0, y)).1, "left of the row at {y}");
            assert!(!nearest((650.0, y)).1, "right of the row at {y}");
        }
        // Between two hexes of the second row, too far from the rows above and below.
        let (x, y) = Hex::at(1, 3).feet();
        assert!(!nearest((x + 40.0, y)).1);
        // Across the middle, where the other player's units stand.
        assert!(!nearest((Hex::at(0, 3).feet().0, MIDLINE - 120.0)).1);
    }
}
