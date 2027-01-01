//! A champion's builds on a set of boards.
//!
//! A build is one of hundreds, so the best by its own numbers is mostly luck. Its estimate starts
//! from what its three items add on that champion, all items worked out together: those usually held
//! together share the credit, and one that only comes with the good ones gets none. It is then moved
//! by how the build itself did. Builds compare with the champion's others there, at the same star
//! and level.
//!
//! So a list can be shown from a few dozen boards. The pack's ([`crate::Builds`]) has every game's to
//! go by, and a breakdown's picks one of the most played.

use std::collections::BTreeMap;
use std::sync::Arc;

use super::super::items::{SLOTS, distinct};
use super::super::numbers::{ItemNo, UnitNo};
use super::super::{Boards, Levels, UnitCopy};
use super::atom::{Atom, Starred};
use super::estimate::{PART, pulled};
use super::score::{Score, Sum};
use super::sets::Set;
use super::{Build, ItemOn, UnitBuilds, rounded};

/// How many boards an item's own effect, a build's items and all glove holders are weighed as.
/// Measured on half the ranked boards against the other half.
const ITEM: f64 = 200.0;
const BUILD: f64 = 690.0;
const GLOVES: f64 = 90.0;
/// Times over the items until what each adds settles.
const ROUNDS: usize = 20;
/// Four stars by four levels: [`cut`].
const CUTS: usize = 16;
const LISTED: usize = 5;
/// Fewest builds to say anything of a champion's, and to list an item or Thief's Gloves.
const MIN_BUILDS: f64 = 8.0;
const MIN_LISTED: f64 = 20.0;
/// As many of one build list it, however small a share of them all that is.
const MANY_ALIKE: f64 = 60.0;
/// The share of the builds a build, an item and Thief's Gloves need to be listed.
const BUILD_SHARE: f64 = 0.015;
pub(super) const ITEM_SHARE: f64 = 0.04;
const GLOVES_SHARE: f64 = 0.05;
/// The share of the boards that hold an item typed on a champion for its builds to need it.
const USUAL_SHARE: f64 = 0.25;

/// Where builds at a star and level are counted: by star, four first, then by level, up to 6, 7, 8
/// and from 9.
fn cut(star: u8, level: u8) -> usize {
    usize::from(star % 4 * 4 + level.clamp(6, 9) - 6)
}

/// Boards with a build, their scores added up, and how many at each star and level.
#[derive(Default)]
struct Made {
    items: Vec<ItemNo>,
    n: f64,
    comp: f64,
    own: f64,
    cuts: [f64; CUTS],
}

impl Made {
    fn new(items: &[ItemNo]) -> Self {
        Self {
            items: items.to_vec(),
            ..Self::default()
        }
    }

    fn add(&mut self, cut: usize, score: Score) {
        self.n += 1.0;
        self.comp += score.comp;
        self.own += score.own;
        self.cuts[cut] += 1.0;
    }

    fn times(&self, item: ItemNo) -> f64 {
        self.items.iter().filter(|i| **i == item).count() as f64
    }

    /// Takes out what its stars and levels gave it.
    fn even(&mut self, effects: &[Score; CUTS]) {
        for (n, effect) in self.cuts.iter().zip(effects) {
            self.comp -= n * effect.comp;
            self.own -= n * effect.own;
        }
    }
}

/// A champion's finished builds, star and level evened out.
pub(super) struct Fitted {
    each: Vec<Made>,
    /// Thief's Gloves, plain and radiant apart.
    gloves: Vec<Made>,
    /// The own part and the comps' of the usual build.
    usual: f64,
    comp: f64,
    /// By item number, what it adds.
    worth: Vec<f64>,
}

impl Fitted {
    fn all(&self) -> impl Iterator<Item = &Made> {
        self.each.iter().chain(&self.gloves)
    }

    pub fn average(&self) -> f64 {
        rounded(self.comp + self.usual)
    }

    fn average_of(&self, build: &Made) -> f64 {
        let (prior, by) = if build.items.len() < SLOTS {
            (self.usual, GLOVES)
        } else {
            let items = build.items.iter().map(|i| self.worth[usize::from(i.0)]);
            (self.usual + items.sum::<f64>(), BUILD)
        };
        build.comp / build.n + pulled(build.own / build.n, prior, build.n, by)
    }

    /// The builds that `are` so.
    pub fn some(&self, are: impl Fn(&[ItemNo]) -> bool) -> Portion {
        let mut some = Portion::default();
        for build in self.all().filter(|m| are(&m.items)) {
            some.add(build.n, self.average_of(build));
        }
        some
    }

    /// Those with each item, by its number.
    pub fn by_item(&self) -> Vec<Portion> {
        let mut on = vec![Portion::default(); self.worth.len()];
        for build in self.all() {
            let average = self.average_of(build);
            for item in distinct(&build.items) {
                on[usize::from(item.0)].add(build.n, average);
            }
        }
        on
    }
}

/// Some of a champion's builds: how many, and what each averages added up.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Portion {
    pub n: f64,
    sum: f64,
}

impl Portion {
    fn add(&mut self, n: f64, average: f64) {
        self.n += n;
        self.sum += n * average;
    }

    /// The rest of `all`, which these are some of.
    pub fn rest_of(self, all: Self) -> Self {
        Self {
            n: all.n - self.n,
            sum: all.sum - self.sum,
        }
    }

    pub fn average(self) -> f64 {
        rounded(self.sum / self.n)
    }
}

/// How each star and level differs from all of them, less the fewer boards it has.
fn cut_effects(cuts: &[Sum; CUTS]) -> [Score; CUTS] {
    let all: f64 = cuts.iter().map(|on| f64::from(on.n)).sum();
    let effect = |on: &Sum, part: fn(&Sum) -> f64| {
        let mean = cuts.iter().map(part).sum::<f64>() / all;
        let n = f64::from(on.n);
        pulled(part(on) / n, mean, n, PART) - mean
    };
    std::array::from_fn(|cut| match &cuts[cut] {
        Sum { n: 0, .. } => Score::default(),
        on => Score {
            comp: effect(on, |on| on.comp),
            own: effect(on, |on| on.own),
        },
    })
}

/// Whether `on` has every one of `items`, which are in order: one that's there twice, twice.
pub(super) fn has_all(on: &[ItemNo], items: &[ItemNo]) -> bool {
    items.chunk_by(|a, b| a == b).all(|same| {
        let times = on.iter().filter(|i| **i == same[0]).count();
        times >= same.len()
    })
}

/// What each item adds to these builds, each moved towards `from`.
fn worth(each: &[Made], usual: f64, from: &[f64]) -> Vec<f64> {
    let mut worth = from.to_vec();
    // By item, the builds that hold it, and how many times.
    let mut with: Vec<Vec<(usize, f64)>> = vec![Vec::new(); from.len()];
    for (at, build) in each.iter().enumerate() {
        for item in distinct(&build.items) {
            with[usize::from(item.0)].push((at, build.times(item)));
        }
    }
    // By build, what its items leave unsaid.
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
    /// The champions with at least `least` finished builds there that have all of `items`.
    pub(super) fn holding_all(&self, set: &Set, items: &[ItemNo], least: u32) -> Vec<UnitNo> {
        let mut builds = vec![0u32; self.columns.units.len()];
        for copy in set.boards.iter().flat_map(|&b| self.copies_of(b)) {
            let fits = self.usual(copy.unit).fits(copy.star);
            if has_all(copy.items, items) && self.finished(copy.items) && fits {
                builds[usize::from(copy.unit.0)] += 1;
            }
        }
        let units = (0u8..).map(UnitNo).zip(builds);
        let enough = units.filter(|&(_, n)| n >= least);
        enough.map(|(unit, _)| unit).collect()
    }

    /// `None` without a finished build.
    pub(super) fn fitted(&self, set: &Set, asked: Starred) -> Option<Fitted> {
        // What the items there are weighed from: how each does on the champion anywhere, or for that
        // itself, nothing.
        let anywhere = set.levels == Levels::default() && set.atoms == [Atom::Unit(asked)];
        let from = if anywhere {
            Arc::new(vec![0.0; self.columns.items.len()])
        } else {
            self.item_worth(asked)
        };
        let mut each: BTreeMap<[ItemNo; SLOTS], Made> = BTreeMap::new();
        let mut gloves: BTreeMap<ItemNo, Made> = BTreeMap::new();
        let mut cuts = [Sum::default(); CUTS];
        // As the whole set was counted, so that the builds add up to it.
        let rest = set.rest();
        let shift = rest - set.sum.own / f64::from(set.sum.n);
        for &b in &set.boards {
            let theirs =
                |c: &UnitCopy| c.unit == asked.unit && asked.fits(c.star) && self.finished(c.items);
            for UnitCopy { star, items, .. } in self.copies_of(b).filter(theirs) {
                let cut = cut(star, self.level(b));
                let mut score = self.score(set, b);
                score.own += shift;
                cuts[cut].add(score);
                let made = if let Ok(mut build) = <[ItemNo; SLOTS]>::try_from(items) {
                    build.sort_unstable();
                    each.entry(build).or_insert_with(|| Made::new(&build))
                } else {
                    gloves.entry(items[0]).or_insert_with(|| Made::new(items))
                };
                made.add(cut, score);
            }
        }
        if each.is_empty() && gloves.is_empty() {
            return None;
        }

        let effects = cut_effects(&cuts);
        let even = |mut made: Made| {
            made.even(&effects);
            made
        };
        let each: Vec<Made> = each.into_values().map(even).collect();
        let gloves: Vec<Made> = gloves.into_values().map(even).collect();
        let built: f64 = each.iter().map(|m| m.n).sum();
        let own: f64 = each.iter().map(|m| m.own).sum();
        let usual = pulled(own / built.max(1.0), rest, built, PART);
        let comps: f64 = each.iter().chain(&gloves).map(|m| m.comp).sum();
        let all: u32 = cuts.iter().map(|on| on.n).sum();
        Some(Fitted {
            worth: worth(&each, usual, &from),
            comp: comps / f64::from(all),
            each,
            gloves,
            usual,
        })
    }

    /// What each item adds on a champion, whatever else is on the board.
    fn item_worth(&self, asked: Starred) -> Arc<Vec<f64>> {
        self.explorer.item_worth.get(asked, |&asked| {
            let set = self.set(Levels::default(), &[Atom::Unit(asked)]);
            let nothing = || vec![0.0; self.columns.items.len()];
            self.fitted(&set, asked).map_or_else(nothing, |f| f.worth)
        })
    }

    /// A champion's builds on the set's boards, best first. `with`: items typed too, but for those on
    /// other champions. A build must hold them when they're usually on this one.
    pub(super) fn builds_of(
        &self,
        set: &Set,
        asked: Starred,
        with: &[ItemNo],
    ) -> Option<UnitBuilds> {
        let fitted = self.fitted(set, asked)?;
        let built: f64 = fitted.each.iter().map(|m| m.n).sum();
        let all: f64 = fitted.all().map(|m| m.n).sum();
        if all < MIN_BUILDS {
            return None;
        }
        let usually_held = |item: &ItemNo| {
            let with = fitted.each.iter().filter(|m| m.items.contains(item));
            with.map(|m| m.n).sum::<f64>() >= USUAL_SHARE * set.len() as f64
        };
        let must: Vec<ItemNo> = with.iter().copied().filter(usually_held).collect();
        let completed = |item: ItemNo| self.about(item).completed;
        let shown = |build: &Made| Build {
            item_ids: self.item_ids(&build.items),
            average: rounded(fitted.average_of(build)),
            boards: build.n as u32,
        };
        let best_first = |builds: &mut Vec<Build>| {
            builds.sort_by(|a, b| {
                let average = a.average.total_cmp(&b.average);
                average.then(b.boards.cmp(&a.boards))
            });
        };

        let floor = (BUILD_SHARE * built).clamp(MIN_BUILDS, MANY_ALIKE);
        let listed = |m: &&Made| {
            let items = &m.items;
            m.n >= floor
                && must.iter().all(|i| items.contains(i))
                && items.iter().all(|&i| completed(i))
        };
        let mut builds: Vec<Build> = fitted.each.iter().filter(listed).map(shown).collect();
        best_first(&mut builds);
        // Thief's Gloves have a place whenever they're played enough.
        let floor = (GLOVES_SHARE * all).max(MIN_LISTED);
        let gloves = fitted.gloves.iter().find(|g| completed(g.items[0]));
        if let Some(gloves) = gloves.filter(|g| must.is_empty() && g.n >= floor) {
            builds.truncate(LISTED - 1);
            builds.push(shown(gloves));
            best_first(&mut builds);
        }
        builds.truncate(LISTED);
        if builds.is_empty() {
            return None;
        }

        let floor = (ITEM_SHARE * built).max(MIN_LISTED);
        let items = self.items_on(&fitted, |i, n| {
            completed(i) && !self.about(i).thiefs_gloves && !with.contains(&i) && n >= floor
        });
        Some(UnitBuilds {
            unit_id: self.unit_id(asked.unit).to_owned(),
            average: Some(fitted.average()),
            builds,
            items,
        })
    }

    /// What every build with an item averages, best first, for those `listed` by how many there are.
    pub(super) fn items_on(
        &self,
        fitted: &Fitted,
        listed: impl Fn(ItemNo, f64) -> bool,
    ) -> Vec<ItemOn> {
        let numbered = (0u8..).map(ItemNo).zip(fitted.by_item());
        let listed = numbered.filter(|&(i, on)| listed(i, on.n));
        let mut items: Vec<ItemOn> = listed
            .map(|(i, on)| ItemOn {
                item_id: self.item_id(i).to_owned(),
                average: on.average(),
                boards: on.n as u32,
            })
            .collect();
        items.sort_by(|a, b| a.average.total_cmp(&b.average));
        items
    }
}
