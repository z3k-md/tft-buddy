//! The player's units as read off a planning board, and which boards the state believes.

use buddy_match::{Place, Spot, Stars};
use serde::{Deserialize, Serialize, Serializer};
use ts_rs::TS;

use super::{Field, GameState};
use crate::known::Visibility;
use crate::layout::Px;
use crate::pipelines::board::Phase;
use crate::pipelines::board::instruments::Instrument;
use crate::rules;
use crate::sight::{Look, USUAL_SIZE};
use crate::units::Beside;

/// How long units missing from the board can be held as only out of sight: far longer than a
/// tooltip stays up or a fight's start takes, so no misread can freeze the board.
const OUT_OF_SIGHT_MS: u64 = 60_000;

/// How long ago the trait list may have been read and still be the one beside a board.
const LIST_MS: u64 = 1_500;

/// The player's units on a planning board.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct BoardRead {
    /// The capture time of the frame it was read from, Unix ms.
    pub t_ms: u64,
    /// Another player's units (red bars) are in sight: a PvE round's monsters, or a fight's first
    /// moments.
    pub enemies: bool,
    /// A panel (a tooltip) lies over part of it: units under it aren't among these. Live, the gate
    /// keeps such a board from being read; only the tools that read cuts by themselves see one.
    pub covered: bool,
    /// The player has a unit in the hand: the hexes are outlined.
    #[serde(default)]
    pub dragging: bool,
    /// Its place among `units`, where that's known.
    #[serde(default)]
    pub in_hand: Option<usize>,
    /// Board first, then bench; each top to bottom, left to right.
    #[serde(serialize_with = "with_places")]
    pub units: Vec<BoardUnit>,
    /// The instruments on it, which have no bar; `None` when they couldn't be told.
    #[serde(default)]
    pub instruments: Option<Vec<Instrument>>,
}

impl BoardRead {
    /// How many units there are of each star level, or `None` when one's stars couldn't be read.
    pub fn stars(&self) -> Option<Stars> {
        Stars::count(self.units.iter().map(|u| u.star))
    }
}

/// One of the player's units, found by its health bar.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct BoardUnit {
    #[ts(type = "string")]
    pub spot: Spot,
    /// 1 to 3, or `None` when the bar's emblem couldn't be read.
    pub star: Option<u8>,
    /// Which champion it is, by its set pack id; `None` when that isn't sure. In a [`Reading`]
    /// it's what the one picture says, in the [`GameState`] what the match so far does
    /// ([`crate::units`]).
    pub unit_id: Option<String>,
    /// How large it's drawn, in percent: [`USUAL_SIZE`], but for a dummy that has grown taller than
    /// any champion.
    #[serde(default = "usual_size")]
    pub size: u16,
    /// What its picture says; `None` when no one looked.
    #[serde(skip)]
    pub look: Option<Look>,
    /// The health bar, emblem to frame end, in frame pixels.
    pub bar: Px,
    /// Where its model is drawn, around and below the bar, in frame pixels: what identifies it.
    pub body: Px,
}

/// What boards saved without a size had.
fn usual_size() -> u16 {
    USUAL_SIZE
}

/// A saved unit has its place written out beside its spot, which says it already.
fn with_places<S: Serializer>(units: &[BoardUnit], s: S) -> Result<S::Ok, S::Error> {
    #[derive(Serialize)]
    struct Placed<'a> {
        place: Place,
        #[serde(flatten)]
        unit: &'a BoardUnit,
    }
    s.collect_seq(units.iter().map(|unit| Placed {
        place: unit.spot.place(),
        unit,
    }))
}

/// A board's units without their pixels, sorted, so two reads of the same units match however
/// they stand.
pub(crate) fn units_shown(b: &BoardRead) -> Vec<(Place, Option<u8>, Option<&str>)> {
    let units = b.units.iter();
    let mut shown: Vec<_> = units
        .map(|u| (u.spot.place(), u.star, u.unit_id.as_deref()))
        .collect();
    shown.sort();
    shown
}

impl GameState {
    /// Takes in a board's reading, and names its units. The board pipeline decided, before it
    /// remembered anything, that this is the planning board, or that it can't tell: the round it
    /// was read in included. Says whether the next cut should be read even if it looks unchanged.
    pub(super) fn read_board(&mut self, board: Option<BoardRead>, phase: Phase, t_ms: u64) -> bool {
        let Some(mut board) = board else {
            let unsure = matches!(phase, Phase::Held | Phase::Unsure);
            let unread = unsure.then(|| Field::new("", None));
            return self.board.read(unread, t_ms, &rules::BOARD);
        };
        if self.hides_units(&board, t_ms) {
            self.board.lost(Visibility::Unreadable);
            return false;
        }
        let unnamed = self.units.board(&mut board);
        let list = self.traits.fresh(t_ms, LIST_MS).map(|list| Beside {
            list,
            changed_ms: self.traits.changed_ms,
        });
        let unfitted = self.units.fit(&mut board, list, self.level.value);
        self.units.log_names(t_ms);
        let unplaced = self.instruments.see(board.instruments.as_deref(), t_ms);
        let doubted = self.board.read(Some(board.into()), t_ms, &rules::BOARD);
        unnamed || unfitted || unplaced || doubted
    }

    /// Units held from before are missing from the board just read, and are as likely out of
    /// sight as gone: a panel lies over it, or every fielded unit is missing at once and none
    /// went to the bench. That is a fight starting: they leave for the arena before the board
    /// looks like a fight's.
    fn hides_units(&self, read: &BoardRead, t_ms: u64) -> bool {
        let Some(held) = &self.board.value else {
            return false;
        };
        let count =
            |b: &BoardRead, place| b.units.iter().filter(|u| u.spot.place() == place).count();
        let away = count(read, Place::Board) == 0
            && count(held, Place::Board) > 0
            && count(read, Place::Bench) <= count(held, Place::Bench);
        t_ms.saturating_sub(self.board.confirmed_ms) < OUT_OF_SIGHT_MS
            && (away || read.covered && read.units.len() < held.units.len())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::known::Visibility::{Hidden, Seen, Unreadable};
    use crate::pipelines::board::NotPlanning;
    use crate::testing::unit;

    /// A planning board of units on hexes with these stars.
    fn board(stars: &[u8]) -> BoardRead {
        let hexes = (0..).map(|column| Spot::Hex { row: 0, column });
        BoardRead {
            units: hexes.zip(stars).map(|(at, &star)| unit(at, star)).collect(),
            ..BoardRead::default()
        }
    }

    fn covered(stars: &[u8]) -> BoardRead {
        BoardRead {
            covered: true,
            ..board(stars)
        }
    }

    fn read(s: &mut GameState, board: BoardRead, t_ms: u64) -> bool {
        s.read_board(Some(board), Phase::Planning, t_ms)
    }

    /// How many units are known, and how the board looks now.
    fn known(s: &GameState) -> (usize, Visibility) {
        let units = s.board.value.as_ref().map_or(0, |b| b.units.len());
        (units, s.board.sight)
    }

    #[test]
    fn the_board_stands_until_the_next_planning_board() {
        let mut s = GameState::default();
        read(&mut s, board(&[1, 2]), 1);
        s.read_board(None, Phase::Unsure, 2);
        assert_eq!(known(&s), (2, Unreadable));
        s.read_board(None, Phase::Not(NotPlanning::PvpFight), 3);
        assert_eq!(known(&s), (2, Hidden));
        assert_eq!(s.board.confirmed_ms, 1);
        read(&mut s, board(&[1, 2, 3]), 4);
        assert_eq!(known(&s), (3, Seen));
        // The same units again, monsters in sight or not, are no change.
        let enemies = BoardRead {
            enemies: true,
            ..board(&[3, 2, 1])
        };
        read(&mut s, enemies, 5);
        assert_eq!((s.board.changed_ms, s.board.confirmed_ms), (4, 5));
    }

    #[test]
    fn a_unit_under_a_tooltip_is_not_gone() {
        let mut s = GameState::default();
        // Better than nothing at first.
        read(&mut s, covered(&[1]), 1);
        assert_eq!(known(&s), (1, Seen));
        read(&mut s, board(&[1, 1, 2]), 2);
        assert!(!read(&mut s, covered(&[1, 2]), 3));
        assert_eq!(known(&s), (3, Unreadable));
        // As many or more are in sight: a star-up, a new unit.
        read(&mut s, covered(&[1, 2, 2, 1]), 4);
        assert_eq!(known(&s), (4, Seen));
        // In the clear again, a unit missing is gone.
        read(&mut s, board(&[2, 2, 1]), 5);
        assert_eq!(known(&s), (3, Seen));
        // And nothing stays covered for a minute.
        read(&mut s, covered(&[2]), 5 + OUT_OF_SIGHT_MS);
        assert_eq!(known(&s), (1, Seen));
    }

    #[test]
    fn units_away_at_a_fight_are_not_gone() {
        let split = |fielded: &[u8], benched: &[u8]| {
            let mut read = board(fielded);
            let slots = (0..).map(Spot::Bench);
            let benched = slots.zip(benched).map(|(at, &star)| unit(at, star));
            read.units.extend(benched);
            read
        };
        let mut s = GameState::default();
        read(&mut s, split(&[2, 2], &[1, 1]), 1);
        assert!(!read(&mut s, split(&[], &[1, 1]), 2));
        assert_eq!(known(&s), (4, Unreadable));
        // Taken off the board, they are on the bench.
        read(&mut s, split(&[], &[2, 2, 1, 1]), 3);
        assert_eq!(known(&s), (4, Seen));
        // Sold, all of them: believed once no fight's start can explain it.
        read(&mut s, split(&[2, 2], &[1]), 4);
        read(&mut s, split(&[], &[1]), 4 + OUT_OF_SIGHT_MS);
        assert_eq!(known(&s), (1, Seen));
    }
}
