//! A plan's board, the part of a plan that undo covers: every edit of it, and what follows from one
//! by itself (a unit without a hex lands, a trait's summon comes or goes).

use std::collections::HashSet;

use crate::arrange::{Team, arrange};
use crate::edit::{EditError, EditErrorCode};
use crate::hexes::{Occupancy, neighbours};
use crate::last_board::FieldedUnit;
use crate::plan::{BOARD_ROWS, FRONT_FILL, Hex, MAX_COPIES, Plan, PlanSummon, PlanUnit};
use crate::snapshot::Copied;
use buddy_set::{Catalog, CatalogSummon, CatalogUnit, is_dummy};

/// An edit changes it, then [`Board::settle`] brings the rest in step.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Board {
    pub units: Vec<PlanUnit>,
    pub summons: Vec<PlanSummon>,
    /// As [`Plan::bonus_traits`].
    pub bonus: Vec<String>,
}

impl Board {
    pub fn of(plan: &Plan) -> Board {
        Board {
            units: plan.units.clone(),
            summons: plan.summons.clone(),
            bonus: plan.bonus_traits.clone(),
        }
    }

    pub fn put(self, plan: &mut Plan) {
        plan.units = self.units;
        plan.summons = self.summons;
        plan.bonus_traits = self.bonus;
    }

    /// A whole team on a board of its own.
    pub fn of_team(catalog: &Catalog, team: Team, holders: &[String]) -> Board {
        let mut board = Board {
            units: arranged(catalog, &team, holders),
            summons: Vec::new(),
            bonus: team.bonus_traits,
        };
        board.settle(catalog);
        board
    }

    /// The board seen in the game, each on its own hex. Refused when it knows no champion there.
    pub fn seen(
        catalog: &Catalog,
        seen: &[FieldedUnit],
        emblems: Vec<String>,
    ) -> Result<(Board, Copied), EditError> {
        let mut board = Board {
            bonus: tidy_bonus(catalog, emblems),
            ..Board::default()
        };
        let mut copied = Copied::default();
        let mut taken = Occupancy::default();
        for unit in seen {
            let id = unit.unit_id.as_deref().unwrap_or_default();
            if is_dummy(id) {
                continue;
            }
            if catalog.summon(id).is_some() {
                board.summons.push(PlanSummon {
                    summon_id: id.to_owned(),
                    hex: Some(unit.hex),
                });
            } else if catalog.unit(id).is_none() {
                copied.unread += 1;
            } else if board.copies(id) >= MAX_COPIES {
                copied.extra += 1;
            } else {
                // Two units share a hex while one is dragged over the other: the second is
                // auto-placed.
                let hex = Some(unit.hex).filter(|&hex| taken.take(hex));
                board.units.push(PlanUnit::new(id, hex));
            }
        }
        copied.added = board.units.len();
        if copied.added > 0 {
            return Ok((board, copied));
        }
        let why = if copied.unread == 0 {
            "No champions on your board"
        } else {
            "Couldn't read the units on your board"
        };
        Err(EditError::new(EditErrorCode::NoKnownUnits, why))
    }

    pub fn add(
        &mut self,
        catalog: &Catalog,
        unit_id: String,
        hex: Option<Hex>,
    ) -> Result<(), EditError> {
        self.room_for(catalog, &unit_id)?;
        if let Some(hex) = hex {
            // A unit standing there steps aside to where auto-placement puts it.
            for unit in self.units.iter_mut().filter(|u| u.hex == Some(hex)) {
                unit.hex = None;
            }
            Occupancy::of(&self.units).check(hex)?;
        }
        self.units.push(PlanUnit::new(unit_id, hex));
        Ok(())
    }

    pub fn remove(&mut self, index: usize) -> Result<(), EditError> {
        self.unit(index)?;
        self.units.remove(index);
        Ok(())
    }

    pub fn replace(
        &mut self,
        catalog: &Catalog,
        index: usize,
        unit_id: String,
    ) -> Result<(), EditError> {
        let old = self.unit(index)?.clone();
        let new = self.room_for(catalog, &unit_id)?;
        let alike = catalog
            .unit(&old.unit_id)
            .is_some_and(|old| old.front_liner() == new.front_liner());
        self.units[index] = PlanUnit::new(unit_id, old.hex.filter(|_| alike));
        Ok(())
    }

    pub fn place(&mut self, index: usize, hex: Hex) -> Result<(), EditError> {
        self.unit(index)?.hex = None;
        Occupancy::of(&self.units).check(hex)?;
        self.units[index].hex = Some(hex);
        Ok(())
    }

    pub fn swap(&mut self, a: usize, b: usize) -> Result<(), EditError> {
        let (at_a, at_b) = (self.unit(a)?.hex, self.unit(b)?.hex);
        if a == b {
            return Err(EditError::new(
                EditErrorCode::BadIndex,
                "Can't swap a unit with itself",
            ));
        }
        self.units[a].hex = at_b;
        self.units[b].hex = at_a;
        Ok(())
    }

    pub fn place_summon(&mut self, index: usize, hex: Hex) -> Result<(), EditError> {
        let Some(summon) = self.summons.get_mut(index) else {
            return Err(EditError::new(
                EditErrorCode::BadIndex,
                format!("No summon at index {index}"),
            ));
        };
        summon.hex = None;
        Occupancy::of(&self.units)
            .with_summons(&self.summons)
            .check(hex)?;
        self.summons[index].hex = Some(hex);
        Ok(())
    }

    pub fn adjust_bonus(
        &mut self,
        catalog: &Catalog,
        trait_id: String,
        add: bool,
    ) -> Result<(), EditError> {
        let refused = |why| Err(EditError::new(EditErrorCode::UnknownTrait, why));
        let Some(known) = catalog.trait_(&trait_id) else {
            return refused(format!("No trait {trait_id} in Set {}", catalog.set));
        };
        if !catalog.has_emblem(&trait_id) {
            return refused(format!("{} has no emblem", known.name));
        }
        if add {
            self.bonus.push(trait_id);
            self.bonus = tidy_bonus(catalog, std::mem::take(&mut self.bonus));
        } else if let Some(i) = self.bonus.iter().position(|b| *b == trait_id) {
            self.bonus.remove(i);
        }
        Ok(())
    }

    /// Puts these units in place of the ones there.
    pub fn fill(&mut self, catalog: &Catalog, unit_ids: Vec<String>, holders: &[String]) {
        let team = Team {
            unit_ids,
            bonus_traits: self.bonus.clone(),
        };
        self.units = arranged(catalog, &team, holders);
    }

    /// Brings the rest of the board in step with a change to it: a unit without a hex goes where
    /// auto-placement puts it, once there's room, and the summons are those its traits call for.
    pub fn settle(&mut self, catalog: &Catalog) {
        self.place_units(catalog);
        self.sync_summons(catalog);
    }

    /// Steps around the summons' hexes. When nothing else is free a unit takes one, and the summon
    /// moves.
    fn place_units(&mut self, catalog: &Catalog) {
        let mut taken = Occupancy::of(&self.units);
        for unit in self.units.iter_mut().filter(|u| u.hex.is_none()) {
            let Some(known) = catalog.unit(&unit.unit_id) else {
                continue;
            };
            let front = known.front_liner();
            let clear = taken.clone().with_summons(&self.summons);
            unit.hex = clear.auto_hex(front).or_else(|| taken.auto_hex(front));
            if let Some(hex) = unit.hex {
                taken.take(hex);
            }
        }
    }

    /// Each keeps its hex while that is free of units.
    fn sync_summons(&mut self, catalog: &Catalog) {
        let mut taken = Occupancy::of(&self.units);
        let ids = self.units.iter().map(|u| u.unit_id.as_str());
        let mut called: Vec<(&CatalogSummon, Option<Hex>)> = summoned(catalog, ids, &self.bonus)
            .map(|summon| {
                let before = self.summons.iter().find(|s| s.summon_id == summon.id);
                let stood = before.and_then(|s| s.hex);
                (summon, stood.filter(|&hex| taken.take(hex)))
            })
            .collect();
        for (summon, hex) in called.iter_mut().filter(|(_, hex)| hex.is_none()) {
            *hex = Some(summon)
                .filter(|s| s.empowers_adjacent)
                .and_then(|s| self.beside(catalog, &taken, &s.trait_id))
                .or_else(|| taken.auto_hex(true));
            if let Some(hex) = *hex {
                taken.take(hex);
            }
        }
        let stand = called.into_iter().map(|(summon, hex)| PlanSummon {
            summon_id: summon.id.clone(),
            hex,
        });
        self.summons = stand.collect();
    }

    /// Where a summon that empowers its neighbours lands: the free hex next to the most units that
    /// list `trait_id`, then next to the most units of any kind, then first in front-liner fill
    /// order. `None` when no free hex is next to a unit with the trait.
    fn beside(&self, catalog: &Catalog, taken: &Occupancy, trait_id: &str) -> Option<Hex> {
        let score = |hex: Hex| {
            let near = |u: &&PlanUnit| u.hex.is_some_and(|on| neighbours(hex).any(|n| n == on));
            let near: Vec<&PlanUnit> = self.units.iter().filter(near).collect();
            let with_trait = near.iter().filter(|u| catalog.lists(&u.unit_id, trait_id));
            (with_trait.count(), near.len())
        };
        (0..BOARD_ROWS)
            .flat_map(|row| FRONT_FILL.map(|col| Hex { row, col }))
            .filter(|&hex| taken.is_free(hex))
            .map(|hex| (score(hex), hex))
            .filter(|((with_trait, _), _)| *with_trait > 0)
            // `max_by_key` keeps the last of equals, which is then the first in fill order.
            .rev()
            .max_by_key(|(score, _)| *score)
            .map(|(_, hex)| hex)
    }

    fn unit(&mut self, index: usize) -> Result<&mut PlanUnit, EditError> {
        self.units.get_mut(index).ok_or_else(|| {
            EditError::new(EditErrorCode::BadIndex, format!("No unit at index {index}"))
        })
    }

    pub fn copies(&self, unit_id: &str) -> usize {
        self.units.iter().filter(|u| u.unit_id == unit_id).count()
    }

    /// The champion, when the board can take one more of it.
    fn room_for<'a>(
        &self,
        catalog: &'a Catalog,
        unit_id: &str,
    ) -> Result<&'a CatalogUnit, EditError> {
        let Some(unit) = catalog.unit(unit_id) else {
            return Err(EditError::new(
                EditErrorCode::UnknownUnit,
                format!("No unit {unit_id} in Set {}", catalog.set),
            ));
        };
        if self.copies(unit_id) >= MAX_COPIES {
            return Err(EditError::new(
                EditErrorCode::TooManyCopies,
                format!("Cannot add a third {}", unit.name),
            ));
        }
        Ok(unit)
    }
}

fn arranged(catalog: &Catalog, team: &Team, holders: &[String]) -> Vec<PlanUnit> {
    let hexes = arrange(catalog, team, holders);
    let stand = |(id, hex): (&String, _)| PlanUnit::new(id, hex);
    team.unit_ids.iter().zip(hexes).map(stand).collect()
}

/// The summons these units and emblems call for, in catalog order. A trait counts each distinct unit
/// that lists it, and each of its emblems.
pub(crate) fn summoned<'a>(
    catalog: &'a Catalog,
    unit_ids: impl Iterator<Item = &'a str>,
    bonus: &[String],
) -> impl Iterator<Item = &'a CatalogSummon> {
    let distinct: HashSet<&str> = unit_ids.collect();
    catalog.summons.iter().filter(move |summon| {
        let units = distinct
            .iter()
            .filter(|id| catalog.lists(id, &summon.trait_id));
        let emblems = bonus.iter().filter(|id| **id == summon.trait_id);
        units.count() + emblems.count() >= summon.count as usize
    })
}

/// +1 traits as a plan keeps them: those with an emblem, one entry for each, in catalog order.
pub(crate) fn tidy_bonus(catalog: &Catalog, mut bonus: Vec<String>) -> Vec<String> {
    let place = |id: &String| catalog.traits.iter().position(|t| t.id == *id);
    bonus.retain(|id| catalog.has_emblem(id) && place(id).is_some());
    bonus.sort_by_key(place);
    bonus
}
