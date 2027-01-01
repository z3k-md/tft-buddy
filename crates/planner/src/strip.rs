//! The plan strip: each lit plan ([`crate::tabs`]) as a checklist over the game, saying which of its
//! champions the player has ([`Holding`]), at which star, and which are ticked off.

use std::collections::BTreeSet;

use buddy_set::Catalog;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::holding::Holding;
use crate::tabs::{FlagColor, Lit};

/// A champion on the strip.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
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
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct PlanStrip {
    /// A row for each lit plan with a champion in it, in tab order. Empty hides the strip.
    pub rows: Vec<StripRow>,
}

/// A plan on the strip.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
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
        lit: &[Lit],
        catalog: &Catalog,
        holding: &Holding,
        done: &BTreeSet<String>,
    ) -> PlanStrip {
        let rows = lit.iter().map(|plan| StripRow {
            flag: plan.flag,
            units: StripUnit::all(&plan.unit_ids, catalog, holding),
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
    fn all(unit_ids: &[String], catalog: &Catalog, holding: &Holding) -> Vec<StripUnit> {
        let mut units: Vec<StripUnit> = Vec::new();
        for id in unit_ids {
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
    use buddy_match::{Spot, Unit};

    use super::*;

    const JINX: &str = "DA_Jinx19";
    const LUX: &str = "DA_Lux19";

    /// Holding a two-star of one champion.
    fn holding(unit_id: &str) -> Holding {
        let unit = Unit {
            unit_id: Some(unit_id.to_owned()),
            star: Some(2),
            spot: Spot::Bench(0),
        };
        let mut holding = Holding::default();
        holding.board(&[unit], 0);
        holding
    }

    fn lit(ids: &[&str], flag: Option<FlagColor>) -> Lit {
        Lit {
            unit_ids: ids.iter().map(|id| id.to_string()).collect(),
            flag,
        }
    }

    #[test]
    fn each_champion_is_on_the_strip_once_by_cost_then_name() {
        let catalog = Catalog::bundled();
        let of_cost = |cost: u8, n: usize| {
            let mut units = catalog.units.iter().filter(|u| u.cost == cost);
            units.nth(n).unwrap().id.clone()
        };
        let (four, one_b, one_a) = (of_cost(4, 0), of_cost(1, 1), of_cost(1, 0));
        let plan = lit(&[&four, &one_b, &one_a, &one_b], None);
        let strip = PlanStrip::of(&[plan], &catalog, &holding(&one_a), &BTreeSet::new());
        assert_eq!(strip.rows.len(), 1);
        let units = &strip.rows[0].units;
        let shown: Vec<_> = units.iter().map(|u| (&u.unit_id, u.star)).collect();
        assert_eq!(shown, [(&one_a, Some(2)), (&one_b, None), (&four, None)]);
    }

    #[test]
    fn each_lit_plan_with_a_champion_has_a_row() {
        let catalog = Catalog::bundled();
        let (green, blue) = (Some(FlagColor::Green), Some(FlagColor::Blue));
        let plans = [lit(&[JINX, LUX], green), lit(&[LUX], blue), lit(&[], green)];
        let strip = PlanStrip::of(&plans, &catalog, &holding(JINX), &BTreeSet::new());
        let held = |row: &StripRow| row.units.iter().filter(|u| u.star.is_some()).count();
        let rows: Vec<_> = strip
            .rows
            .iter()
            .map(|r| (r.flag, held(r), r.units.len()))
            .collect();
        assert_eq!(rows, [(green, 1, 2), (blue, 0, 1)]);
    }

    #[test]
    fn a_champion_ticked_off_is_so_on_every_row_until_its_tick_is_taken_back() {
        let catalog = Catalog::bundled();
        let done = |strip: &PlanStrip| -> Vec<_> {
            let units = strip.rows.iter().flat_map(|r| &r.units);
            units.map(|u| (u.unit_id.clone(), u.done)).collect()
        };
        let lit = [lit(&[JINX, LUX], None), lit(&[JINX], None)];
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
