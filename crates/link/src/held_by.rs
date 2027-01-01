//! Who holds each item, for its tooltip.
//!
//! An item or an emblem has the champions it is on most, not those who place best with it: one
//! somebody gave it a few times says nothing of whom it is for. Artifacts and radiants are offered
//! rather than made, so theirs are whom they do most for ([`crate::Boards::special_holders`]).

use std::cmp::Reverse;
use std::collections::BTreeMap;

use serde::Serialize;
use ts_rs::TS;

use crate::builds::Builds;
use crate::stats::StatsEmblem;

/// The most listed for an item.
pub(crate) const MOST: usize = 5;
/// Fewer copies than this are nobody's habit.
const MIN_COPIES: u32 = 25;

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
pub struct HeldBy {
    pub unit_id: String,
    /// How many copies of the champion held it.
    pub count: u32,
    /// How they placed against the champion's others, as its own items list has it.
    pub delta: f64,
}

/// By item id, first to last.
pub type Holders = BTreeMap<String, Vec<HeldBy>>;

/// Of the pack's craftable items, by everyone's `builds` ([`Builds::all`]), and its emblems.
pub fn holders(builds: &[Builds], emblems: &[StatsEmblem]) -> Holders {
    let mut all = Holders::new();
    for of in builds {
        for row in &of.items {
            all.entry(row.item_ids[0].clone())
                .or_default()
                .push(HeldBy {
                    unit_id: of.unit_id.clone(),
                    count: row.count,
                    delta: row.delta,
                });
        }
    }
    for emblem in emblems {
        let on = emblem.holders.iter().map(|h| HeldBy {
            unit_id: h.unit_id.clone(),
            count: h.count,
            delta: h.delta,
        });
        all.insert(emblem.item_id.clone(), on.collect());
    }
    most(all)
}

/// Each item's usual holders alone; an item without any is left out.
fn most(mut all: Holders) -> Holders {
    for on in all.values_mut() {
        on.retain(|h| h.count >= MIN_COPIES);
        on.sort_by_key(|h| Reverse(h.count));
        on.truncate(MOST);
    }
    all.retain(|_, on| !on.is_empty());
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_usual_holders_come_first_and_a_few_copies_make_none() {
        let on = |counts: &[u32]| -> Vec<HeldBy> {
            let each = counts.iter().map(|&count| HeldBy {
                unit_id: count.to_string(),
                count,
                delta: 0.0,
            });
            each.collect()
        };
        let all = Holders::from([
            ("many".to_owned(), on(&[30, 90, 24, 50, 60, 70, 80])),
            ("few".to_owned(), on(&[24, 3])),
        ]);
        let most = most(all);
        assert_eq!(most.keys().collect::<Vec<_>>(), ["many"]);
        assert_eq!(most["many"], on(&[90, 80, 70, 60, 50]));
    }
}
