//! Snapshot: the board the player has in the game, taking over the active plan
//! ([`crate::PlanStore::snapshot`]). It works from the last board seen this match, so in a fight
//! it copies the board the last planning phase ended on.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::catalog::Catalog;
use crate::plan::{Hex, PlanState};

/// A unit on the player's board, bench left out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FieldedUnit {
    /// A [`crate::CatalogUnit`] or [`crate::CatalogSummon`] id; `None` when it couldn't be told.
    pub unit_id: Option<String>,
    /// 1 to 3; `None` when it couldn't be told.
    pub star: Option<u8>,
    pub hex: Hex,
}

/// A trait's count in the game's list, by its id: its champions, or their stars for K/DA, and its
/// emblems.
pub type Listed = (String, u8);

/// What a source of the match says of the player's board now.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BoardNow {
    /// Another number once the source started over: at a new match, or in the middle of one when it
    /// lost the game for a moment.
    pub run: u64,
    /// The stage and round on, (3, 2) for "3-2".
    pub round: Option<(u8, u8)>,
    /// The units fielded, and when they were last seen so, Unix ms.
    pub units: Option<(Vec<FieldedUnit>, u64)>,
    /// The game's trait list, and when it was last seen so, Unix ms.
    pub traits: Option<(Vec<Listed>, u64)>,
}

/// How long the units must have stood still for the board to be as the player left it, not one
/// caught mid-move: short, as units are put down up to the last moment before a fight.
const STOOD_MS: u64 = 500;
/// How long a board in sight must have stood still to be copied without waiting.
const SETTLED_MS: u64 = 1_000;
/// The same with a unit on it that couldn't be told yet: a new one takes a few looks.
const NAMED_MS: u64 = 2_000;
/// A board seen less than this ago is in sight.
const IN_SIGHT_MS: u64 = 1_000;

/// The player's board as it was last seen this match. The source's units stand through a fight, so
/// this is then the board the last planning phase ended on.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LastBoard {
    /// Empty until one is seen this match.
    newest: Seen,
    /// The one before it that stood still, for a newest that hasn't.
    stood: Seen,
    /// The source's run whose round was last known.
    run: u64,
    /// When the newest was seen, or the last one forgotten, Unix ms.
    as_of_ms: u64,
    /// Since when its units have stood still, Unix ms.
    since_ms: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Seen {
    units: Vec<FieldedUnit>,
    /// The trait list beside them. Empty until one is seen once they've stood still: an earlier
    /// one may be of the board before.
    traits: Vec<Listed>,
    /// The round it's from, when known.
    round: Option<(u8, u8)>,
}

/// The board to copy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToCopy {
    /// Empty when none has been seen this match.
    pub units: Vec<FieldedUnit>,
    /// The game's trait list for it; empty when none was seen.
    pub traits: Vec<Listed>,
    /// The round it's from as the game writes it, "3-2".
    pub round: Option<String>,
    /// It's in sight and still changing: a moment later it may be another, or say more.
    pub changing: bool,
}

impl LastBoard {
    /// Takes the board there is now, when it was seen since the one kept. An empty one is passed
    /// over: there's nothing on it to copy. A source that started over in an earlier round is in
    /// another match, and the board kept is the last one's. Returns whether the count of units
    /// changed.
    pub fn see(&mut self, now: BoardNow) -> bool {
        let before = self.newest.units.len();
        if now.run != self.run
            && let Some(round) = now.round
        {
            self.run = now.run;
            if self.newest.round.is_some_and(|was| round < was) {
                self.forget(self.as_of_ms);
            }
        }
        if let Some((units, as_of_ms)) = now.units
            && as_of_ms > self.as_of_ms
            && !units.is_empty()
        {
            let stands =
                as_of_ms - self.as_of_ms <= IN_SIGHT_MS && stand_still(&self.newest.units, &units);
            let round = now.round;
            let next = Seen {
                units,
                round,
                traits: Vec::new(),
            };
            let was = std::mem::replace(&mut self.newest, next);
            if stands {
                self.newest.traits = was.traits;
            } else {
                if self.stood_ms() >= STOOD_MS {
                    self.stood = was;
                }
                self.since_ms = as_of_ms;
            }
            self.as_of_ms = as_of_ms;
        }
        if let Some((traits, as_of_ms)) = now.traits
            && as_of_ms >= self.since_ms + STOOD_MS
            && as_of_ms <= self.as_of_ms + IN_SIGHT_MS
        {
            self.newest.traits = traits;
        }
        self.newest.units.len() != before
    }

    /// The match it's from is over: it, and any board seen before `t_ms`, is not to be copied.
    /// Returns whether there was one.
    pub fn forget(&mut self, t_ms: u64) -> bool {
        let had = !self.newest.units.is_empty();
        *self = Self {
            run: self.run,
            as_of_ms: self.as_of_ms.max(t_ms),
            ..Self::default()
        };
        had
    }

    /// The board to copy at `now_ms`: the one in sight or, in a fight, the last that stood still.
    pub fn to_copy(&self, now_ms: u64) -> ToCopy {
        let in_sight = now_ms.saturating_sub(self.as_of_ms) < IN_SIGHT_MS;
        let left_so = in_sight || self.stood_ms() >= STOOD_MS || self.stood.units.is_empty();
        let board = if left_so { &self.newest } else { &self.stood };
        let settled_ms = if board.units.iter().all(|u| u.unit_id.is_some()) {
            SETTLED_MS
        } else {
            NAMED_MS
        };
        ToCopy {
            units: board.units.clone(),
            traits: board.traits.clone(),
            round: board.round.map(|(stage, round)| format!("{stage}-{round}")),
            changing: in_sight && !board.units.is_empty() && self.stood_ms() < settled_ms,
        }
    }

    pub fn seen(&self) -> BoardSeen {
        BoardSeen {
            units: self.newest.units.len(),
        }
    }

    /// How long the newest was seen standing still.
    fn stood_ms(&self) -> u64 {
        self.as_of_ms - self.since_ms
    }
}

/// Whether the same units stand on the same hexes: one that couldn't be told before may be anyone.
fn stand_still(before: &[FieldedUnit], now: &[FieldedUnit]) -> bool {
    let was = |b: &FieldedUnit, n: &FieldedUnit| {
        b.hex == n.hex && (b.unit_id.is_none() || b.unit_id == n.unit_id)
    };
    before.len() == now.len() && now.iter().all(|n| before.iter().any(|b| was(b, n)))
}

/// The trait that counts its champions' stars, not the champions.
pub const STAR_COUNTED: &str = "DA_KDA19";
/// The rows the game's trait list shows: with more traits than that, some aren't on it.
const LISTED_AT_MOST: usize = 9;

/// The emblems on the player's board, one trait id for each: what the game counts of a trait past
/// the champions with it. `None` when that can't be told: a unit has no name, or the list doesn't
/// fit them, as one of another moment would make emblems of whoever left.
pub fn emblems(catalog: &Catalog, units: &[FieldedUnit], listed: &[Listed]) -> Option<Vec<String>> {
    let mut stars: BTreeMap<&str, Option<u8>> = BTreeMap::new();
    for u in units {
        let id = u.unit_id.as_deref()?;
        let best = stars.entry(id).or_default();
        *best = u.star.max(*best);
    }
    let mut own: BTreeMap<&str, u8> = BTreeMap::new();
    let mut unsure = false;
    for (id, star) in stars {
        for t in catalog.unit(id).map_or(&[][..], |u| &u.traits) {
            let counted = t == STAR_COUNTED;
            unsure |= counted && star.is_none();
            *own.entry(t).or_default() += if counted { star.unwrap_or(1) } else { 1 };
        }
    }
    let on_list = |id: &str| listed.iter().find(|(t, _)| t == id).map(|&(_, n)| n);
    let fits = own.iter().all(|(id, &n)| match on_list(id) {
        Some(listed) => listed >= n,
        None => listed.len() >= LISTED_AT_MOST || !catalog.has_emblem(id),
    });
    if listed.is_empty() || !fits {
        return None;
    }
    let spare = |(id, n): &Listed| {
        let more = n - own.get(id.as_str()).copied().unwrap_or(0);
        let told = catalog.has_emblem(id) && !(unsure && id == STAR_COUNTED);
        std::iter::repeat_n(id.clone(), if told { more.into() } else { 0 })
    };
    Some(listed.iter().flat_map(spare).collect())
}

/// What [`crate::PlanStore::snapshot`] made of a board's units.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Copied {
    /// Champions put in the plan.
    pub added: usize,
    /// Units left out because they couldn't be told.
    pub unread: usize,
    /// Copies left out past [`crate::MAX_COPIES`].
    pub extra: usize,
}

/// The board Snapshot would copy: `planner_board`, and the `planner://board` event.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BoardSeen {
    /// Units on it, summons and ones that couldn't be told included; 0 when no board has been
    /// seen this match.
    pub units: usize,
}

/// What `planner_snapshot` returns.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SnapshotOutcome {
    /// The state after it; the same as the `planner://state` event it also sends.
    pub state: PlanState,
    /// Champions put in the plan: at least one.
    pub added: usize,
    /// Units on the board left out of the plan because they couldn't be told.
    pub unread: usize,
    /// Copies left out past [`crate::MAX_COPIES`].
    pub extra: usize,
    /// The round the board is from ("3-2"), when known.
    pub round: Option<String>,
    /// The board was still changing when it was copied.
    pub changing: bool,
    /// The emblems on the board could be told: the plan has them.
    pub emblems_read: bool,
    /// Every champion the player has, on the board or the bench, by id.
    pub held: Vec<HeldChampion>,
}

/// A champion the player has.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HeldChampion {
    pub unit_id: String,
    /// The best copy's, 1 to 3.
    pub star: u8,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn units(ids: &[&str]) -> Vec<FieldedUnit> {
        let on = |(col, id): (u8, &&str)| FieldedUnit {
            unit_id: Some((*id).to_owned()),
            star: Some(1),
            hex: Hex { row: 0, col },
        };
        (0..).zip(ids).map(on).collect()
    }

    fn now(run: u64, round: (u8, u8), ids: &[&str], as_of_ms: u64) -> BoardNow {
        BoardNow {
            run,
            round: Some(round),
            units: Some((units(ids), as_of_ms)),
            traits: None,
        }
    }

    /// What's copied at `now_ms`: the units' ids, the round, and whether it was still changing.
    fn copied(board: &LastBoard, now_ms: u64) -> (Vec<Option<String>>, String, bool) {
        let to = board.to_copy(now_ms);
        let ids = to.units.into_iter().map(|u| u.unit_id).collect();
        (ids, to.round.unwrap_or_default(), to.changing)
    }

    fn ids(ids: &[&str]) -> Vec<Option<String>> {
        ids.iter().map(|id| Some((*id).to_owned())).collect()
    }

    const JINX: &str = "DA_Jinx19";
    const LUX: &str = "DA_Lux19";

    #[test]
    fn the_last_board_stands_through_a_fight() {
        let mut board = LastBoard::default();
        assert!(!board.see(BoardNow::default()));
        assert!(board.see(now(1, (3, 2), &[JINX], 1_000)));
        // The fight, and whatever its round reads as: the planning phase's board stands.
        assert!(!board.see(now(1, (3, 3), &[JINX], 1_000)));
        assert_eq!(copied(&board, 9_000), (ids(&[JINX]), "3-2".into(), false));
        // The next planning phase, before the units are back.
        assert!(!board.see(now(1, (3, 3), &[], 20_000)));
        assert_eq!(board.seen(), BoardSeen { units: 1 });
        assert!(board.see(now(1, (3, 3), &[JINX, LUX], 20_100)));
        assert_eq!(board.to_copy(20_100).round.as_deref(), Some("3-3"));
    }

    #[test]
    fn a_board_in_sight_is_changing_until_it_has_stood_still() {
        let mut board = LastBoard::default();
        for t in (1_000..=2_000).step_by(200) {
            board.see(now(1, (3, 2), &[JINX], t));
            assert_eq!(board.to_copy(t).changing, t < 2_000, "{t}");
        }
        // One more is put down, and takes a few looks to name.
        let unnamed = |t| {
            let mut board = now(1, (3, 2), &[JINX, LUX], t);
            board.units.as_mut().unwrap().0[1].unit_id = None;
            board
        };
        for t in (2_200..=3_400).step_by(200) {
            board.see(unnamed(t));
            assert!(board.to_copy(t).changing, "{t}");
        }
        // Naming it is no change to the board.
        board.see(now(1, (3, 2), &[JINX, LUX], 3_600));
        let both = (ids(&[JINX, LUX]), "3-2".into(), false);
        assert_eq!(copied(&board, 3_600), both);
        // Another name for one is: units were swapped.
        board.see(now(1, (3, 2), &[LUX, JINX], 3_800));
        assert!(board.to_copy(3_800).changing);
    }

    #[test]
    fn the_trait_list_is_the_one_seen_once_the_board_stood_still() {
        let mut board = LastBoard::default();
        let listed = |n| vec![("DA_Encore19".to_owned(), n)];
        let mut see = |ids: &[&str], n, t| {
            let traits = Some((listed(n), t));
            board.see(BoardNow {
                traits,
                ..now(1, (3, 2), ids, t)
            });
            board.to_copy(t).traits
        };
        // The list may still be the last board's.
        assert_eq!(see(&[JINX, LUX], 2, 1_000), []);
        assert_eq!(see(&[JINX, LUX], 2, 1_400), []);
        assert_eq!(see(&[JINX, LUX], 1, 1_600), listed(1));
        assert_eq!(see(&[JINX], 1, 1_800), [], "of the board before");
        assert_eq!(see(&[JINX], 3, 2_400), listed(3));
        // In the fight, the board's own stays.
        let late = BoardNow {
            traits: Some((listed(5), 9_000)),
            ..now(1, (3, 3), &[JINX], 2_400)
        };
        board.see(late);
        assert_eq!(board.to_copy(9_000).traits, listed(3));
    }

    #[test]
    fn emblems_are_what_the_list_counts_past_the_champions() {
        let catalog = Catalog::from_setpack(&Catalog::bundled_pack());
        let of = |id: &str| catalog.unit(id).unwrap().traits.clone();
        let mut fielded = units(&[JINX, LUX, LUX]);
        // The game's list for one of each, a copy counting for nothing.
        let mut listed: Vec<Listed> = Vec::new();
        for t in of(JINX).into_iter().chain(of(LUX)) {
            match listed.iter_mut().find(|(id, _)| *id == t) {
                Some((_, n)) => *n += 1,
                None => listed.push((t, 1)),
            }
        }
        let find = |fielded: &[FieldedUnit], listed: &[Listed]| emblems(&catalog, fielded, listed);
        assert_eq!(find(&fielded, &listed), Some(vec![]));

        // Two on others, and a trait no emblem gives.
        let other = catalog.traits.iter().find(|t| {
            catalog.has_emblem(&t.id) && t.id != STAR_COUNTED && listed.iter().all(|l| l.0 != t.id)
        });
        let other = other.unwrap().id.clone();
        let mut with = listed.clone();
        with.push((other.clone(), 2));
        with.push(("DA_Collab19".into(), 1));
        assert_eq!(find(&fielded, &with), Some(vec![other.clone(), other]));

        // K/DA counts stars, and says nothing of emblems while one isn't known.
        let ahri = "DA_19_Ahri";
        let mut kda: Vec<Listed> = of(ahri).into_iter().map(|t| (t, 1)).collect();
        kda.iter_mut().find(|l| l.0 == STAR_COUNTED).unwrap().1 = 3;
        let mut two_star = units(&[ahri]);
        two_star[0].star = Some(2);
        assert_eq!(find(&two_star, &kda), Some(vec![STAR_COUNTED.into()]));
        two_star[0].star = None;
        assert_eq!(find(&two_star, &kda), Some(vec![]));

        // A list of another board, one that lacks a trait, and a unit without a name.
        assert_eq!(find(&fielded, &with[1..]), None);
        with[0].1 = 0;
        assert_eq!(find(&fielded, &with), None);
        with[0].1 = 1;
        assert_eq!(find(&fielded, &[]), None);
        fielded[2].unit_id = None;
        assert_eq!(find(&fielded, &with), None);
    }

    #[test]
    fn one_nobody_can_name_isnt_waited_for_forever() {
        let mut board = LastBoard::default();
        for t in (1_000..=3_000).step_by(200) {
            let mut seen = now(1, (3, 2), &[JINX], t);
            seen.units.as_mut().unwrap().0[0].unit_id = None;
            board.see(seen);
        }
        assert_eq!(copied(&board, 3_000), (vec![None], "3-2".into(), false));
    }

    #[test]
    fn a_fight_copies_the_last_board_that_stood_still() {
        let mut board = LastBoard::default();
        for t in (1_000..=3_000).step_by(200) {
            board.see(now(1, (3, 2), &[JINX, LUX], t));
        }
        // Caught as the units leave for the fight.
        board.see(now(1, (3, 2), &[JINX], 3_200));
        assert_eq!(copied(&board, 3_300), (ids(&[JINX]), "3-2".into(), true));
        let stood = (ids(&[JINX, LUX]), "3-2".into(), false);
        assert_eq!(copied(&board, 9_000), stood);
        // One put down in the last second is on it.
        for t in (20_000..=20_600).step_by(200) {
            board.see(now(1, (3, 3), &[LUX], t));
        }
        assert_eq!(copied(&board, 29_000), (ids(&[LUX]), "3-3".into(), false));
        // Nothing carries over from a board of the round before, however alike.
        board.see(now(1, (3, 5), &[LUX], 40_000));
        assert!(board.to_copy(40_000).changing);
    }

    #[test]
    fn a_source_that_starts_over_mid_match_keeps_the_board_and_a_new_match_drops_it() {
        let mut board = LastBoard::default();
        board.see(now(1, (4, 2), &[JINX], 1_000));
        let bare = |run, round| BoardNow {
            run,
            round,
            units: None,
            traits: None,
        };
        // The game was minimized in the fight: nothing is known at first, then the same round.
        assert!(!board.see(bare(2, None)));
        assert!(!board.see(bare(2, Some((4, 2)))));
        assert_eq!(board.to_copy(9_000).units, units(&[JINX]));
        assert!(!board.see(bare(3, None)));
        assert!(board.see(bare(3, Some((1, 1)))));
        assert_eq!(
            board,
            LastBoard {
                run: 3,
                as_of_ms: 1_000,
                ..LastBoard::default()
            }
        );
        assert_eq!(copied(&board, 1_100), (vec![], String::new(), false));
    }

    /// The shop can say a new match began before the source does, whose board is then the last
    /// match's.
    #[test]
    fn a_board_forgotten_isnt_taken_again() {
        let mut board = LastBoard::default();
        board.see(now(1, (6, 1), &[JINX], 1_000));
        assert!(board.forget(5_000));
        assert!(!board.forget(5_000));
        assert!(!board.see(now(1, (6, 1), &[JINX], 1_000)));
        assert!(board.see(now(2, (1, 2), &[LUX], 6_000)));
    }
}
