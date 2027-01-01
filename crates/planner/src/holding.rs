//! The champions the player has, on the board or the bench ([`Holding`]).
//!
//! The board is seen only while planning, and now and then a unit loses its name or is missed while
//! it's dragged, so a champion isn't gone the moment a board lacks it:
//!
//! - with every unit named, it's gone once boards have lacked it for [`GONE_MS`] (sold);
//! - with some unit unnamed, that unit may be it, so it stays for up to [`UNSURE_MS`].
//!
//! Each star level of a champion is followed by itself, so with the 2★ sold a 1★ takes over. Only time
//! with a board in sight counts: a fight or a look at another board neither keeps nor loses anyone.

use std::collections::BTreeMap;

use buddy_match::{MatchState, Unit};
use buddy_set::Catalog;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// How long boards with every unit named must lack a champion: a drag takes its unit off the board.
const GONE_MS: u64 = 3_000;
/// The same for boards with a unit that has no name. Long, but no unit that never gets a name may
/// keep a sold champion for the match.
const UNSURE_MS: u64 = 30_000;
/// The same for one to be left out of a snapshot: whoever was sold isn't to be played.
const SOLD_MS: u64 = 1_000;
/// The most one gap between boards counts for: a longer one had the board out of sight.
const MAX_GAP_MS: u64 = 1_000;
/// A board seen less recently than this says nothing of what the player has now.
const IN_SIGHT_MS: u64 = 1_000;

/// The champions the player has, followed from board to board.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Holding {
    /// By unit id and star level, how long boards in sight have lacked it, ms.
    lacked_ms: BTreeMap<(String, u8), u64>,
    /// When the last board was seen, Unix ms.
    board_ms: Option<u64>,
}

/// A champion the player has.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct HeldChampion {
    pub unit_id: String,
    /// The best copy's, 1 to 3.
    pub star: u8,
}

impl Holding {
    /// Takes the player's units, board and bench, if they're in sight at `now_ms`.
    pub fn see(&mut self, state: &MatchState, now_ms: u64) {
        if let Some(known) = &state.units
            && let Some(units) = known.since(now_ms.saturating_sub(IN_SIGHT_MS))
        {
            self.board(units, known.as_of_ms);
        }
    }

    /// The same board seen again counts too: that is how time passes.
    pub(crate) fn board(&mut self, units: &[Unit], t_ms: u64) {
        let last = self.board_ms.replace(t_ms).unwrap_or(t_ms);
        let gap = t_ms.saturating_sub(last).min(MAX_GAP_MS);

        let seen = units.iter().filter_map(|unit| {
            let id = unit.unit_id.clone()?;
            // A star that couldn't be read is the one it was.
            let star = unit.star.or_else(|| self.star(&id)).unwrap_or(1);
            Some(((id, star), 0))
        });
        let seen: Vec<_> = seen.collect();

        let all_named = units.iter().all(|unit| unit.unit_id.is_some());
        let limit = if all_named { GONE_MS } else { UNSURE_MS };
        self.lacked_ms.retain(|_, lacked_ms| {
            *lacked_ms += gap;
            *lacked_ms < limit
        });
        self.lacked_ms.extend(seen);
    }

    /// The best star the player has this champion at; `None` when they don't have it.
    pub fn star(&self, unit_id: &str) -> Option<u8> {
        let stars = self.lacked_ms.keys().filter(|(id, _)| id == unit_id);
        stars.map(|(_, star)| *star).max()
    }

    /// Every champion of the catalog's the player has now, by id.
    pub fn champions(&self, catalog: &Catalog) -> Vec<HeldChampion> {
        let held = self.lacked_ms.iter();
        let now = held.filter(|((id, _), ms)| **ms < SOLD_MS && catalog.unit(id).is_some());
        // By star under each id, so the best is the last.
        let best: BTreeMap<&String, u8> = now.map(|((id, star), _)| (id, *star)).collect();
        let held = best.into_iter().map(|(id, star)| HeldChampion {
            unit_id: id.clone(),
            star,
        });
        held.collect()
    }

    /// A new match: the player has no one.
    pub fn clear(&mut self) {
        *self = Self::default();
    }
}

#[cfg(test)]
mod tests {
    use buddy_match::{Latest, Spot};

    use super::*;

    const JINX: &str = "DA_Jinx19";
    const LUX: &str = "DA_Lux19";

    fn unit(unit_id: &str, star: u8) -> Unit {
        Unit {
            unit_id: Some(unit_id.to_owned()),
            star: Some(star),
            spot: Spot::Bench(0),
        }
    }

    const UNNAMED: Unit = Unit {
        unit_id: None,
        star: Some(2),
        spot: Spot::Bench(0),
    };

    /// Shows the same board every 200 ms for `ms` after `from`, and returns when that ended.
    fn watch(holding: &mut Holding, units: &[Unit], from: u64, ms: u64) -> u64 {
        for t in (from + 200..=from + ms).step_by(200) {
            holding.board(units, t);
        }
        from + ms
    }

    #[test]
    fn the_best_copy_counts() {
        let mut holding = Holding::default();
        holding.board(&[unit(JINX, 1), unit(JINX, 2), unit(JINX, 1)], 0);
        assert_eq!(holding.star(JINX), Some(2));
        assert_eq!(holding.star(LUX), None);
        // Starred up: at once.
        holding.board(&[unit(JINX, 3)], 200);
        assert_eq!(holding.star(JINX), Some(3));
    }

    #[test]
    fn a_dragged_unit_stays_and_a_sold_one_goes() {
        let mut holding = Holding::default();
        holding.board(&[unit(JINX, 2), unit(LUX, 1)], 0);
        let t = watch(&mut holding, &[unit(LUX, 1)], 0, GONE_MS - 200);
        assert_eq!(holding.star(JINX), Some(2), "it may be in the air");
        // Put down again: the next drag has all its time.
        holding.board(&[unit(JINX, 2), unit(LUX, 1)], t);
        let t = watch(&mut holding, &[unit(LUX, 1)], t, GONE_MS - 200);
        assert_eq!(holding.star(JINX), Some(2));
        watch(&mut holding, &[unit(LUX, 1)], t, 200);
        assert_eq!(holding.star(JINX), None, "sold");
        assert_eq!(holding.star(LUX), Some(1));
    }

    #[test]
    fn a_unit_without_a_name_may_be_the_one_missing_but_not_for_ever() {
        let mut holding = Holding::default();
        holding.board(&[unit(JINX, 2)], 0);
        let t = watch(&mut holding, &[UNNAMED], 0, UNSURE_MS - 200);
        assert_eq!(holding.star(JINX), Some(2));
        watch(&mut holding, &[UNNAMED], t, 200);
        assert_eq!(holding.star(JINX), None);
    }

    #[test]
    fn a_lower_copy_takes_over_once_the_best_is_gone() {
        let mut holding = Holding::default();
        holding.board(&[unit(JINX, 2), unit(JINX, 1)], 0);
        let t = watch(&mut holding, &[unit(JINX, 1)], 0, GONE_MS - 200);
        assert_eq!(holding.star(JINX), Some(2));
        watch(&mut holding, &[unit(JINX, 1)], t, 200);
        assert_eq!(holding.star(JINX), Some(1));
    }

    #[test]
    fn a_fight_takes_no_one_away() {
        let mut holding = Holding::default();
        holding.board(&[unit(JINX, 2)], 0);
        // A minute with no board, then one that lacks her for a moment.
        holding.board(&[], 60_000);
        assert_eq!(holding.star(JINX), Some(2));
    }

    #[test]
    fn an_unread_star_is_the_one_it_was() {
        let unread = Unit {
            star: None,
            ..unit(JINX, 1)
        };
        let mut holding = Holding::default();
        holding.board(std::slice::from_ref(&unread), 0);
        assert_eq!(holding.star(JINX), Some(1));
        holding.board(&[unit(JINX, 2)], 200);
        holding.board(&[unread], 400);
        assert_eq!(holding.star(JINX), Some(2));
        holding.clear();
        assert_eq!(holding, Holding::default());
    }

    #[test]
    fn a_snapshot_tells_the_champions_of_the_set_the_player_has() {
        let catalog = Catalog::bundled();
        let mut holding = Holding::default();
        holding.board(
            &[unit(LUX, 1), unit(JINX, 1), unit("Dummy", 1), unit(JINX, 2)],
            0,
        );
        let mut held = holding.champions(&catalog);
        held.sort_by(|a, b| a.unit_id.cmp(&b.unit_id));
        let held: Vec<_> = held.iter().map(|h| (h.unit_id.as_str(), h.star)).collect();
        assert_eq!(held, [(JINX, 2), (LUX, 1)]);

        // Sold: the strip gives a drag longer to end.
        let t = watch(&mut holding, &[unit(LUX, 1)], 0, SOLD_MS);
        assert_eq!(holding.star(JINX), Some(2));
        let held = holding.champions(&catalog);
        assert_eq!((held.len(), held[0].unit_id.as_str()), (1, LUX), "{t}");
    }

    #[test]
    fn with_the_best_copy_sold_a_snapshot_tells_of_the_one_left() {
        let catalog = Catalog::bundled();
        let mut holding = Holding::default();
        holding.board(&[unit(JINX, 2), unit(JINX, 1)], 0);
        watch(&mut holding, &[unit(JINX, 1)], 0, SOLD_MS);
        let left = HeldChampion {
            unit_id: JINX.into(),
            star: 1,
        };
        assert_eq!(holding.champions(&catalog), [left]);
    }

    #[test]
    fn a_board_out_of_sight_says_nothing() {
        let units = |id, as_of_ms| MatchState {
            units: Some(Latest {
                value: vec![unit(id, 1)],
                as_of_ms,
            }),
            ..MatchState::default()
        };
        let mut holding = Holding::default();
        holding.see(&units(JINX, 1_000), 1_000 + IN_SIGHT_MS);
        holding.see(&units(LUX, 1_000), 1_001 + IN_SIGHT_MS);
        assert_eq!((holding.star(JINX), holding.star(LUX)), (Some(1), None));
    }
}
