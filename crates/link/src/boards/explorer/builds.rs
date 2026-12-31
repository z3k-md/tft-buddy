//! A champion's builds on a set of boards.
//!
//! A build is one of hundreds, so the best by its own numbers is mostly luck. Its estimate starts
//! from what its three items add on that champion, all items worked out together: those usually held
//! together share the credit, and one that only comes with the good ones gets none. It is then moved
//! by how the build itself did. Builds compare with the champion's others there, at the same star
//! and level.

use std::collections::BTreeMap;
use std::sync::{Arc, PoisonError};

use super::super::items::{SLOTS, distinct};
use super::super::numbers::ItemNo;
use super::super::{Boards, UnitCopy};
use super::index::ItemWorth;
use super::levels::Levels;
use super::sets::{Atom, PART, Set, Starred, pulled};
use super::{Build, ItemOn, Radiants, UnitBuilds, rounded};

/// How many boards an item's own effect, a build's items and all glove holders are weighed as.
/// Measured on half the ranked boards against the other half.
const ITEM: f64 = 200.0;
const BUILD: f64 = 690.0;
const GLOVES: f64 = 90.0;
/// Times over the items until what each adds settles.
const ROUNDS: usize = 20;
/// Stars, and levels up to 6, 7, 8 and from 9.
const CUTS: usize = 16;
/// The share of the builds a build, an item and Thief's Gloves need to be listed.
const MIN_BUILD: f64 = 0.015;
const MIN_ITEM: f64 = 0.04;
const MIN_GLOVES: f64 = 0.05;
/// Fewest builds with an artifact or a radiant to list it. On fewer, how they rank in one region's
/// games says little about another's.
const MIN_SPECIAL: f64 = 50.0;

/// Boards with a build, their parts added up, and how many at each star and level.
#[derive(Clone)]
struct Made {
    items: Vec<ItemNo>,
    n: f64,
    comp: f64,
    own: f64,
    cuts: [f64; CUTS],
}

impl Made {
    fn new(items: Vec<ItemNo>) -> Self {
        let (n, comp, own, cuts) = (0.0, 0.0, 0.0, [0.0; CUTS]);
        Self {
            items,
            n,
            comp,
            own,
            cuts,
        }
    }

    fn add(&mut self, cut: usize, comp: f64, own: f64) {
        self.n += 1.0;
        self.comp += comp;
        self.own += own;
        self.cuts[cut] += 1.0;
    }

    fn times(&self, item: ItemNo) -> f64 {
        self.items.iter().filter(|i| **i == item).count() as f64
    }

    /// Takes out what its stars and levels gave it.
    fn even(&mut self, comp: &[f64; CUTS], own: &[f64; CUTS]) {
        for (cut, n) in self.cuts.iter().enumerate() {
            self.comp -= n * comp[cut];
            self.own -= n * own[cut];
        }
    }
}

/// A champion's finished builds, star and level evened out.
struct Fitted {
    each: Vec<Made>,
    gloves: Option<Made>,
    /// All of them.
    n: f64,
    /// The own part and the comps' of the usual build.
    usual: f64,
    comp: f64,
    /// By item number, what it adds.
    worth: Vec<f64>,
}

impl Fitted {
    /// What the build averages.
    fn average(&self, build: &Made) -> f64 {
        let items = build.items.iter().map(|i| self.worth[usize::from(i.0)]);
        let prior = self.usual + items.sum::<f64>();
        build.comp / build.n + pulled(build.own / build.n, prior, build.n, BUILD)
    }

    /// What they all average, as shown.
    fn all(&self) -> Option<f64> {
        rounded(Some(self.comp + self.usual))
    }
}

/// How each star and level differs from all of them, less the fewer boards it has.
fn cut_effects(all: &Made, sums: &[f64; CUTS]) -> [f64; CUTS] {
    let mean = sums.iter().sum::<f64>() / all.n;
    std::array::from_fn(|cut| match all.cuts[cut] {
        0.0 => 0.0,
        n => pulled(sums[cut] / n, mean, n, PART) - mean,
    })
}

/// What each item adds to these builds, each moved towards `from`.
fn worth(each: &[Made], usual: f64, from: &[f64]) -> Vec<f64> {
    let mut worth = from.to_vec();
    let mut with: Vec<Vec<(usize, f64)>> = vec![Vec::new(); from.len()];
    for (at, build) in each.iter().enumerate() {
        for item in distinct(&build.items) {
            with[usize::from(item.0)].push((at, build.times(item)));
        }
    }
    let sum = |b: &Made| -> f64 { b.items.iter().map(|i| from[usize::from(i.0)]).sum() };
    let mut left: Vec<f64> = each.iter().map(|b| b.own / b.n - usual - sum(b)).collect();
    for _ in 0..ROUNDS {
        for (item, with) in with.iter().enumerate().filter(|(_, with)| !with.is_empty()) {
            let (mut sum, mut weight) = (ITEM * from[item], ITEM);
            for &(at, times) in with {
                sum += times * each[at].n * (left[at] + times * worth[item]);
                weight += times * times * each[at].n;
            }
            let step = sum / weight - worth[item];
            worth[item] += step;
            for &(at, times) in with {
                left[at] -= times * step;
            }
        }
    }
    worth
}

impl Boards {
    fn fitted(&self, set: &Set, asked: Starred, from: &[f64]) -> Option<Fitted> {
        let mut each: BTreeMap<[ItemNo; SLOTS], Made> = BTreeMap::new();
        let mut gloves: Option<Made> = None;
        let mut all = Made::new(Vec::new());
        let (mut comp_cuts, mut own_cuts) = ([0.0; CUTS], [0.0; CUTS]);
        // As the whole set was counted, so that the builds add up to it.
        let shift = set.rest - set.sum.own / set.len() as f64;
        for &b in &set.boards {
            let copies = self.copies_of(b);
            let theirs =
                |c: &UnitCopy| c.unit == asked.unit && asked.fits(c.star) && self.finished(c.items);
            for UnitCopy { star, items, .. } in copies.filter(theirs) {
                let level = self.level(b).clamp(6, 9) - 6;
                let cut = usize::from((star & 3) * 4 + level);
                let (comp, own) = self.explorer.parts(&set.from, b);
                let own = own + shift;
                all.add(cut, comp, own);
                comp_cuts[cut] += comp;
                own_cuts[cut] += own;
                let made = match <[ItemNo; SLOTS]>::try_from(items) {
                    Ok(mut build) => {
                        build.sort_unstable();
                        let new = || Made::new(build.to_vec());
                        each.entry(build).or_insert_with(new)
                    }
                    Err(_) => gloves.get_or_insert_with(|| Made::new(items.to_vec())),
                };
                made.add(cut, comp, own);
            }
        }
        if all.n == 0.0 {
            return None;
        }
        let comp = cut_effects(&all, &comp_cuts);
        let own = cut_effects(&all, &own_cuts);
        let mut each: Vec<Made> = each.into_values().collect();
        each.iter_mut()
            .chain(&mut gloves)
            .for_each(|m| m.even(&comp, &own));
        let built: f64 = each.iter().map(|m| m.n).sum();
        let sum: f64 = each.iter().map(|m| m.own).sum();
        let usual = pulled(sum / built.max(1.0), set.rest, built, PART);
        let comps: f64 = each.iter().chain(&gloves).map(|m| m.comp).sum();
        Some(Fitted {
            worth: worth(&each, usual, from),
            comp: comps / all.n,
            n: all.n,
            each,
            gloves,
            usual,
        })
    }

    /// What each item adds on a champion, whatever else is on the board.
    fn item_worth(&self, asked: Starred) -> ItemWorth {
        let kept = || {
            let kept = self.explorer.item_worth.lock();
            kept.unwrap_or_else(PoisonError::into_inner)
        };
        if let Some(worth) = kept().get(&asked) {
            return worth.clone();
        }
        let nothing = vec![0.0; self.columns.items.len()];
        let set = self.set(Levels::default(), &[Atom::Unit(asked)]);
        let fitted = self.fitted(&set, asked, &nothing);
        let worth = Arc::new(fitted.map_or(nothing, |f| f.worth));
        kept().insert(asked, worth.clone());
        worth
    }

    /// A champion's `top` builds on the set's boards, best first. `with`: items typed too, which a
    /// build must hold when they're usually on this champion.
    pub(super) fn builds_of(
        &self,
        set: &Set,
        asked: Starred,
        with: &[ItemNo],
        top: usize,
    ) -> Option<UnitBuilds> {
        let fitted = self.fitted(set, asked, &self.prior(set, asked))?;
        if fitted.n < 8.0 {
            return None;
        }
        let built: f64 = fitted.each.iter().map(|m| m.n).sum();
        let held = |item: ItemNo| -> f64 {
            let with = fitted.each.iter().filter(|m| m.items.contains(&item));
            with.map(|m| m.n).sum()
        };
        let quarter = set.len() as f64 / 4.0;
        let must: Vec<ItemNo> = with
            .iter()
            .copied()
            .filter(|&i| held(i) >= quarter)
            .collect();
        let completed = |item: ItemNo| self.kind(item).completed;
        let shown = |build: &Made, average: f64| Build {
            item_ids: self.item_ids(&build.items),
            average: (average * 100.0).round() / 100.0,
            boards: build.n as u32,
        };

        let gloves = fitted
            .gloves
            .as_ref()
            .filter(|g| must.is_empty() && g.n >= 20.0 && g.n >= MIN_GLOVES * fitted.n);
        let gloves = gloves.map(|g| {
            let own = pulled(g.own / g.n, fitted.usual, g.n, GLOVES);
            shown(g, g.comp / g.n + own)
        });
        let floor = (MIN_BUILD * built).clamp(8.0, 60.0);
        let mut builds: Vec<Build> = fitted
            .each
            .iter()
            .filter(|m| m.n >= floor && must.iter().all(|i| m.items.contains(i)))
            .filter(|m| m.items.iter().all(|&i| completed(i)))
            .map(|m| shown(m, fitted.average(m)))
            .collect();
        let best_first = |builds: &mut Vec<Build>| {
            builds.sort_by(|a, b| {
                a.average
                    .total_cmp(&b.average)
                    .then(b.boards.cmp(&a.boards))
            });
        };
        best_first(&mut builds);
        builds.truncate(top - usize::from(gloves.is_some()));
        builds.extend(gloves);
        best_first(&mut builds);
        if builds.is_empty() {
            return None;
        }

        let floor = (MIN_ITEM * built).max(20.0);
        let items = self.items_on(&fitted, |i, n| {
            completed(i) && !with.contains(&i) && n >= floor
        });
        let artifacts = self.items_on(&fitted, |i, n| {
            self.kind(i).artifact && !with.contains(&i) && n >= MIN_SPECIAL
        });
        Some(UnitBuilds {
            unit_id: self.unit_id(asked.unit).to_owned(),
            average: fitted.all(),
            builds,
            items,
            artifacts,
            radiants: self.radiants_of(&fitted),
        })
    }

    pub(super) fn radiants_on(&self, set: &Set, asked: Starred) -> Radiants {
        let fitted = self.fitted(set, asked, &self.prior(set, asked));
        fitted.map_or_else(Radiants::default, |f| self.radiants_of(&f))
    }

    fn radiants_of(&self, fitted: &Fitted) -> Radiants {
        Radiants {
            average: fitted.all(),
            items: self.items_on(fitted, |i, n| self.kind(i).radiant && n >= MIN_SPECIAL),
        }
    }

    /// What the items there are weighed from: how each does on the champion anywhere.
    fn prior(&self, set: &Set, asked: Starred) -> ItemWorth {
        if set.atoms.len() > 1 || set.levels != Levels::default() {
            self.item_worth(asked)
        } else {
            Arc::new(vec![0.0; self.columns.items.len()])
        }
    }

    /// What every build with an item averages, best first, for those `listed` by how many there are.
    fn items_on(&self, fitted: &Fitted, listed: impl Fn(ItemNo, f64) -> bool) -> Vec<ItemOn> {
        let mut on = vec![(0.0, 0.0); fitted.worth.len()];
        for m in &fitted.each {
            let average = fitted.average(m);
            for item in distinct(&m.items) {
                let (n, sum) = &mut on[usize::from(item.0)];
                *n += m.n;
                *sum += m.n * average;
            }
        }
        let mut items: Vec<ItemOn> = (0u8..)
            .map(ItemNo)
            .zip(on)
            .filter(|&(i, (n, _))| listed(i, n))
            .map(|(i, (n, sum))| ItemOn {
                item_id: self.item_id(i).to_owned(),
                average: (sum / n * 100.0).round() / 100.0,
                boards: n as u32,
            })
            .collect();
        items.sort_by(|a, b| a.average.total_cmp(&b.average));
        items
    }
}
