//! Where a whole team stands, as players stand it at the end of a game: tanks in the middle of the
//! front row with the melee units on their flanks, everyone with some reach just behind them, and
//! the ranged units along the back row from the corners in. [`crate::PlanEdit::Add`] places one
//! unit at a time and can't know who is still to come.

use crate::board::Occupancy;
use crate::catalog::{Catalog, CatalogUnit, Role};
use crate::plan::{BACK_FILL, FRONT_FILL, Hex};

/// How many the front row takes before melee units who are no tank stand behind it.
const FRONT_LINE: usize = 5;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Line {
    Tank,
    Melee,
    Reach,
    Back,
}

fn line(unit: &CatalogUnit) -> Line {
    match (unit.role, unit.range) {
        (Role::Tank, _) => Line::Tank,
        (_, Some(range)) if range >= 4 => Line::Back,
        (_, Some(range)) if range > 1 => Line::Reach,
        (_, Some(_)) => Line::Melee,
        (Role::Caster | Role::Carry | Role::Specialist | Role::Unknown, None) => Line::Back,
        (Role::Fighter | Role::Assassin, None) => Line::Melee,
    }
}

/// A hex for each of a team's units, by its place in `unit_ids`: the first of the ranged ones gets
/// a corner. `None` for a unit the catalog lacks, and once the board is full.
pub fn arrange(catalog: &Catalog, unit_ids: &[String]) -> Vec<Option<Hex>> {
    let mut team: Vec<(usize, &CatalogUnit)> = (unit_ids.iter().enumerate())
        .filter_map(|(at, id)| Some((at, catalog.unit(id)?)))
        .collect();
    // The front row fills with tanks first.
    team.sort_by_key(|(_, unit)| line(unit));
    let mut taken = Occupancy::default();
    let mut hexes = vec![None; unit_ids.len()];
    for (nth, (at, unit)) in team.into_iter().enumerate() {
        let (row, cols) = match line(unit) {
            Line::Tank => (0, FRONT_FILL),
            Line::Melee if nth < FRONT_LINE => (0, FRONT_FILL),
            Line::Melee | Line::Reach => (1, FRONT_FILL),
            Line::Back => (3, BACK_FILL),
        };
        let own = cols.into_iter().map(|col| Hex { row, col });
        let free = own.into_iter().find(|&hex| taken.check(hex).is_ok());
        hexes[at] = free.or_else(|| taken.auto_hex(row < 2));
        if let Some(hex) = hexes[at] {
            taken.take(hex);
        }
    }
    hexes
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each row of the board, front first: a unit's name where it stands.
    fn rows(names: &[&str]) -> [String; 4] {
        let catalog = Catalog::bundled();
        let ids: Vec<String> = names
            .iter()
            .map(|name| {
                let unit = catalog.units.iter().find(|u| u.name == *name);
                unit.unwrap_or_else(|| panic!("no {name}")).id.clone()
            })
            .collect();
        let hexes = arrange(&catalog, &ids);
        std::array::from_fn(|row| {
            let at = |col| {
                let hex = Hex {
                    row: row as u8,
                    col,
                };
                let on = hexes.iter().position(|h| *h == Some(hex));
                on.map_or(".", |at| names[at])
            };
            (0..7).map(at).collect::<Vec<_>>().join(" ")
        })
    }

    #[test]
    fn a_team_stands_as_players_stand_it() {
        let team = [
            "Kayle", "Jinx", "Graves", "Yasuo", "Lux", "Garen", "Leona", "Viego", "Galio", "Jax",
        ];
        let stand = [
            ". Yasuo Leona Garen Galio Viego .",
            ". . Graves Jax . . .",
            ". . . . . . .",
            "Kayle Lux . . . . Jinx",
        ];
        assert_eq!(rows(&team), stand);
    }

    #[test]
    fn the_order_of_the_list_only_ranks_units_of_a_kind() {
        let catalog = Catalog::bundled();
        let ids: Vec<String> = catalog.units.iter().take(9).map(|u| u.id.clone()).collect();
        let mut placed: Vec<_> = ids.iter().zip(arrange(&catalog, &ids)).collect();
        // Tanks last instead of wherever they were.
        let mut other = ids.clone();
        other.sort_by_key(|id| catalog.unit(id).unwrap().role == Role::Tank);
        let mut again: Vec<_> = other.iter().zip(arrange(&catalog, &other)).collect();
        placed.sort_by_key(|p| p.0);
        again.sort_by_key(|p| p.0);
        assert_eq!(placed, again);
    }

    #[test]
    fn everyone_gets_their_own_hex_until_the_board_is_full() {
        let catalog = Catalog::bundled();
        let mut ids: Vec<String> = catalog
            .units
            .iter()
            .take(29)
            .map(|u| u.id.clone())
            .collect();
        ids.insert(3, "DA_Gone17".into());
        let hexes = arrange(&catalog, &ids);
        assert_eq!(hexes.len(), 30);
        assert_eq!(hexes[3], None);
        let mut stood: Vec<_> = hexes.iter().flatten().map(|h| (h.row, h.col)).collect();
        stood.sort_unstable();
        stood.dedup();
        assert_eq!(stood.len(), 28);
    }
}
