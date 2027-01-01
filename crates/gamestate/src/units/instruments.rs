//! The instruments on the board, followed through a match: they're out of sight while a unit is in the
//! player's hand, and as a fight starts.

use crate::pipelines::board::instruments::Instrument;
use crate::set;
use crate::state::Spot;

/// The instruments as followed through a match.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Instruments {
    standing: Vec<Standing>,
    /// For how long fewer have been in sight than stand there, ms, while they are.
    fewer_ms: Option<u64>,
    /// When the last board was read, Unix ms.
    board_ms: u64,
}

#[derive(Debug, Clone, PartialEq)]
struct Standing {
    spot: Spot,
    /// Its band of cloth over the looks at it on this spot: their sum, and how many.
    band: (u32, u32),
}

/// How long fewer instruments must be in sight before the others are gone: their light goes out as
/// a fight starts, a moment before the board looks like a fight's.
const GONE_MS: u64 = 1_500;
/// The most that one board counts for, ms: a fight may lie between it and the one before.
const LOOK_MS: u64 = 500;

impl Instruments {
    /// Takes what a planning board read at `t_ms` shows of them. Says whether another read of the
    /// same board would say more.
    pub fn see(&mut self, read: Option<&[Instrument]>, t_ms: u64) -> bool {
        let look_ms = t_ms.saturating_sub(self.board_ms).min(LOOK_MS);
        self.board_ms = t_ms;
        let fewer_ms = self.fewer_ms.take().map_or(0, |ms| ms + look_ms);
        let Some(read) = read else { return false };
        if read.len() < self.standing.len() && fewer_ms < GONE_MS {
            self.fewer_ms = Some(fewer_ms);
            return true;
        }
        let was = std::mem::take(&mut self.standing);
        let standing = |i: &Instrument| {
            let before = was.iter().find(|s| s.spot == i.spot);
            let (sum, looks) = before.map_or((0, 0), |s| s.band);
            Standing {
                spot: i.spot,
                band: (sum + u32::from(i.band), looks + 1),
            }
        };
        self.standing = read.iter().map(standing).collect();
        false
    }

    /// Each instrument as the catalog has them, by summon id. The game picks which come, and all do
    /// the same for the hexes about them, so they are told apart only as far as the catalog does:
    /// with two there, the one with the most cloth across it is the second, the pan flute.
    pub fn placed(&self) -> Vec<(&'static str, Spot)> {
        let summons = &set::catalog().summons;
        let ids = summons.iter().filter(|s| s.empowers_adjacent);
        let mut standing: Vec<&Standing> = self.standing.iter().collect();
        let cloth = |s: &&Standing| s.band.0 as f32 / s.band.1.max(1) as f32;
        standing.sort_by(|a, b| cloth(a).total_cmp(&cloth(b)));
        ids.map(|s| s.id.as_str())
            .zip(standing.iter().map(|s| s.spot))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FLUTE: &str = "TFT19_Panflute";

    fn hex(row: u8, column: u8) -> Spot {
        Spot::Hex { row, column }
    }

    #[test]
    fn an_instrument_out_of_sight_for_a_moment_is_still_there() {
        let at = |row, column, band| Instrument {
            spot: hex(row, column),
            band,
        };
        let mut i = Instruments::default();
        assert!(!i.see(Some(&[at(1, 1, 18), at(1, 2, 60)]), 1_000));
        let both = i.placed();
        assert_eq!(both[1], (FLUTE, hex(1, 2)));
        assert_eq!(both[0].1, hex(1, 1));
        // The grid of a held unit, then the light gone as a fight starts.
        assert!(!i.see(None, 2_000));
        assert!(i.see(Some(&[]), 3_000));
        assert_eq!(i.placed(), both);
        // Moved: at once. Gone: once it has been for a while.
        assert!(!i.see(Some(&[at(1, 1, 18), at(3, 5, 60)]), 3_500));
        assert_eq!(i.placed()[1], (FLUTE, hex(3, 5)));
        let mut one_at = |t_ms| i.see(Some(&[at(1, 1, 18)]), t_ms);
        assert!((5_000..5_000 + GONE_MS).step_by(100).all(&mut one_at));
        assert!(!one_at(5_000 + GONE_MS));
        assert_eq!(i.placed().len(), 1);
    }

    #[test]
    fn a_short_look_says_nothing_of_one_after_a_fight() {
        let one = Instrument {
            spot: hex(1, 1),
            band: 18,
        };
        let mut i = Instruments::default();
        i.see(Some(&[one]), 1_000);
        // The light goes out as a fight starts, and isn't up yet as the board is back.
        assert!(i.see(Some(&[]), 2_000));
        assert!(i.see(Some(&[]), 42_000));
        // A unit picked up in between lights the whole grid.
        assert!(!i.see(None, 42_500));
        assert!(i.see(Some(&[]), 44_000));
        assert_eq!(i.placed().len(), 1);
    }
}
