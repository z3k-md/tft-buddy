//! The emblems on the player's board ([`emblems`]), worked out from the game's trait list.

use std::collections::BTreeMap;

use buddy_match::TraitCount;
use buddy_set::{Catalog, STAR_COUNTED};

use crate::last_board::FieldedUnit;

/// The rows the game's trait list shows: with more traits than that, some aren't on it.
const LISTED_AT_MOST: usize = 9;

/// The emblems on the player's board, one trait id for each: what the game counts of a trait past
/// the champions with it. `None` when that can't be told: a unit has no name, or the list doesn't
/// fit them, as one of another moment would make emblems of whoever left.
pub fn emblems(
    catalog: &Catalog,
    units: &[FieldedUnit],
    listed: &[TraitCount],
) -> Option<Vec<String>> {
    // The best copy's, known only once every copy's is.
    let mut stars: BTreeMap<&str, Option<u8>> = BTreeMap::new();
    for u in units {
        let best = stars.entry(u.unit_id.as_deref()?).or_insert(u.star);
        *best = best.zip(u.star).map(|(best, star)| best.max(star));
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
    let fits = own
        .iter()
        .all(|(id, &n)| match listed.iter().find(|t| t.trait_id == *id) {
            Some(listed) => listed.count >= n,
            None => listed.len() >= LISTED_AT_MOST || !catalog.has_emblem(id),
        });
    if listed.is_empty() || !fits {
        return None;
    }
    let spare = |t: &TraitCount| {
        let id = &t.trait_id;
        let more = t.count - own.get(id.as_str()).copied().unwrap_or(0);
        let told = catalog.has_emblem(id) && !(unsure && id == STAR_COUNTED);
        std::iter::repeat_n(id.clone(), if told { more.into() } else { 0 })
    };
    Some(listed.iter().flat_map(spare).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plan::Hex;

    const JINX: &str = "DA_Jinx19";
    const LUX: &str = "DA_Lux19";
    const AHRI: &str = "DA_19_Ahri";

    /// A unit at a star level, or at one that wasn't read.
    fn unit(id: &str, star: impl Into<Option<u8>>) -> FieldedUnit {
        FieldedUnit {
            unit_id: Some(id.to_owned()),
            star: star.into(),
            hex: Hex { row: 0, col: 0 },
        }
    }

    fn on_list(trait_id: &str, count: u8) -> TraitCount {
        TraitCount {
            trait_id: trait_id.to_owned(),
            count,
            active: true,
        }
    }

    /// The game's list for one of each of these champions, without an emblem.
    fn list_of(ids: &[&str]) -> Vec<TraitCount> {
        let catalog = Catalog::bundled();
        let mut listed: Vec<TraitCount> = Vec::new();
        for t in ids.iter().flat_map(|id| &catalog.unit(id).unwrap().traits) {
            match listed.iter_mut().find(|on| on.trait_id == *t) {
                Some(on) => on.count += 1,
                None => listed.push(on_list(t, 1)),
            }
        }
        listed
    }

    fn found(units: &[FieldedUnit], listed: &[TraitCount]) -> Option<Vec<String>> {
        emblems(&Catalog::bundled(), units, listed)
    }

    #[test]
    fn champions_alone_have_no_emblem_and_a_copy_counts_for_nothing() {
        let units = [unit(JINX, 1), unit(LUX, 1), unit(LUX, 1)];
        assert_eq!(found(&units, &list_of(&[JINX, LUX])), Some(vec![]));
    }

    #[test]
    fn emblems_are_what_the_list_counts_past_the_champions() {
        let catalog = Catalog::bundled();
        let mut listed = list_of(&[JINX]);
        let other = catalog.traits.iter().map(|t| &t.id).find(|id| {
            let on = listed.iter().any(|on| on.trait_id == **id);
            catalog.has_emblem(id) && *id != STAR_COUNTED && !on
        });
        let other = other.unwrap();
        listed.push(on_list(other, 2));
        let two = Some(vec![other.clone(), other.clone()]);
        assert_eq!(found(&[unit(JINX, 1)], &listed), two);

        // No emblem gives Collab.
        listed.push(on_list("DA_Collab19", 1));
        assert_eq!(found(&[unit(JINX, 1)], &listed), two);
    }

    #[test]
    fn kda_counts_stars_and_tells_of_no_emblem_while_one_is_unread() {
        let mut listed = list_of(&[AHRI]);
        let kda = listed.iter_mut().find(|on| on.trait_id == STAR_COUNTED);
        kda.unwrap().count = 3;
        let one = Some(vec![STAR_COUNTED.to_owned()]);
        assert_eq!(found(&[unit(AHRI, 2)], &listed), one);
        assert_eq!(found(&[unit(AHRI, None)], &listed), Some(vec![]));
        let copies = [unit(AHRI, None), unit(AHRI, 1)];
        assert_eq!(found(&copies, &listed), Some(vec![]));
    }

    #[test]
    fn a_list_that_does_not_fit_the_units_tells_nothing() {
        let units = [unit(JINX, 1), unit(LUX, 1)];
        let mut listed = list_of(&[JINX, LUX]);
        assert_eq!(found(&units, &[]), None);
        assert_eq!(found(&units, &listed[1..]), None, "one trait isn't on it");
        listed[0].count -= 1;
        assert_eq!(found(&units, &listed), None, "one counts too few");
    }

    #[test]
    fn a_unit_without_a_name_tells_nothing() {
        let mut units = [unit(JINX, 1), unit(LUX, 1)];
        units[1].unit_id = None;
        assert_eq!(found(&units, &list_of(&[JINX, LUX])), None);
    }
}
