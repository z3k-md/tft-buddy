//! The player list as the state knows it: each place's row on its own, so one a panel covers is
//! held while the rest go on being read.
//!
//! Players trade places as they lose HP. Who stands in a row is known by their `id`
//! ([`super::Opponents`]), so a held row stops being a player's as soon as they're seen in another
//! place. A row whose name is covered has no `id`, and says who it is only as far as its HP does:
//! a held player never goes beside an HP they weren't read with.

use crate::known::{Known, Sight};
use crate::layout::PLAYER_SLOTS;
use crate::rules;
use crate::state::{Field, Player};

/// Each place's row, first place first.
pub type Standings = [Known<Player>; PLAYER_SLOTS];

/// Takes in a read of the list in a cut captured at `t_ms`: `None` when it wasn't on screen. Says
/// whether it left any row in doubt.
pub(crate) fn read(rows: &mut Standings, read: Option<Vec<Player>>, t_ms: u64) -> bool {
    let read = read.unwrap_or_default();
    leave(rows, &read);
    let mut doubt = false;
    for (slot, row) in rows.iter_mut().enumerate() {
        let new = read.iter().find(|p| p.slot == slot);
        doubt |= match (new, &row.value) {
            (None, _) => row.read(None, t_ms, &rules::PLAYER),
            // A place's HP without its number is the last one read.
            (Some(Player { hp: None, .. }), Some(_)) => {
                row.lost(Sight::Unreadable, String::new());
                false
            }
            (Some(new), held) => {
                let new = with_player(new.clone(), held.as_ref());
                row.read(Some(Field::new("", Some(new))), t_ms, &rules::PLAYER)
            }
        };
    }
    doubt
}

/// Whoever `read` shows in one place has left every other: a row held for them there is someone's
/// it doesn't know.
fn leave(rows: &mut Standings, read: &[Player]) {
    for (slot, row) in rows.iter_mut().enumerate() {
        let Some(held) = &mut row.value else { continue };
        let moved = |p: &Player| p.slot != slot && ((held.you && p.you) || same_id(held, p));
        if read.iter().any(moved) {
            (held.name, held.id, held.you) = (None, None, false);
        }
    }
}

fn same_id(a: &Player, b: &Player) -> bool {
    a.id.is_some() && a.id == b.id
}

/// A row whose name is covered, with the player held for its place if nothing else about the
/// row changed.
fn with_player(mut new: Player, held: Option<&Player>) -> Player {
    if new.name.is_none()
        && let Some(held) = held.filter(|h| h.hp == new.hp && h.you == new.you)
        && (new.id.is_none() || same_id(&new, held))
    {
        (new.name, new.id) = (held.name.clone(), held.id);
    }
    new
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(slot: usize, name: Option<&str>, hp: Option<u32>) -> Player {
        Player {
            slot,
            name: name.map(String::from),
            hp,
            you: false,
            id: None,
        }
    }

    /// The row of the player `id`.
    fn known(slot: usize, id: u32, hp: u32) -> Player {
        let name = ["Moonpie", "Vexing", "Tidepool"][id as usize];
        Player {
            id: Some(id),
            ..row(slot, Some(name), Some(hp))
        }
    }

    #[test]
    fn a_player_seen_in_another_place_leaves_the_one_held_for_them() {
        let mut rows = Standings::default();
        let list = vec![known(0, 0, 90), known(1, 1, 80), known(2, 2, 70)];
        read(&mut rows, Some(list), 10);
        // The first falls to second, and a panel covers the row they left.
        read(&mut rows, Some(vec![known(1, 0, 75), known(2, 2, 70)]), 20);
        assert_eq!(shown(&rows, 0), (None, Some(90), Sight::Hidden));
        assert_eq!(shown(&rows, 1), (Some("Moonpie"), Some(75), Sight::Seen));
        // Their own place is still theirs.
        assert_eq!(shown(&rows, 2), (Some("Tidepool"), Some(70), Sight::Seen));
    }

    #[test]
    fn a_covered_name_keeps_its_player() {
        let mut rows = Standings::default();
        read(&mut rows, Some(vec![known(0, 1, 90)]), 10);
        read(&mut rows, Some(vec![row(0, None, Some(90))]), 20);
        assert_eq!(rows[0].value, Some(known(0, 1, 90)));
        // Someone else whose name isn't known yet isn't them.
        let stranger = Player {
            id: Some(2),
            ..row(0, None, Some(90))
        };
        read(&mut rows, Some(vec![stranger.clone()]), 30);
        assert_eq!(rows[0].value, Some(stranger));
    }

    fn shown(rows: &Standings, slot: usize) -> (Option<&str>, Option<u32>, Sight) {
        let v = rows[slot].value.as_ref();
        (
            v.and_then(|p| p.name.as_deref()),
            v.and_then(|p| p.hp),
            rows[slot].sight,
        )
    }

    #[test]
    fn a_covered_row_is_held_while_the_rest_are_read() {
        let mut rows = Standings::default();
        let list = vec![row(0, Some("a"), Some(90)), row(1, Some("b"), Some(80))];
        read(&mut rows, Some(list), 10);
        read(&mut rows, Some(vec![row(0, Some("a"), Some(85))]), 20);
        assert_eq!(shown(&rows, 0), (Some("a"), Some(85), Sight::Seen));
        assert_eq!(shown(&rows, 1), (Some("b"), Some(80), Sight::Hidden));
        assert_eq!(rows[1].confirmed_ms, 10);
        // The whole list off screen holds every row.
        read(&mut rows, None, 30);
        assert_eq!(shown(&rows, 0), (Some("a"), Some(85), Sight::Hidden));
        assert_eq!(shown(&rows, 2), (None, None, Sight::Hidden));
    }

    #[test]
    fn a_name_is_held_only_beside_the_hp_it_was_read_with() {
        let mut rows = Standings::default();
        read(&mut rows, Some(vec![row(0, Some("a"), Some(90))]), 10);
        read(&mut rows, Some(vec![row(0, None, Some(90))]), 20);
        assert_eq!(shown(&rows, 0), (Some("a"), Some(90), Sight::Seen));
        assert_eq!(rows[0].changed_ms, 10);
        // Another HP may be another player's.
        read(&mut rows, Some(vec![row(0, None, Some(84))]), 30);
        assert_eq!(shown(&rows, 0), (None, Some(84), Sight::Seen));
    }

    #[test]
    fn a_row_without_its_hp_changes_nothing() {
        let mut rows = Standings::default();
        // Better than nothing at first.
        read(&mut rows, Some(vec![row(0, Some("a"), None)]), 10);
        assert_eq!(shown(&rows, 0), (Some("a"), None, Sight::Seen));
        read(&mut rows, Some(vec![row(0, Some("a"), Some(90))]), 20);
        read(&mut rows, Some(vec![row(0, Some("b"), None)]), 30);
        assert_eq!(shown(&rows, 0), (Some("a"), Some(90), Sight::Unreadable));
    }

    #[test]
    fn hp_that_rises_takes_a_second_read() {
        let mut rows = Standings::default();
        // A flame over the last digit, trusted first.
        read(&mut rows, Some(vec![row(0, Some("a"), Some(10))]), 10);
        assert!(read(
            &mut rows,
            Some(vec![row(0, Some("a"), Some(100))]),
            20
        ));
        assert_eq!(shown(&rows, 0), (Some("a"), Some(10), Sight::Doubted));
        assert!(!read(
            &mut rows,
            Some(vec![row(0, Some("a"), Some(100))]),
            30
        ));
        assert_eq!(shown(&rows, 0), (Some("a"), Some(100), Sight::Seen));
    }
}
