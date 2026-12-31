//! The plan strip: each lit plan ([`crate::tabs`]) as a checklist over the game, saying which of its
//! champions the player has on the board or the bench, at which star, and which are ticked off.
//!
//! [`Holding`] keeps what the player has from the board reader's units, and [`PlanStrip::of`] lays
//! the lit plans beside it, a row each. The reader shows the board only while planning, and now and then loses the
//! name of a unit or misses one that's being dragged, so a champion isn't missing the moment a
//! read lacks it:
//!
//! - with every unit named, it's gone once boards have lacked it for [`GONE_MS`] (sold);
//! - with some unit unnamed, that unit may be it, so it stays for up to [`UNSURE_MS`].
//!
//! The same goes for a star level that drops (the 2★ sold, a 1★ kept). Only time with a board in
//! sight counts: a fight or a look at another board neither keeps nor loses anyone.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::catalog::Catalog;
use crate::plan::Plan;
use crate::snapshot::HeldChampion;
use crate::tabs::FlagColor;

/// How long boards with every unit named must lack a champion: a drag takes its unit off the board.
pub const GONE_MS: u64 = 3_000;
/// The same for boards with a unit that has no name. Long, but no unit that never gets a name may
/// keep a sold champion on the strip for the match.
pub const UNSURE_MS: u64 = 30_000;
/// The same for one to be left out of a snapshot: whoever was sold isn't to be played.
const SOLD_MS: u64 = 1_000;
/// The most one gap between boards counts for: a longer one had the board out of sight.
const MAX_GAP_MS: u64 = 1_000;

/// One of the player's units as the board reader has it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HeldUnit<'a> {
    /// `None` when it isn't known which champion it is.
    pub unit_id: Option<&'a str>,
    /// 1 to 3; `None` when it couldn't be read.
    pub star: Option<u8>,
}

/// The champions the player has, by unit id, followed from board to board.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Holding {
    held: BTreeMap<String, Held>,
    /// When the last board was seen, Unix ms.
    board_ms: Option<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Held {
    /// The best copy's.
    star: u8,
    /// How long boards in sight have lacked it at this star, ms.
    lacked_ms: u64,
}

impl Holding {
    /// Takes the player's units, board and bench, as seen at `t_ms`. The same board seen again
    /// counts too: that is how time passes.
    pub fn board<'a>(&mut self, units: impl IntoIterator<Item = HeldUnit<'a>>, t_ms: u64) {
        let gap = self
            .board_ms
            .map_or(0, |last| t_ms.saturating_sub(last))
            .min(MAX_GAP_MS);
        self.board_ms = Some(t_ms);

        let mut all_named = true;
        let mut seen: BTreeMap<&str, u8> = BTreeMap::new();
        for unit in units {
            let Some(id) = unit.unit_id else {
                all_named = false;
                continue;
            };
            // A star that couldn't be read is the one it was.
            let star = unit
                .star
                .or_else(|| self.held.get(id).map(|h| h.star))
                .unwrap_or(1);
            let best = seen.entry(id).or_insert(star);
            *best = star.max(*best);
        }

        let limit = if all_named { GONE_MS } else { UNSURE_MS };
        self.held.retain(|id, held| {
            let now = seen.remove(id.as_str());
            if now.is_some_and(|star| star >= held.star) {
                held.lacked_ms = 0;
            } else {
                held.lacked_ms += gap;
                if held.lacked_ms < limit {
                    return true;
                }
                held.lacked_ms = 0;
            }
            match now {
                Some(star) => held.star = star,
                None => return false,
            }
            true
        });
        for (id, star) in seen {
            let held = Held { star, lacked_ms: 0 };
            self.held.insert(id.to_owned(), held);
        }
    }

    /// The best star the player has this champion at; `None` when they don't have it.
    pub fn star(&self, unit_id: &str) -> Option<u8> {
        self.held.get(unit_id).map(|h| h.star)
    }

    /// Every champion of the catalog's the player has now, by id.
    pub fn champions(&self, catalog: &Catalog) -> Vec<HeldChampion> {
        let held = |(id, held): (&String, &Held)| HeldChampion {
            unit_id: id.clone(),
            star: held.star,
        };
        let known = self
            .held
            .iter()
            .filter(|(id, held)| held.lacked_ms < SOLD_MS && catalog.unit(id).is_some());
        known.map(held).collect()
    }

    /// A new match: the player has no one.
    pub fn clear(&mut self) {
        *self = Self::default();
    }
}

/// A champion on the strip.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StripUnit {
    pub unit_id: String,
    pub name: String,
    pub cost: u8,
    /// The player's best copy, 1 to 3; `None` while they have none.
    pub star: Option<u8>,
    /// Ticked off this match: the shop doesn't mark it.
    pub done: bool,
}

/// The strip to draw now, emitted as `planner://strip`. Each one replaces the previous one whole.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlanStrip {
    /// A row for each lit plan with a champion in it, in tab order. Empty hides the strip.
    pub rows: Vec<StripRow>,
}

/// A plan on the strip.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StripRow {
    /// With two plans lit, this one's flag. `None` while one is, as on the shop's cards.
    pub flag: Option<FlagColor>,
    /// Each champion in the plan once, by cost then name. Never empty.
    pub units: Vec<StripUnit>,
}

impl PlanStrip {
    /// The strip for the lit plans ([`crate::PlanStore::lit`]), with the champions `done` ticked off
    /// ([`crate::Match::done`]).
    pub fn of(
        lit: &[(Plan, FlagColor)],
        catalog: &Catalog,
        holding: &Holding,
        done: &BTreeSet<String>,
    ) -> PlanStrip {
        let flagged = lit.len() > 1;
        let rows = lit.iter().map(|(plan, color)| StripRow {
            flag: flagged.then_some(*color),
            units: StripUnit::all(plan, catalog, holding),
        });
        let strip = PlanStrip {
            rows: rows.filter(|row| !row.units.is_empty()).collect(),
        };
        strip.ticked(done)
    }

    /// The same strip with just these champions ticked off.
    pub fn ticked(mut self, done: &BTreeSet<String>) -> PlanStrip {
        for unit in self.rows.iter_mut().flat_map(|row| &mut row.units) {
            unit.done = done.contains(&unit.unit_id);
        }
        self
    }
}

impl StripUnit {
    /// The plan's champions, as its row shows them.
    fn all(plan: &Plan, catalog: &Catalog, holding: &Holding) -> Vec<StripUnit> {
        let mut units: Vec<StripUnit> = Vec::new();
        for planned in &plan.units {
            let id = &planned.unit_id;
            if units.iter().any(|u| u.unit_id == *id) {
                continue;
            }
            let Some(unit) = catalog.unit(id) else {
                continue;
            };
            units.push(StripUnit {
                unit_id: id.clone(),
                name: unit.name.clone(),
                cost: unit.cost,
                star: holding.star(id),
                done: false,
            });
        }
        units.sort_by(|a, b| (a.cost, &a.name).cmp(&(b.cost, &b.name)));
        units
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plan::{PLAN_SCHEMA, PlanSource, PlanUnit};

    const JINX: &str = "DA_Jinx19";
    const LUX: &str = "DA_Lux19";

    fn unit(unit_id: &str, star: u8) -> HeldUnit<'_> {
        HeldUnit {
            unit_id: Some(unit_id),
            star: Some(star),
        }
    }

    const UNNAMED: HeldUnit<'static> = HeldUnit {
        unit_id: None,
        star: Some(2),
    };

    /// Shows the same board every 200 ms for `ms` after `from`, and returns when that ended.
    fn watch(holding: &mut Holding, units: &[HeldUnit], from: u64, ms: u64) -> u64 {
        for t in (from + 200..=from + ms).step_by(200) {
            holding.board(units.iter().copied(), t);
        }
        from + ms
    }

    #[test]
    fn the_best_copy_counts() {
        let mut holding = Holding::default();
        holding.board([unit(JINX, 1), unit(JINX, 2), unit(JINX, 1)], 0);
        assert_eq!(holding.star(JINX), Some(2));
        assert_eq!(holding.star(LUX), None);
        // Starred up: at once.
        holding.board([unit(JINX, 3)], 200);
        assert_eq!(holding.star(JINX), Some(3));
    }

    #[test]
    fn a_dragged_unit_stays_and_a_sold_one_goes() {
        let mut holding = Holding::default();
        holding.board([unit(JINX, 2), unit(LUX, 1)], 0);
        let t = watch(&mut holding, &[unit(LUX, 1)], 0, GONE_MS - 200);
        assert_eq!(holding.star(JINX), Some(2), "it may be in the air");
        // Put down again: the next drag has all its time.
        holding.board([unit(JINX, 2), unit(LUX, 1)], t);
        let t = watch(&mut holding, &[unit(LUX, 1)], t, GONE_MS - 200);
        assert_eq!(holding.star(JINX), Some(2));
        watch(&mut holding, &[unit(LUX, 1)], t, 200);
        assert_eq!(holding.star(JINX), None, "sold");
        assert_eq!(holding.star(LUX), Some(1));
    }

    #[test]
    fn a_unit_without_a_name_may_be_the_one_missing_but_not_for_ever() {
        let mut holding = Holding::default();
        holding.board([unit(JINX, 2)], 0);
        let t = watch(&mut holding, &[UNNAMED], 0, UNSURE_MS - 200);
        assert_eq!(holding.star(JINX), Some(2));
        watch(&mut holding, &[UNNAMED], t, 200);
        assert_eq!(holding.star(JINX), None);
    }

    #[test]
    fn a_lower_copy_takes_over_once_the_best_is_gone() {
        let mut holding = Holding::default();
        holding.board([unit(JINX, 2), unit(JINX, 1)], 0);
        let t = watch(&mut holding, &[unit(JINX, 1)], 0, GONE_MS - 200);
        assert_eq!(holding.star(JINX), Some(2));
        watch(&mut holding, &[unit(JINX, 1)], t, 200);
        assert_eq!(holding.star(JINX), Some(1));
    }

    #[test]
    fn a_fight_takes_no_one_away() {
        let mut holding = Holding::default();
        holding.board([unit(JINX, 2)], 0);
        // A minute with no board, then one that lacks her for a moment.
        holding.board([], 60_000);
        assert_eq!(holding.star(JINX), Some(2));
    }

    #[test]
    fn an_unread_star_is_the_one_it_was() {
        let unread = HeldUnit {
            unit_id: Some(JINX),
            star: None,
        };
        let mut holding = Holding::default();
        holding.board([unread], 0);
        assert_eq!(holding.star(JINX), Some(1));
        holding.board([unit(JINX, 2)], 200);
        holding.board([unread], 400);
        assert_eq!(holding.star(JINX), Some(2));
        holding.clear();
        assert_eq!(holding, Holding::default());
    }

    #[test]
    fn a_snapshot_tells_the_champions_of_the_set_the_player_has() {
        let catalog = Catalog::from_setpack(&Catalog::bundled_pack());
        let mut holding = Holding::default();
        holding.board(
            [unit(LUX, 1), unit(JINX, 1), unit("Dummy", 1), unit(JINX, 2)],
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

    fn plan(ids: &[&str]) -> Plan {
        Plan {
            id: "p1".into(),
            name: "P".into(),
            source: PlanSource::Mine,
            saved: true,
            units: ids.iter().map(|id| PlanUnit::new(*id, None)).collect(),
            summons: vec![],
            bonus_traits: vec![],
            updated_ms: 0,
            schema: PLAN_SCHEMA,
        }
    }

    #[test]
    fn each_champion_is_on_the_strip_once_by_cost_then_name() {
        let catalog = Catalog::from_setpack(&Catalog::bundled_pack());
        let of_cost = |cost: u8, n: usize| {
            let mut units = catalog.units.iter().filter(|u| u.cost == cost);
            units.nth(n).unwrap().id.clone()
        };
        let (four, one_b, one_a) = (of_cost(4, 0), of_cost(1, 1), of_cost(1, 0));
        let plan = plan(&[&four, &one_b, &one_a, &one_b]);
        let mut holding = Holding::default();
        holding.board([unit(&one_a, 2)], 0);
        let strip = PlanStrip::of(
            &[(plan, FlagColor::Green)],
            &catalog,
            &holding,
            &BTreeSet::new(),
        );
        assert_eq!(strip.rows.len(), 1);
        let units = &strip.rows[0].units;
        let shown: Vec<_> = units.iter().map(|u| (&u.unit_id, u.star)).collect();
        assert_eq!(shown, [(&one_a, Some(2)), (&one_b, None), (&four, None)]);
    }

    #[test]
    fn two_lit_plans_have_a_row_each_under_their_flags() {
        let catalog = Catalog::from_setpack(&Catalog::bundled_pack());
        let mut holding = Holding::default();
        holding.board([unit(JINX, 2)], 0);
        let rows = |lit: &[(Plan, FlagColor)]| -> Vec<_> {
            let rows = PlanStrip::of(lit, &catalog, &holding, &BTreeSet::new())
                .rows
                .into_iter();
            rows.map(|r| {
                let held = r.units.iter().filter(|u| u.star.is_some()).count();
                (r.flag, held, r.units.len())
            })
            .collect()
        };
        let (green, blue) = (FlagColor::Green, FlagColor::Blue);
        let (both, lux) = (plan(&[JINX, LUX]), plan(&[LUX]));
        assert_eq!(rows(&[(both.clone(), green)]), [(None, 1, 2)]);
        assert_eq!(
            rows(&[(both, green), (lux.clone(), blue)]),
            [(Some(green), 1, 2), (Some(blue), 0, 1)]
        );
        // One with no champions has no row, and the other keeps its flag, as in the shop.
        assert_eq!(
            rows(&[(plan(&[]), green), (lux, blue)]),
            [(Some(blue), 0, 1)]
        );
        assert_eq!(rows(&[(plan(&[]), green)]), []);
    }

    #[test]
    fn a_champion_ticked_off_is_so_on_every_row_until_its_tick_is_taken_back() {
        let catalog = Catalog::from_setpack(&Catalog::bundled_pack());
        let done = |strip: &PlanStrip| -> Vec<_> {
            let units = strip.rows.iter().flat_map(|r| &r.units);
            units.map(|u| (u.unit_id.clone(), u.done)).collect()
        };
        let lit = [
            (plan(&[JINX, LUX]), FlagColor::Green),
            (plan(&[JINX]), FlagColor::Blue),
        ];
        // Held or not makes no difference.
        let jinx = BTreeSet::from([JINX.to_owned()]);
        let strip = PlanStrip::of(&lit, &catalog, &Holding::default(), &jinx);
        for (id, done) in done(&strip) {
            assert_eq!(done, id == JINX, "{id}");
        }
        let back = strip.ticked(&BTreeSet::new());
        assert!(done(&back).iter().all(|(_, done)| !done));
    }
}
