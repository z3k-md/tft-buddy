//! The board Snapshot copies ([`LastBoard`]): the player's as it was last seen this match. Its units
//! stand through a fight, so it's then the board the last planning phase ended on.

use buddy_match::{MatchState, Spot, Stage, TraitCount, Unit};

use crate::plan::Hex;
use crate::snapshot::BoardSeen;

/// A unit on the player's board, bench left out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FieldedUnit {
    /// A [`buddy_set::CatalogUnit`] or [`buddy_set::CatalogSummon`] id; `None` when it couldn't be told.
    pub unit_id: Option<String>,
    /// 1 to 3; `None` when it couldn't be told.
    pub star: Option<u8>,
    pub hex: Hex,
}

impl FieldedUnit {
    /// `None` on the bench. A match state counts hexes as the planner does: rows from the middle of
    /// the board, columns from the left.
    fn of(unit: &Unit) -> Option<FieldedUnit> {
        let Spot::Hex { row, column } = unit.spot else {
            return None;
        };
        Some(FieldedUnit {
            unit_id: unit.unit_id.clone(),
            star: unit.star,
            hex: Hex { row, col: column },
        })
    }
}

/// How long the units must have stood still for the board to be as the player left it, not one
/// caught mid-move: short, as units are put down up to the last moment before a fight.
const STOOD_MS: u64 = 500;
/// How long a board in sight must have stood still to be copied without waiting.
const SETTLED_MS: u64 = 1_000;
/// The same with a unit on it that couldn't be told yet: a new one takes a few looks.
const NAMED_MS: u64 = 2_000;
/// A board seen less than this ago is in sight.
pub(crate) const IN_SIGHT_MS: u64 = 1_000;

/// The player's board as it was last seen this match.
#[derive(Debug, Clone, Default)]
pub struct LastBoard {
    /// Empty until one is seen this match.
    newest: Seen,
    /// The one before it that stood still, for a newest that hasn't.
    stood: Seen,
    /// The [`MatchState::id`] whose round was last known.
    run: u64,
}

#[derive(Debug, Clone, Default)]
struct Seen {
    units: Vec<FieldedUnit>,
    /// The trait list beside them. Empty until one is seen once they've stood still: an earlier
    /// one may be of the board before.
    traits: Vec<TraitCount>,
    /// The round it's from, when known.
    round: Option<Stage>,
    /// Since when its units have stood still, Unix ms.
    since_ms: u64,
    /// When it was last seen so, Unix ms. With no units, no board seen up to then is taken.
    as_of_ms: u64,
}

impl Seen {
    /// How long it was seen standing still.
    fn stood_ms(&self) -> u64 {
        self.as_of_ms - self.since_ms
    }
}

/// The board to copy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToCopy {
    /// Empty when none has been seen this match.
    pub units: Vec<FieldedUnit>,
    /// The game's trait list for it; empty when none was seen.
    pub traits: Vec<TraitCount>,
    /// The round it's from.
    pub round: Option<Stage>,
    /// It's in sight and still changing: a moment later it may be another, or say more.
    pub changing: bool,
}

impl LastBoard {
    /// Takes the board there is now, when it was seen since the one kept. An empty one is passed
    /// over: there's nothing on it to copy. A source that started over in an earlier round is in
    /// another match, and the board kept is the last one's. Returns whether the count of units
    /// changed.
    pub fn see(&mut self, state: &MatchState) -> bool {
        let before = self.newest.units.len();
        let round = state.stage.map(|known| known.value);
        if state.id != self.run
            && let Some(round) = round
        {
            self.run = state.id;
            if self.newest.round.is_some_and(|was| round < was) {
                self.forget(self.newest.as_of_ms);
            }
        }
        if let Some(known) = &state.units
            && known.as_of_ms > self.newest.as_of_ms
        {
            let units: Vec<_> = known.value.iter().filter_map(FieldedUnit::of).collect();
            if !units.is_empty() {
                self.take(units, round, known.as_of_ms);
            }
        }
        if let Some(known) = &state.traits
            && known.as_of_ms >= self.newest.since_ms + STOOD_MS
            && known.as_of_ms <= self.newest.as_of_ms + IN_SIGHT_MS
        {
            self.newest.traits.clone_from(&known.value);
        }
        self.newest.units.len() != before
    }

    fn take(&mut self, units: Vec<FieldedUnit>, round: Option<Stage>, as_of_ms: u64) {
        let last = &mut self.newest;
        if as_of_ms - last.as_of_ms <= IN_SIGHT_MS && stand_still(&last.units, &units) {
            last.units = units;
            last.round = round;
            last.as_of_ms = as_of_ms;
            return;
        }
        let next = Seen {
            units,
            traits: Vec::new(),
            round,
            since_ms: as_of_ms,
            as_of_ms,
        };
        let last = std::mem::replace(last, next);
        if last.stood_ms() >= STOOD_MS {
            self.stood = last;
        }
    }

    /// The match it's from is over: it, and any board seen before `t_ms`, is not to be copied.
    /// Returns whether there was one.
    pub fn forget(&mut self, t_ms: u64) -> bool {
        let had = !self.newest.units.is_empty();
        self.newest = Seen {
            as_of_ms: self.newest.as_of_ms.max(t_ms),
            ..Seen::default()
        };
        self.stood = Seen::default();
        had
    }

    /// The board to copy at `now_ms`: the one in sight or, in a fight, the last that stood still.
    pub fn to_copy(&self, now_ms: u64) -> ToCopy {
        let newest = &self.newest;
        let in_sight = now_ms.saturating_sub(newest.as_of_ms) < IN_SIGHT_MS;
        let left_so = in_sight || newest.stood_ms() >= STOOD_MS || self.stood.units.is_empty();
        let board = if left_so { newest } else { &self.stood };
        let settled_ms = if board.units.iter().all(|u| u.unit_id.is_some()) {
            SETTLED_MS
        } else {
            NAMED_MS
        };
        ToCopy {
            units: board.units.clone(),
            traits: board.traits.clone(),
            round: board.round,
            changing: in_sight && !board.units.is_empty() && board.stood_ms() < settled_ms,
        }
    }

    pub fn seen(&self) -> BoardSeen {
        BoardSeen {
            units: self.newest.units.len(),
        }
    }
}

/// Whether the same units stand on the same hexes: one that couldn't be told before may be anyone.
fn stand_still(before: &[FieldedUnit], now: &[FieldedUnit]) -> bool {
    let was = |b: &FieldedUnit, n: &FieldedUnit| {
        b.hex == n.hex && (b.unit_id.is_none() || b.unit_id == n.unit_id)
    };
    before.len() == now.len() && now.iter().all(|n| before.iter().any(|b| was(b, n)))
}

#[cfg(test)]
mod tests {
    use buddy_match::Latest;

    use super::*;

    /// The match in `run` and `round`, with no board yet.
    fn bare(run: u64, round: Option<(u8, u8)>) -> MatchState {
        let stage = round.map(|(stage, round)| Latest {
            value: Stage { stage, round },
            as_of_ms: 0,
        });
        MatchState {
            id: run,
            stage,
            ..MatchState::default()
        }
    }

    /// The same with these units in a row, seen at `as_of_ms`.
    fn now(run: u64, round: (u8, u8), ids: &[&str], as_of_ms: u64) -> MatchState {
        let on = |(column, id): (u8, &&str)| Unit {
            unit_id: Some((*id).to_owned()),
            star: Some(1),
            spot: Spot::Hex { row: 0, column },
        };
        MatchState {
            units: Some(Latest {
                value: (0..).zip(ids).map(on).collect(),
                as_of_ms,
            }),
            ..bare(run, Some(round))
        }
    }

    /// What's copied at `now_ms`: the units' ids, the round, and whether it was still changing.
    fn copied(board: &LastBoard, now_ms: u64) -> (Vec<Option<String>>, String, bool) {
        let to = board.to_copy(now_ms);
        let ids = to.units.into_iter().map(|u| u.unit_id).collect();
        let round = to.round.map(|round| round.to_string());
        (ids, round.unwrap_or_default(), to.changing)
    }

    fn ids(ids: &[&str]) -> Vec<Option<String>> {
        ids.iter().map(|id| Some((*id).to_owned())).collect()
    }

    const JINX: &str = "DA_Jinx19";
    const LUX: &str = "DA_Lux19";

    #[test]
    fn the_last_board_stands_through_a_fight() {
        let mut board = LastBoard::default();
        assert!(!board.see(&MatchState::default()));
        assert!(board.see(&now(1, (3, 2), &[JINX], 1_000)));
        // The fight, and whatever its round reads as: the planning phase's board stands.
        assert!(!board.see(&now(1, (3, 3), &[JINX], 1_000)));
        assert_eq!(copied(&board, 9_000), (ids(&[JINX]), "3-2".into(), false));
        // The next planning phase, before the units are back.
        assert!(!board.see(&now(1, (3, 3), &[], 20_000)));
        assert_eq!(board.seen(), BoardSeen { units: 1 });
        assert!(board.see(&now(1, (3, 3), &[JINX, LUX], 20_100)));
        assert_eq!(copied(&board, 20_100).1, "3-3");
    }

    #[test]
    fn a_board_in_sight_is_changing_until_it_has_stood_still() {
        let mut board = LastBoard::default();
        for t in (1_000..=2_000).step_by(200) {
            board.see(&now(1, (3, 2), &[JINX], t));
            assert_eq!(board.to_copy(t).changing, t < 2_000, "{t}");
        }
        // One more is put down, and takes a few looks to name.
        let unnamed = |t| {
            let mut board = now(1, (3, 2), &[JINX, LUX], t);
            board.units.as_mut().unwrap().value[1].unit_id = None;
            board
        };
        for t in (2_200..=3_400).step_by(200) {
            board.see(&unnamed(t));
            assert!(board.to_copy(t).changing, "{t}");
        }
        // Naming it is no change to the board.
        board.see(&now(1, (3, 2), &[JINX, LUX], 3_600));
        let both = (ids(&[JINX, LUX]), "3-2".into(), false);
        assert_eq!(copied(&board, 3_600), both);
        // Another name for one is: units were swapped.
        board.see(&now(1, (3, 2), &[LUX, JINX], 3_800));
        assert!(board.to_copy(3_800).changing);
    }

    #[test]
    fn the_trait_list_is_the_one_seen_once_the_board_stood_still() {
        let mut board = LastBoard::default();
        let listed = |count| {
            vec![TraitCount {
                trait_id: "DA_Encore19".to_owned(),
                count,
                active: true,
            }]
        };
        let with = |count, as_of_ms, board| MatchState {
            traits: Some(Latest {
                value: listed(count),
                as_of_ms,
            }),
            ..board
        };
        let mut see = |ids: &[&str], n, t| {
            board.see(&with(n, t, now(1, (3, 2), ids, t)));
            board.to_copy(t).traits
        };
        // The list may still be the last board's.
        assert_eq!(see(&[JINX, LUX], 2, 1_000), []);
        assert_eq!(see(&[JINX, LUX], 2, 1_400), []);
        assert_eq!(see(&[JINX, LUX], 1, 1_600), listed(1));
        assert_eq!(see(&[JINX], 1, 1_800), [], "of the board before");
        assert_eq!(see(&[JINX], 3, 2_400), listed(3));
        // In the fight, the board's own stays.
        board.see(&with(5, 9_000, now(1, (3, 3), &[JINX], 2_400)));
        assert_eq!(board.to_copy(9_000).traits, listed(3));
    }

    #[test]
    fn one_nobody_can_name_isnt_waited_for_forever() {
        let mut board = LastBoard::default();
        for t in (1_000..=3_000).step_by(200) {
            let mut seen = now(1, (3, 2), &[JINX], t);
            seen.units.as_mut().unwrap().value[0].unit_id = None;
            board.see(&seen);
        }
        assert_eq!(copied(&board, 3_000), (vec![None], "3-2".into(), false));
    }

    #[test]
    fn a_fight_copies_the_last_board_that_stood_still() {
        let mut board = LastBoard::default();
        for t in (1_000..=3_000).step_by(200) {
            board.see(&now(1, (3, 2), &[JINX, LUX], t));
        }
        // Caught as the units leave for the fight.
        board.see(&now(1, (3, 2), &[JINX], 3_200));
        assert_eq!(copied(&board, 3_300), (ids(&[JINX]), "3-2".into(), true));
        let stood = (ids(&[JINX, LUX]), "3-2".into(), false);
        assert_eq!(copied(&board, 9_000), stood);
        // One put down in the last second is on it.
        for t in (20_000..=20_600).step_by(200) {
            board.see(&now(1, (3, 3), &[LUX], t));
        }
        assert_eq!(copied(&board, 29_000), (ids(&[LUX]), "3-3".into(), false));
        // Nothing carries over from a board of the round before, however alike.
        board.see(&now(1, (3, 5), &[LUX], 40_000));
        assert!(board.to_copy(40_000).changing);
    }

    #[test]
    fn a_source_that_starts_over_mid_match_keeps_the_board_and_a_new_match_drops_it() {
        let mut board = LastBoard::default();
        board.see(&now(1, (4, 2), &[JINX], 1_000));
        // The game was minimized in the fight: nothing is known at first, then the same round.
        assert!(!board.see(&bare(2, None)));
        assert!(!board.see(&bare(2, Some((4, 2)))));
        assert_eq!(copied(&board, 9_000).0, ids(&[JINX]));
        assert!(!board.see(&bare(3, None)));
        assert!(board.see(&bare(3, Some((1, 1)))));
        assert_eq!(copied(&board, 1_100), (vec![], String::new(), false));
    }

    /// The shop can say a new match began before the source does, whose board is then the last
    /// match's.
    #[test]
    fn a_board_forgotten_isnt_taken_again() {
        let mut board = LastBoard::default();
        board.see(&now(1, (6, 1), &[JINX], 1_000));
        assert!(board.forget(5_000));
        assert!(!board.forget(5_000));
        assert!(!board.see(&now(1, (6, 1), &[JINX], 1_000)));
        assert!(board.see(&now(2, (1, 2), &[LUX], 6_000)));
    }

    #[test]
    fn a_unit_on_the_bench_isnt_copied() {
        let mut state = now(1, (3, 2), &[JINX, LUX], 1_000);
        let units = &mut state.units.as_mut().unwrap().value;
        units[0].spot = Spot::Bench(0);
        units[1].spot = Spot::Hex { row: 3, column: 6 };
        let mut board = LastBoard::default();
        assert!(board.see(&state));
        let lux = FieldedUnit {
            unit_id: Some(LUX.to_owned()),
            star: Some(1),
            hex: Hex { row: 3, col: 6 },
        };
        assert_eq!(board.to_copy(1_000).units, [lux]);
    }
}
