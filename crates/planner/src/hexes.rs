//! The hex board: which hexes are taken, where auto-placement goes next, and which hexes touch.

use crate::edit::{EditError, EditErrorCode};
use crate::plan::{BACK_FILL, BOARD_COLS, BOARD_ROWS, FRONT_FILL, Hex, PlanSummon, PlanUnit};

/// Which hexes of the board are taken.
#[derive(Debug, Clone, Default)]
pub(crate) struct Occupancy([[bool; BOARD_COLS as usize]; BOARD_ROWS as usize]);

impl Occupancy {
    /// The hexes the units stand on.
    pub fn of(units: &[PlanUnit]) -> Occupancy {
        let mut taken = Occupancy::default();
        for hex in units.iter().filter_map(|u| u.hex) {
            taken.take(hex);
        }
        taken
    }

    pub fn with_summons(mut self, summons: &[PlanSummon]) -> Occupancy {
        for hex in summons.iter().filter_map(|s| s.hex) {
            self.take(hex);
        }
        self
    }

    /// Whether `hex` is on the board and free.
    pub fn is_free(&self, hex: Hex) -> bool {
        on_board(hex) && !self.0[usize::from(hex.row)][usize::from(hex.col)]
    }

    /// Takes `hex` if it's on the board and free, and says whether it was.
    pub fn take(&mut self, hex: Hex) -> bool {
        let free = self.is_free(hex);
        if free {
            self.0[usize::from(hex.row)][usize::from(hex.col)] = true;
        }
        free
    }

    /// Refuses an edit that puts something on `hex` when it can't stand there.
    pub fn check(&self, hex: Hex) -> Result<(), EditError> {
        if self.is_free(hex) {
            return Ok(());
        }
        Err(if on_board(hex) {
            EditError::new(EditErrorCode::Occupied, "Another unit stands there")
        } else {
            EditError::new(EditErrorCode::BadHex, "The unit doesn't fit there")
        })
    }

    /// The first free hex as [`crate::PlanEdit::Add`] fills them. A full side spills into the other;
    /// `None` only when the board is full.
    pub fn auto_hex(&self, front: bool) -> Option<Hex> {
        let (rows, cols) = if front {
            ([0, 1, 2, 3], FRONT_FILL)
        } else {
            ([3, 2, 1, 0], BACK_FILL)
        };
        rows.into_iter()
            .flat_map(|row| cols.map(|col| Hex { row, col }))
            .find(|&hex| self.is_free(hex))
    }
}

fn on_board(hex: Hex) -> bool {
    hex.row < BOARD_ROWS && hex.col < BOARD_COLS
}

/// The hexes next to `hex` that are on the board. Rows 1 and 3 sit half a hex right, so an odd row's
/// neighbours above and below are at `col` and `col + 1`, an even row's at `col - 1` and `col`.
pub(crate) fn neighbours(hex: Hex) -> impl Iterator<Item = Hex> {
    let Hex { row, col } = hex;
    let right = col + row % 2;
    // Off the top or the left end it wraps, which is off the board too.
    [
        (row, col.wrapping_sub(1)),
        (row, col + 1),
        (row.wrapping_sub(1), right.wrapping_sub(1)),
        (row.wrapping_sub(1), right),
        (row + 1, right.wrapping_sub(1)),
        (row + 1, right),
    ]
    .into_iter()
    .map(|(row, col)| Hex { row, col })
    .filter(|&hex| on_board(hex))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn neighbours_follow_the_shifted_rows() {
        #[derive(serde::Deserialize)]
        struct Case {
            hex: Hex,
            neighbours: Vec<Hex>,
        }
        // The UI works them out too, and its tests read the same cases.
        let cases = include_str!("../tests/fixtures/neighbours.json");
        for case in serde_json::from_str::<Vec<Case>>(cases).unwrap() {
            let found: Vec<Hex> = neighbours(case.hex).collect();
            assert_eq!(found, case.neighbours, "{:?}", case.hex);
        }
    }
}
