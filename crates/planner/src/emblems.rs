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

    fn units(ids: &[&str]) -> Vec<FieldedUnit> {
        let on = |(col, id): (u8, &&str)| FieldedUnit {
            unit_id: Some((*id).to_owned()),
            star: Some(1),
            hex: Hex { row: 0, col },
        };
        (0..).zip(ids).map(on).collect()
    }

    fn on_list(trait_id: &str, count: u8) -> TraitCount {
        TraitCount {
            trait_id: trait_id.to_owned(),
            count,
            active: true,
        }
    }

    const JINX: &str = "DA_Jinx19";
    const LUX: &str = "DA_Lux19";

    #[test]
    fn emblems_are_what_the_list_counts_past_the_champions() {
        let catalog = Catalog::bundled();
        let of = |id: &str| catalog.unit(id).unwrap().traits.clone();
        let mut fielded = units(&[JINX, LUX, LUX]);
        // The game's list for one of each, a copy counting for nothing.
        let mut listed: Vec<TraitCount> = Vec::new();
        for t in of(JINX).into_iter().chain(of(LUX)) {
            match listed.iter_mut().find(|on| on.trait_id == t) {
                Some(on) => on.count += 1,
                None => listed.push(on_list(&t, 1)),
            }
        }
        let find =
            |fielded: &[FieldedUnit], listed: &[TraitCount]| emblems(&catalog, fielded, listed);
        assert_eq!(find(&fielded, &listed), Some(vec![]));

        // Two on others, and a trait no emblem gives.
        let other = catalog.traits.iter().find(|t| {
            catalog.has_emblem(&t.id)
                && t.id != STAR_COUNTED
                && listed.iter().all(|on| on.trait_id != t.id)
        });
        let other = other.unwrap().id.clone();
        let mut with = listed.clone();
        with.push(on_list(&other, 2));
        with.push(on_list("DA_Collab19", 1));
        assert_eq!(find(&fielded, &with), Some(vec![other.clone(), other]));

        // K/DA counts stars, and says nothing of emblems while one isn't known.
        let ahri = "DA_19_Ahri";
        let mut kda: Vec<_> = of(ahri).iter().map(|t| on_list(t, 1)).collect();
        let stars = kda.iter_mut().find(|on| on.trait_id == STAR_COUNTED);
        stars.unwrap().count = 3;
        let mut two_star = units(&[ahri]);
        two_star[0].star = Some(2);
        assert_eq!(find(&two_star, &kda), Some(vec![STAR_COUNTED.into()]));
        two_star[0].star = None;
        assert_eq!(find(&two_star, &kda), Some(vec![]));
        // Nor while another copy's is.
        let mut copies = units(&[ahri, ahri]);
        copies[0].star = None;
        assert_eq!(find(&copies, &kda), Some(vec![]));

        // A list of another board, one that lacks a trait, and a unit without a name.
        assert_eq!(find(&fielded, &with[1..]), None);
        with[0].count = 0;
        assert_eq!(find(&fielded, &with), None);
        with[0].count = 1;
        assert_eq!(find(&fielded, &[]), None);
        fielded[2].unit_id = None;
        assert_eq!(find(&fielded, &with), None);
    }
}
