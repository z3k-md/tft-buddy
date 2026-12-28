//! The hex board's rules: whether a hex is free, auto-placement, and the repair a loaded plan
//! goes through (see [`crate::plan`]), and keeping summons in step. Every unit stands on one
//! hex, Baron Nashor too: he takes two team slots, not two hexes.

use std::collections::{HashMap, HashSet};

use crate::catalog::{Catalog, CatalogUnit};
use crate::edit::EditErrorCode;
use crate::plan::{
    BACK_FILL, BOARD_COLS, BOARD_ROWS, FRONT_FILL, Hex, MAX_COPIES, MAX_NAME_CHARS, PLAN_SCHEMA,
    Plan, PlanSummon, PlanUnit,
};

/// Which hexes of the board are taken.
#[derive(Debug, Clone, Default)]
pub(crate) struct Occupancy([[bool; BOARD_COLS as usize]; BOARD_ROWS as usize]);

impl Occupancy {
    /// The hexes the units stand on, leaving out the units at the `skip` indexes.
    pub(crate) fn of(units: &[PlanUnit], skip: &[usize]) -> Occupancy {
        let mut occ = Occupancy::default();
        for (i, u) in units.iter().enumerate() {
            if let Some(hex) = u.hex
                && !skip.contains(&i)
            {
                occ.take(hex);
            }
        }
        occ
    }

    /// Marks the summons' hexes as taken too.
    pub(crate) fn with_summons(mut self, summons: &[PlanSummon]) -> Occupancy {
        for h in summons.iter().filter_map(|s| s.hex) {
            self.take(h);
        }
        self
    }

    /// Whether a unit can stand at `hex`: [`EditErrorCode::BadHex`] when it is off the board,
    /// [`EditErrorCode::Occupied`] when it is taken.
    pub(crate) fn check(&self, hex: Hex) -> Result<(), EditErrorCode> {
        if !on_board(hex) {
            return Err(EditErrorCode::BadHex);
        }
        if self.0[usize::from(hex.row)][usize::from(hex.col)] {
            return Err(EditErrorCode::Occupied);
        }
        Ok(())
    }

    /// Marks `hex` as taken (when it is on the board).
    pub(crate) fn take(&mut self, hex: Hex) {
        if on_board(hex) {
            self.0[usize::from(hex.row)][usize::from(hex.col)] = true;
        }
    }

    /// Auto-placement (see [`crate::PlanEdit::Add`]): front-liners on rows 0, 1, then 2, 3 in
    /// [`FRONT_FILL`] order, the rest on rows 3, 2, then 1, 0 in [`BACK_FILL`] order; the first
    /// free hex. A full side spills into the other one; `None` only when the board is full.
    pub(crate) fn auto_hex(&self, front: bool) -> Option<Hex> {
        let (rows, cols) = if front {
            ([0, 1, 2, 3], FRONT_FILL)
        } else {
            ([3, 2, 1, 0], BACK_FILL)
        };
        rows.into_iter()
            .flat_map(|row| cols.into_iter().map(move |col| Hex { row, col }))
            .find(|&hex| self.check(hex).is_ok())
    }

    /// [`Occupancy::auto_hex`] for `unit`, stepping around the summons' hexes; when nothing
    /// else is free it takes a summon's hex (the summon then moves, see [`sync_summons`]).
    pub(crate) fn auto_hex_around(
        &self,
        summons: &[PlanSummon],
        unit: &CatalogUnit,
    ) -> Option<Hex> {
        let front = unit.front_liner();
        self.clone()
            .with_summons(summons)
            .auto_hex(front)
            .or_else(|| self.auto_hex(front))
    }
}

/// Whether `hex` is on the board.
pub(crate) fn on_board(hex: Hex) -> bool {
    hex.row < BOARD_ROWS && hex.col < BOARD_COLS
}

/// Where auto-placement puts `unit_id` on a board with `units` and `summons`: see
/// [`Occupancy::auto_hex_around`].
pub(crate) fn auto_place(
    catalog: &Catalog,
    units: &[PlanUnit],
    summons: &[PlanSummon],
    unit_id: &str,
) -> Option<Hex> {
    let unit = catalog.unit(unit_id)?;
    Occupancy::of(units, &[]).auto_hex_around(summons, unit)
}

/// Puts every unit that has no hex where auto-placement puts it, in plan order, stepping around
/// summons as [`auto_place`] does. A unit stays off the board only while the board is full, and
/// lands the first time a hex frees up (after a removal, say).
pub(crate) fn place_unplaced(catalog: &Catalog, units: &mut [PlanUnit], summons: &[PlanSummon]) {
    let mut occ = Occupancy::of(units, &[]);
    for u in units.iter_mut().filter(|u| u.hex.is_none()) {
        let Some(cu) = catalog.unit(&u.unit_id) else {
            continue;
        };
        u.hex = occ.auto_hex_around(summons, cu);
        if let Some(h) = u.hex {
            occ.take(h);
        }
    }
}

/// How many of a trait a board counts, as the tallies count it: each distinct unit that lists
/// it once, plus one per matching emblem.
pub(crate) fn trait_count(
    catalog: &Catalog,
    units: &[PlanUnit],
    bonus: &[String],
    trait_id: &str,
) -> u32 {
    let mut seen = HashSet::new();
    let mut n = bonus.iter().filter(|t| *t == trait_id).count() as u32;
    for u in units {
        if catalog.lists(&u.unit_id, trait_id) {
            n += u32::from(seen.insert(u.unit_id.as_str()));
        }
    }
    n
}

/// +1 traits as a plan keeps them: one entry per emblem, in catalog order.
pub(crate) fn tidy_bonus(catalog: &Catalog, bonus: &mut Vec<String>) {
    bonus.retain(|id| catalog.has_emblem(id) && catalog.trait_(id).is_some());
    bonus.sort_by_key(|id| catalog.traits.iter().position(|t| t.id == *id));
}

/// The hexes next to `hex` that are on the board: two on its row, two above and two below.
/// Rows 1 and 3 sit half a hex right, so an odd row's neighbours above and below are at `col`
/// and `col + 1`, an even row's at `col - 1` and `col`.
pub(crate) fn neighbours(hex: Hex) -> Vec<Hex> {
    let (row, col) = (i16::from(hex.row), i16::from(hex.col));
    let shift = row % 2;
    [
        (row, col - 1),
        (row, col + 1),
        (row - 1, col - 1 + shift),
        (row - 1, col + shift),
        (row + 1, col - 1 + shift),
        (row + 1, col + shift),
    ]
    .into_iter()
    .filter(|&(r, c)| {
        (0..i16::from(BOARD_ROWS)).contains(&r) && (0..i16::from(BOARD_COLS)).contains(&c)
    })
    .map(|(r, c)| Hex {
        row: r as u8,
        col: c as u8,
    })
    .collect()
}

/// Where a summon that empowers its neighbours lands: the free hex next to the most units that
/// list `trait_id`, then next to the most units of any kind, then first in front-liner fill
/// order. `None` when no free hex is next to a unit with the trait.
fn beside_trait(
    catalog: &Catalog,
    units: &[PlanUnit],
    occ: &Occupancy,
    trait_id: &str,
) -> Option<Hex> {
    let at: HashMap<Hex, &PlanUnit> = units.iter().filter_map(|u| Some((u.hex?, u))).collect();
    let mut best: Option<(Hex, (usize, usize))> = None;
    for row in 0..BOARD_ROWS {
        for col in FRONT_FILL {
            let hex = Hex { row, col };
            if occ.check(hex).is_err() {
                continue;
            }
            let near: Vec<&PlanUnit> = neighbours(hex)
                .iter()
                .filter_map(|n| at.get(n).copied())
                .collect();
            let with_trait = near.iter().filter(|u| catalog.lists(&u.unit_id, trait_id));
            let score = (with_trait.count(), near.len());
            if score.0 > 0 && best.is_none_or(|(_, b)| score > b) {
                best = Some((hex, score));
            }
        }
    }
    best.map(|(hex, _)| hex)
}

/// Brings `summons` in step with `units` (see [`crate::plan`]'s summons): each catalog summon
/// whose trait count is reached, in catalog order, keeping its hex while that is on the board
/// and free. One without a free hex goes next to its trait's units when it empowers its
/// neighbours ([`beside_trait`]), else where auto-placement puts a front-liner.
pub(crate) fn sync_summons(
    catalog: &Catalog,
    units: &[PlanUnit],
    bonus: &[String],
    summons: &mut Vec<PlanSummon>,
) {
    let mut next: Vec<PlanSummon> = catalog
        .summons
        .iter()
        .filter(|s| trait_count(catalog, units, bonus, &s.trait_id) >= s.count)
        .map(|s| PlanSummon {
            summon_id: s.id.clone(),
            hex: summons
                .iter()
                .find(|p| p.summon_id == s.id)
                .and_then(|p| p.hex),
        })
        .collect();
    let mut occ = Occupancy::of(units, &[]);
    for s in &mut next {
        s.hex = s.hex.filter(|&h| occ.check(h).is_ok());
        if let Some(h) = s.hex {
            occ.take(h);
        }
    }
    for s in next.iter_mut().filter(|s| s.hex.is_none()) {
        s.hex = catalog
            .summon(&s.summon_id)
            .filter(|c| c.empowers_adjacent)
            .and_then(|c| beside_trait(catalog, units, &occ, &c.trait_id))
            .or_else(|| occ.auto_hex(true));
        if let Some(h) = s.hex {
            occ.take(h);
        }
    }
    *summons = next;
}

/// A loaded name, repaired: trimmed, cut to [`MAX_NAME_CHARS`] characters and trimmed again;
/// "Plan" when nothing is left.
pub(crate) fn repair_name(name: &str) -> String {
    let cut: String = name.trim().chars().take(MAX_NAME_CHARS).collect();
    match cut.trim_end() {
        "" => "Plan".to_owned(),
        n => n.to_owned(),
    }
}

/// A name from an edit: trimmed, refused when empty or longer than [`MAX_NAME_CHARS`].
pub(crate) fn edit_name(name: &str) -> Option<String> {
    let n = name.trim();
    (!n.is_empty() && n.chars().count() <= MAX_NAME_CHARS).then(|| n.to_owned())
}

/// What [`repair_plan`] dropped from a plan.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Repair {
    /// Ids of units the catalog doesn't have, in order.
    pub unknown: Vec<String>,
    /// Copies past [`MAX_COPIES`] of one champion (plans saved before the cap).
    pub extra: usize,
}

/// Repairs a loaded plan as [`crate::plan`] describes, in place, and says what it dropped.
/// The id and `updated_ms` are left to the caller.
pub(crate) fn repair_plan(catalog: &Catalog, plan: &mut Plan) -> Repair {
    plan.name = repair_name(&plan.name);
    plan.schema = PLAN_SCHEMA;
    let mut dropped = Repair::default();
    let mut copies: HashMap<String, usize> = HashMap::new();
    let mut occ = Occupancy::default();
    plan.units.retain_mut(|u| {
        if catalog.unit(&u.unit_id).is_none() {
            dropped.unknown.push(u.unit_id.clone());
            return false;
        }
        let n = copies.entry(u.unit_id.clone()).or_insert(0);
        *n += 1;
        if *n > MAX_COPIES {
            dropped.extra += 1;
            return false;
        }
        u.hex = u.hex.filter(|&h| occ.check(h).is_ok());
        if let Some(h) = u.hex {
            occ.take(h);
        }
        true
    });
    tidy_bonus(catalog, &mut plan.bonus_traits);
    // Units that lost their hex (or never had one) go where auto-placement puts them, around
    // the summons as they were saved.
    place_unplaced(catalog, &mut plan.units, &plan.summons);
    sync_summons(catalog, &plan.units, &plan.bonus_traits, &mut plan.summons);
    dropped
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The frozen Set 19 catalog, a copy of the bundled one (tests/fixtures/manifest.json).
    fn set19() -> Catalog {
        let pack = include_str!("../tests/fixtures/setpack.set19.json");
        Catalog::from_setpack(&serde_json::from_str(pack).unwrap())
    }

    fn unit(id: &str, row: u8, col: u8) -> PlanUnit {
        PlanUnit::new(id, Some(Hex { row, col }))
    }

    #[test]
    fn the_front_row_fills_from_the_middle_out() {
        let mut occ = Occupancy::default();
        for col in [3, 2, 4, 1, 5, 0, 6] {
            assert_eq!(occ.auto_hex(true), Some(Hex { row: 0, col }));
            occ.take(Hex { row: 0, col });
        }
        assert_eq!(occ.auto_hex(true), Some(Hex { row: 1, col: 3 }));
    }

    #[test]
    fn neighbours_follow_the_shifted_rows() {
        let h = |row, col| Hex { row, col };
        assert_eq!(neighbours(h(0, 0)), [h(0, 1), h(1, 0)]);
        // Row 1 sits half a hex right: its neighbours above and below are at col and col + 1.
        assert_eq!(
            neighbours(h(1, 0)),
            [h(1, 1), h(0, 0), h(0, 1), h(2, 0), h(2, 1)]
        );
        assert_eq!(
            neighbours(h(2, 3)),
            [h(2, 2), h(2, 4), h(1, 2), h(1, 3), h(3, 2), h(3, 3)]
        );
        assert_eq!(neighbours(h(3, 6)), [h(3, 5), h(2, 6)]);
    }

    #[test]
    fn repair_keeps_units_and_replaces_lost_hexes() {
        let c = set19();
        let mut p = Plan {
            id: "p".into(),
            name: "   ".into(),
            source: Default::default(),
            saved: true,
            units: vec![
                unit("DA_BaronNashor19", 0, 3),
                unit("DA_Jinx19", 0, 3),  // on Baron's hex
                unit("DA_Lux19", 2, 6),   // fine
                unit("DA_Gone17", 3, 3),  // another set's unit
                unit("DA_Annie19", 9, 0), // off the board
            ],
            summons: vec![],
            // Only traits with an emblem stay, all copies in catalog (name) order.
            bonus_traits: vec![
                "DA_Frontman19".into(),
                "nope".into(),
                "DA_Arcanist19".into(),
                "DA_Frontman19".into(),
            ],
            updated_ms: 1,
            schema: 0,
        };
        let dropped = repair_plan(&c, &mut p);
        assert_eq!(dropped.unknown, ["DA_Gone17"]);
        assert_eq!(dropped.extra, 0);
        assert_eq!(p.name, "Plan");
        assert_eq!(p.schema, PLAN_SCHEMA);
        let hexes: Vec<_> = p.units.iter().map(|u| u.hex).collect();
        assert_eq!(
            hexes,
            [
                Some(Hex { row: 0, col: 3 }),
                // Jinx lost her hex to Baron and Annie was off the board: both auto-placed.
                Some(Hex { row: 3, col: 0 }),
                Some(Hex { row: 2, col: 6 }),
                Some(Hex { row: 0, col: 2 }),
            ]
        );
        assert_eq!(
            p.bonus_traits,
            ["DA_Arcanist19", "DA_Frontman19", "DA_Frontman19"]
        );
    }

    #[test]
    fn names() {
        assert_eq!(repair_name("  Jinx  "), "Jinx");
        let long = format!("{} x", "a".repeat(59));
        assert_eq!(repair_name(&long), "a".repeat(59));
        assert_eq!(edit_name("  ok "), Some("ok".into()));
        assert_eq!(edit_name(" \t "), None);
        assert_eq!(edit_name(&"é".repeat(60)), Some("é".repeat(60)));
        assert_eq!(edit_name(&"é".repeat(61)), None);
    }
}
