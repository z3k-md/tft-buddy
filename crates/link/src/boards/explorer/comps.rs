//! The comps on a set of boards.

use std::cmp::Reverse;
use std::sync::Arc;

use super::super::Boards;
use super::super::numbers::{BoardNo, CompNo, ItemNo, UnitNo};
use super::atom::Atom;
use super::index::{Step, TraitNo, most};
use super::levels::Levels;
use super::score::Sum;
use super::sets::Set;
use super::terms::Atoms;
use super::{CompGroup, CompRow, MIN_BOARDS, MIN_WITH, TraitStep, rounded};

/// Rows of a search, of one with nothing typed, and of each group with a term less.
const ROWS: usize = 12;
const ALL_ROWS: usize = 60;
const ROWS_WITHOUT: usize = 2;
/// Fewer boards than this with everything, and hardly a comp among them, also show what the comps
/// are with a term less.
const FEW_BOARDS: usize = 300;
/// The most groups with as many terms less.
const WAYS: usize = 2;
/// Fewer comps than this list each of their depths.
const FEW_ROWS: usize = 3;
/// As many as a depth can be: the breakpoints are the server's.
const DEPTHS: usize = 1 << u8::BITS;

/// What the player asked for, as a comp's picture must show it.
pub(super) struct Asked {
    pub steps: Vec<Step>,
    pub items: Vec<AskedItem>,
    pub units: Vec<UnitNo>,
}

#[derive(Clone, Copy)]
pub(super) struct AskedItem {
    pub item: ItemNo,
    /// `None` for whoever holds it.
    pub on: Option<UnitNo>,
}

impl Asked {
    /// `atoms` may be fewer than were typed. The champions typed are `units`, all of them.
    fn of(atoms: &[Atom], units: &[UnitNo]) -> Self {
        let item = |a: &Atom| {
            let on = a.holder();
            a.item().map(|item| AskedItem { item, on })
        };
        let mut items: Vec<AskedItem> = atoms.iter().filter_map(item).collect();
        // Components that can only make one item are as good as that item.
        let made = atoms.iter().find_map(Atom::made);
        if let (Some(&[item]), true) = (made, items.is_empty()) {
            items.push(AskedItem { item, on: None });
        }
        Self {
            steps: atoms.iter().filter_map(Atom::step).collect(),
            items,
            units: units.to_vec(),
        }
    }
}

/// A comp at one depth of its own trait.
struct Row {
    comp: CompNo,
    depth: u8,
    /// The depth most of its boards go to.
    usual: bool,
    boards: Vec<BoardNo>,
    sum: Sum,
}

/// Fewest of `n` boards for a comp to be listed: a tenth of few, a hundredth of many. 40 are enough
/// until they're less than that hundredth, and 300 always are.
fn fewest_of(n: usize) -> f64 {
    let n = n as f64;
    let (few, many) = ((0.1 * n).min(40.0), (0.01 * n).min(300.0));
    few.max(many).max(f64::from(MIN_BOARDS))
}

impl Boards {
    /// The comps with all of the terms, and when those are hardly any, with fewer of them.
    pub(super) fn comp_groups(&self, set: &Set, atoms: &Atoms) -> Vec<CompGroup> {
        let units: Vec<UnitNo> = atoms.units().iter().map(|u| u.unit).collect();
        let asked = Asked::of(&atoms.all, &units);
        let typed = atoms.all.len();
        let mut groups = Vec::new();
        let rows = self.comp_rows(set, &asked, if typed == 0 { ALL_ROWS } else { ROWS });
        let hardly_any = rows.len() < 2 && set.len() < FEW_BOARDS && typed > 1;
        if !rows.is_empty() {
            groups.push(CompGroup {
                without: vec![],
                average: set.shown_average(),
                rows,
            });
        }
        if hardly_any {
            let most = if groups.is_empty() { typed - 1 } else { 1 };
            let mut less = (1..=most).map(|n| self.groups_without(set.levels, atoms, n, &units));
            groups.extend(less.find(|g| !g.is_empty()).unwrap_or_default());
        }
        groups
    }

    /// The comps with `n` terms left out, in the ways to that keep the most boards.
    fn groups_without(
        &self,
        levels: Levels,
        atoms: &Atoms,
        n: usize,
        units: &[UnitNo],
    ) -> Vec<CompGroup> {
        let all = atoms.all.len();
        let mut ways: Vec<(Vec<usize>, Arc<Set>)> = (1u32..1 << all)
            .filter(|bits| bits.count_ones() as usize == n)
            .map(|bits| {
                let gone: Vec<usize> = (0..all).filter(|at| bits >> at & 1 == 1).collect();
                let set = self.set(levels, &atoms.without(&gone));
                (gone, set)
            })
            .filter(|(_, set)| set.len() >= MIN_WITH)
            .collect();
        ways.sort_by_key(|(_, set)| Reverse(set.len()));
        ways.truncate(WAYS);
        let groups = ways.iter().map(|(gone, set)| {
            let asked = Asked::of(&set.atoms, units);
            let terms = (0..).zip(&atoms.of);
            let mut rows = self.depth_rows(set);
            rows.retain(|r| r.usual);
            CompGroup {
                without: terms
                    .filter(|(_, at)| gone.contains(at))
                    .map(|(term, _)| term)
                    .collect(),
                average: set.shown_average(),
                rows: self.best_rows(set, rows, &asked, ROWS_WITHOUT),
            }
        });
        groups.filter(|g| !g.rows.is_empty()).collect()
    }

    /// The comps on the set's boards, best first, at most `top`.
    fn comp_rows(&self, set: &Set, asked: &Asked, top: usize) -> Vec<CompRow> {
        let mut rows = self.depth_rows(set);
        if rows.iter().filter(|r| r.usual).count() >= FEW_ROWS {
            rows.retain(|r| r.usual);
        }
        self.best_rows(set, rows, asked, top)
    }

    /// Each comp at the depth of its own trait that most of its boards here go to, and at the others
    /// enough of them do. Its numbers are those boards'. With nothing typed a comp is all its
    /// boards, shown at that depth.
    fn depth_rows(&self, set: &Set) -> Vec<Row> {
        let depth = |b: BoardNo| self.explorer.on.depth(b);
        let mut all = vec![[0u32; DEPTHS]; self.comps.len()];
        let mut late = all.clone();
        for &b in &set.boards {
            if let Some(comp) = self.comp_of(b) {
                let (comp, depth) = (usize::from(comp.0), usize::from(depth(b)));
                all[comp][depth] += 1;
                late[comp][depth] += u32::from(self.level(b) >= 8);
            }
        }
        let floor = fewest_of(set.len());
        let whole = set.atoms.is_empty();
        let mut rows: Vec<Row> = Vec::new();
        for (at, (all, late)) in all.iter().zip(&late).enumerate() {
            if f64::from(all.iter().sum::<u32>()) < floor {
                continue;
            }
            let any_late = late.iter().any(|&n| n > 0);
            let usual = most(if any_late { late } else { all });
            for (depth, &boards) in all.iter().enumerate() {
                let usual = depth == usual;
                let enough = !whole && depth > 0 && f64::from(boards) >= floor;
                if (usual && boards >= MIN_BOARDS) || (!usual && enough) {
                    rows.push(Row {
                        comp: CompNo(at as u8),
                        depth: depth as u8,
                        usual,
                        boards: Vec::with_capacity(boards as usize),
                        sum: Sum::default(),
                    });
                }
            }
        }
        for (b, score) in self.scored(set) {
            let Some(comp) = self.comp_of(b) else {
                continue;
            };
            let is_its = |r: &&mut Row| r.comp == comp && (whole || r.depth == depth(b));
            if let Some(row) = rows.iter_mut().find(is_its) {
                row.boards.push(b);
                row.sum.add(score);
            }
        }
        rows
    }

    fn best_rows(&self, set: &Set, rows: Vec<Row>, asked: &Asked, top: usize) -> Vec<CompRow> {
        let average = |row: Row| (set.average_of(row.sum), row);
        let mut rows: Vec<(f64, Row)> = rows.into_iter().map(average).collect();
        rows.sort_by(|(a, _), (b, _)| a.total_cmp(b));
        rows.truncate(top);
        let shown = rows.iter().map(|(average, row)| {
            let info = self.explorer.comp_info(row.comp);
            let own = info.own.filter(|_| row.depth > 0).map(|of| Step {
                of,
                count: row.depth,
            });
            let others = asked.steps.iter().filter(|s| Some(s.of) != info.own);
            let steps: Vec<Step> = own.iter().chain(others).copied().collect();
            let picture = self.picture(&row.boards, asked, &steps);
            let name = &self.comp(row.comp).name;
            CompRow {
                key: name.key.clone(),
                name: name.name.clone(),
                average: rounded(*average),
                boards: row.sum.n,
                depth: own.map(|step| TraitStep {
                    trait_id: self.trait_id(step.of).to_owned(),
                    count: step.count.into(),
                }),
                carriers: picture.carriers,
                unit_ids: picture.unit_ids,
                level: info.level,
            }
        });
        shown.collect()
    }

    pub(super) fn trait_id(&self, t: TraitNo) -> &str {
        &self.catalog.traits[usize::from(t.0)].id
    }
}
