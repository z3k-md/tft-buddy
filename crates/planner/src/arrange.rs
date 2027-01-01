//! Where a whole team stands, as players stand it at the end of a game: the main tanks at the ends of
//! the front row with the others between them, the best melee carry behind it on a flank, and the
//! ranged units along the back row from the corners in. [`crate::PlanEdit::Add`] places one unit at a
//! time and can't know who is still to come.

use std::cmp::Reverse;

use crate::board::summoned;
use crate::hexes::Occupancy;
use crate::plan::{BACK_FILL, BOARD_COLS, FRONT_FILL, Hex};
use buddy_set::{Catalog, CatalogUnit, Role};

/// How many the front row has before every melee unit who is no tank stands behind it.
const FRONT_LINE: usize = 5;
/// How many it has before the best of them does.
const LEAST_FRONT: usize = 3;

/// Who is to be placed together.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Team {
    /// The first of the ranged ones gets a corner.
    pub unit_ids: Vec<String>,
    /// As [`crate::Plan::bonus_traits`]: they count towards what a trait summons.
    pub bonus_traits: Vec<String>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Line {
    Tank,
    Melee,
    Reach,
    Ranged,
}

fn line(unit: &CatalogUnit) -> Line {
    match (unit.role, unit.range) {
        (Role::Tank, _) => Line::Tank,
        (_, Some(range)) if range >= 4 => Line::Ranged,
        (_, Some(range)) if range > 1 => Line::Reach,
        (_, Some(_)) => Line::Melee,
        (Role::Caster | Role::Carry | Role::Specialist | Role::Unknown, None) => Line::Ranged,
        (Role::Fighter | Role::Assassin, None) => Line::Melee,
    }
}

/// A team's units by where they belong, each by its place in [`Team::unit_ids`], whoever matters most
/// first. One the catalog lacks is in none.
struct Lines {
    tanks: Vec<usize>,
    melee: Vec<usize>,
    /// A few hexes' range: behind the front, not in the back.
    reach: Vec<usize>,
    ranged: Vec<usize>,
}

impl Lines {
    fn of(catalog: &Catalog, unit_ids: &[String], holders: &[String]) -> Lines {
        let units = unit_ids.iter().enumerate();
        let mut known: Vec<(usize, &CatalogUnit)> = units
            .filter_map(|(at, id)| Some((at, catalog.unit(id)?)))
            .collect();
        // Of the ranged, cost doesn't tell who gets a corner.
        known.sort_by_key(|(_, unit)| {
            let bare = !holders.contains(&unit.id);
            let cost = if line(unit) == Line::Ranged {
                0
            } else {
                unit.cost
            };
            (bare, Reverse(cost))
        });
        let of = |wanted: Line| {
            let line = known.iter().filter(|(_, unit)| line(unit) == wanted);
            line.map(|(at, _)| *at).collect()
        };
        Lines {
            tanks: of(Line::Tank),
            melee: of(Line::Melee),
            reach: of(Line::Reach),
            ranged: of(Line::Ranged),
        }
    }

    /// The front row from the left, and the row behind it. `summon`: one stands in front too.
    fn front_and_second(&self, summon: bool) -> (Vec<usize>, Vec<usize>) {
        let (mut front, mut melee) = (self.tanks.clone(), self.melee.clone());
        let summons = usize::from(summon);
        loop {
            let wanted = if melee.len() > 1 {
                FRONT_LINE
            } else {
                LEAST_FRONT
            };
            if front.len() + summons >= wanted {
                break;
            }
            // The one who matters least goes in front.
            let Some(at) = melee.pop() else { break };
            front.push(at);
        }
        let room = usize::from(BOARD_COLS) - summons;
        let mut second = front.split_off(front.len().min(room));
        second.extend(melee);
        second.extend(&self.reach);
        // The second of the main tanks goes to the far end.
        if self.tanks.len() >= 2 {
            front[1..].rotate_left(1);
        }
        (front, second)
    }
}

/// The front row's columns for this many units, left to right. An even row leaves the middle free, as
/// does one that a summon joins: the middle is the first hex a summon takes.
fn front_cols(units: usize, summon: bool) -> Vec<u8> {
    let open = summon || units.is_multiple_of(2);
    let cols = FRONT_FILL.into_iter().skip(usize::from(open));
    let mut cols: Vec<u8> = cols.take(units).collect();
    cols.sort_unstable();
    cols
}

/// The second row's columns in the order they're taken: the flanks of the front row first. Row 1 sits
/// half a hex right, so the hex outside the right end has its column, and the one outside the left end
/// the column before.
fn second_cols(front: &[u8]) -> Vec<u8> {
    let right = front.last().copied();
    let left = front.first().and_then(|col| col.checked_sub(1));
    right.into_iter().chain(left).chain(FRONT_FILL).collect()
}

/// Where these champions would stand as a new board, each by its place in the list. `None` for one the
/// catalog lacks, and once the board is full. `holders` gives the units of a team with a full build.
pub fn arrange(
    catalog: &Catalog,
    unit_ids: Vec<String>,
    holders: impl FnOnce(&Team) -> Vec<String>,
) -> Vec<Option<Hex>> {
    let team = Team {
        unit_ids,
        ..Team::default()
    };
    places(catalog, &team, &holders(&team))
}

/// [`arrange`] for a team with its +1 traits. Without any `holders`, cost alone says who matters most.
pub(crate) fn places(catalog: &Catalog, team: &Team, holders: &[String]) -> Vec<Option<Hex>> {
    let lines = Lines::of(catalog, &team.unit_ids, holders);
    let ids = team.unit_ids.iter().map(String::as_str);
    let summon = summoned(catalog, ids, &team.bonus_traits).any(|s| !s.empowers_adjacent);
    let (front, second) = lines.front_and_second(summon);
    let front_cols = front_cols(front.len(), summon);
    let second_cols = second_cols(&front_cols);

    let mut taken = Occupancy::default();
    let mut hexes = vec![None; team.unit_ids.len()];
    for (row, units, cols) in [
        (0, front, &front_cols[..]),
        (1, second, &second_cols),
        (3, lines.ranged, &BACK_FILL),
    ] {
        for at in units {
            let mut own = cols.iter().map(|&col| Hex { row, col });
            let free = own.find(|&hex| taken.is_free(hex));
            hexes[at] = free.or_else(|| taken.auto_hex(row < 2));
            if let Some(hex) = hexes[at] {
                taken.take(hex);
            }
        }
    }
    hexes
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(catalog: &Catalog, names: &[&str]) -> Vec<String> {
        let id = |name: &&str| {
            let unit = catalog.units.iter().find(|u| u.name == **name);
            unit.unwrap_or_else(|| panic!("no {name}")).id.clone()
        };
        names.iter().map(id).collect()
    }

    /// Each row of the board, front first: a unit's name where it stands.
    fn rows(names: &[&str], holders: &[&str]) -> [String; 4] {
        let catalog = Catalog::bundled();
        let team = Team {
            unit_ids: ids(&catalog, names),
            ..Team::default()
        };
        let hexes = places(&catalog, &team, &ids(&catalog, holders));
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
    fn main_tanks_take_the_ends_and_the_best_melee_carry_a_flank() {
        let team = [
            "Aurora", "Bard", "Pyke", "Alistar", "Locke", "Mel", "Swain", "Galio",
        ];
        // The middle is the Infernal Idol's.
        let stand = [
            ". Alistar Galio . Locke Swain .",
            ". . . . . Pyke .",
            ". . . . . . .",
            "Aurora Mel . . . . Bard",
        ];
        assert_eq!(
            rows(&team, &["Aurora", "Bard", "Pyke", "Alistar", "Locke"]),
            stand
        );
    }

    #[test]
    fn a_build_counts_for_more_than_cost() {
        let team = [
            "Jax",
            "Vi",
            "Seraphine",
            "Leona",
            "K'Sante",
            "Nasus",
            "Kennen",
            "Lillia",
        ];
        let [front, second, ..] = rows(&team, &["Jax", "Nasus", "Seraphine"]);
        assert_eq!(front, ". Nasus K'Sante Kennen Lillia Leona .");
        assert_eq!(second, "Vi . . . . Jax .");
        let [front, second, ..] = rows(&team, &[]);
        assert_eq!(front, ". Leona Nasus Kennen Lillia K'Sante .");
        assert_eq!(second, "Jax . . . . Vi .");
    }

    #[test]
    fn an_even_front_row_leaves_the_middle_free() {
        let team = ["Jinx", "Smeech", "Shyvana", "Braum", "Galio", "Annie"];
        let [front, second, ..] = rows(&team, &["Jinx", "Smeech", "Shyvana"]);
        assert_eq!(front, ". Shyvana Galio . Annie Braum .");
        assert_eq!(second, ". . . . . Smeech .");
    }

    #[test]
    fn melee_carries_stand_in_front_of_a_team_short_of_tanks() {
        let [front, second, ..] = rows(&["Yasuo", "Viego", "Jinx", "Galio"], &["Yasuo"]);
        assert_eq!(front, ". . Galio Viego Yasuo . .");
        assert_eq!(second, ". . . . . . .");
    }

    #[test]
    fn a_team_stands_as_players_stand_it() {
        let team = [
            "Kayle", "Jinx", "Graves", "Yasuo", "Lux", "Garen", "Leona", "Viego", "Galio", "Jax",
        ];
        let stand = [
            ". Garen Galio Jax Viego Leona .",
            "Graves . . . . Yasuo .",
            ". . . . . . .",
            "Kayle Lux . . . . Jinx",
        ];
        assert_eq!(rows(&team, &[]), stand);
    }

    fn stand(catalog: &Catalog, unit_ids: &[String]) -> Vec<Option<Hex>> {
        let team = Team {
            unit_ids: unit_ids.to_vec(),
            ..Team::default()
        };
        places(catalog, &team, &[])
    }

    #[test]
    fn the_order_of_the_list_only_ranks_units_of_a_kind() {
        let catalog = Catalog::bundled();
        let ids: Vec<String> = catalog.units.iter().take(9).map(|u| u.id.clone()).collect();
        let mut placed: Vec<_> = ids.iter().zip(stand(&catalog, &ids)).collect();
        // Tanks last instead of wherever they were.
        let mut other = ids.clone();
        other.sort_by_key(|id| catalog.unit(id).unwrap().role == Role::Tank);
        let mut again: Vec<_> = other.iter().zip(stand(&catalog, &other)).collect();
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
        let hexes = stand(&catalog, &ids);
        assert_eq!(hexes.len(), 30);
        assert_eq!(hexes[3], None);
        let mut stood: Vec<_> = hexes.iter().flatten().map(|h| (h.row, h.col)).collect();
        stood.sort_unstable();
        stood.dedup();
        assert_eq!(stood.len(), 28);
    }
}
