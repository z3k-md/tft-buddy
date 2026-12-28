//! What finishes a champion's build.

use std::collections::BTreeMap;

use super::super::Boards;
use super::super::items::{SLOTS, distinct};
use super::super::numbers::{CompNo, ItemNo};
use super::super::tally::{Delta, Finish, Tally};
use super::NextItem;
use super::carries::Holder;

/// How far one more item usually moves a comp's placement (a standard deviation).
const ITEM_SPREAD: f64 = 0.2;
/// How far an item's worth to a champion usually differs from one comp to another.
const COMP_SPREAD: f64 = 0.1;
/// Fewest finished builds of a champion in a comp for the comp's own numbers to stand for it.
const MIN_BUILDS: u32 = 300;
/// The share of builds a next item needs, and the fewest of them.
const MIN_USE: f64 = 0.04;
const MIN_USES: u32 = 25;

/// The finished builds around what some holders have: a holder with three items has none.
pub(super) struct NextItems {
    /// By champion number.
    asks: Vec<Vec<Ask>>,
}

/// Items on a champion whose next one is asked for.
struct Ask {
    items: Vec<ItemNo>,
    /// Its finished builds in any comp, and in each comp that asks.
    anywhere: Builds,
    in_comp: BTreeMap<CompNo, Builds>,
}

/// Finished builds holding some items: all of them, and those with each other item.
#[derive(Default)]
struct Builds {
    all: Tally,
    with: BTreeMap<ItemNo, Tally>,
}

impl Builds {
    fn add(&mut self, others: &[ItemNo], finish: Finish) {
        self.all.add(finish);
        for item in distinct(others) {
            self.with.entry(item).or_default().add(finish);
        }
    }

    /// The builds with an item against those with something else.
    fn worth(&self, item: ItemNo) -> Option<Delta> {
        self.with.get(&item)?.against_rest(&self.all)
    }
}

impl NextItems {
    /// Adds the builds up in one pass over the boards.
    pub fn new<'a>(boards: &Boards, holders: impl Iterator<Item = (CompNo, &'a Holder)>) -> Self {
        let mut asks: Vec<Vec<Ask>> = Vec::new();
        asks.resize_with(256, Vec::new);
        for (comp, holder) in holders.filter(|(_, h)| h.items.len() < SLOTS) {
            let asks = &mut asks[usize::from(holder.unit.0)];
            let known = asks.iter().position(|a| a.items == holder.items);
            let at = known.unwrap_or_else(|| {
                asks.push(Ask {
                    items: holder.items.clone(),
                    anywhere: Builds::default(),
                    in_comp: BTreeMap::new(),
                });
                asks.len() - 1
            });
            asks[at].in_comp.insert(comp, Builds::default());
        }
        if asks.iter().all(Vec::is_empty) {
            return Self { asks };
        }
        for b in boards.all() {
            for (unit, on) in boards.copies_of(b) {
                let asks = &mut asks[usize::from(unit.0)];
                if asks.is_empty() || !boards.finished(on) {
                    continue;
                }
                for ask in asks {
                    let Some(others) = without(on, &ask.items) else {
                        continue;
                    };
                    if !others.iter().all(|&i| boards.kind(i).completed) {
                        continue;
                    }
                    ask.anywhere.add(&others, boards.finish(b));
                    if let Some(own) = boards.comp_of(b).and_then(|c| ask.in_comp.get_mut(&c)) {
                        own.add(&others, boards.finish(b));
                    }
                }
            }
        }
        Self { asks }
    }

    fn ask(&self, holder: &Holder) -> Option<&Ask> {
        let asks = &self.asks[usize::from(holder.unit.0)];
        asks.iter().find(|a| a.items == holder.items)
    }

    /// How many finished builds the comp has around the holder's items.
    pub fn builds(&self, comp: CompNo, holder: &Holder) -> u32 {
        self.ask(holder)
            .map_or(0, |a| a.in_comp[&comp].all.boards())
    }

    /// What finishes the holder's build in the comp, best first. An item's worth in the comp is read
    /// with its worth to the champion anywhere, which counts for more the fewer builds the comp has.
    pub fn best(&self, boards: &Boards, comp: CompNo, holder: &Holder) -> Vec<NextItem> {
        let Some(Ask {
            anywhere, in_comp, ..
        }) = self.ask(holder)
        else {
            return Vec::new();
        };
        let own = Some(&in_comp[&comp]).filter(|own| own.all.boards() >= MIN_BUILDS);
        let builds = own.unwrap_or(anywhere);
        let next = builds.with.iter().filter_map(|(&item, with)| {
            let uses = with.boards();
            let used = f64::from(uses) / f64::from(builds.all.boards());
            if uses < MIN_USES || used < MIN_USE {
                return None;
            }
            let usual = anywhere.worth(item).map_or(0.0, |d| d.shrunk(ITEM_SPREAD));
            let here = own.and_then(|own| own.worth(item));
            Some(NextItem {
                item_id: boards.item_id(item).to_owned(),
                delta: here.map_or(usual, |d| d.shrunk_towards(usual, COMP_SPREAD)),
                used,
            })
        });
        let mut next: Vec<NextItem> = next.collect();
        next.sort_by(|a, b| a.delta.total_cmp(&b.delta));
        next
    }
}

/// `items` without the copies in `held`; `None` when one isn't there.
fn without(items: &[ItemNo], held: &[ItemNo]) -> Option<Vec<ItemNo>> {
    let mut rest = items.to_vec();
    for item in held {
        rest.swap_remove(rest.iter().position(|i| i == item)?);
    }
    Some(rest)
}
