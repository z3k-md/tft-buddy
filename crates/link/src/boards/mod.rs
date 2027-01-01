//! The ranked boards on this machine, and every question asked of them: what the player selects
//! never leaves the app, and the answers work offline.

mod breakdown;
mod emblem_split;
mod explorer;
mod file;
mod fit;
mod items;
mod levels;
mod lineup;
mod numbers;
mod store;
mod tally;
#[cfg(test)]
mod testing;
mod units;

use std::ops::Range;
use std::sync::Arc;

pub use breakdown::{Breakdown, MIN_TEAM};
use buddy_set::Catalog;
pub use emblem_split::EmblemSplit;
use explorer::Index;
pub use explorer::{
    Choice, Explored, Filter, Finishes, HeldRows, HolderRow, LevelGrid, MAX_FILTERS, MAX_TERMS,
    Part, StarRow, Table, TableRow, Term, TooMany, TooManyFilters,
};
use file::{Columns, CompName};
pub use fit::{Change, Fit, Replaced};
use items::ItemFacts;
pub(crate) use items::THIEFS_GLOVES;
pub use levels::{LevelCell, Levels};
use numbers::{BoardNo, CompNo, ItemNo, UnitNo};
pub use store::BoardStore;
use tally::{Cell, Finish, Tally};

/// Fewest boards for what they average to be shown.
const MIN_SHOWN: u32 = 25;
/// Fewest in Explorer, which estimates on fewer, and at a final level ([`LevelCell`]), which the
/// panel dims when it's on few.
const MIN_BOARDS: u32 = 8;

/// Every listed board. The queries are methods of it, each in a file of its own.
#[derive(Debug)]
pub struct Boards {
    columns: Columns,
    catalog: Arc<Catalog>,
    /// By item number.
    items: Vec<ItemFacts>,
    /// By comp number.
    comps: Vec<Comp>,
    // By board number.
    cells: Vec<Cell>,
    has_emblem: Vec<bool>,
    explorer: Index,
    /// Those of every rank, when these are only some: for what few games have.
    everyone: Option<Box<Self>>,
}

/// One champion on a board.
#[derive(Debug, Clone, Copy)]
struct UnitCopy<'a> {
    unit: UnitNo,
    star: u8,
    items: &'a [ItemNo],
}

/// A comp, its boards and how they placed.
#[derive(Debug)]
struct Comp {
    name: CompName,
    boards: Vec<BoardNo>,
    tally: Tally,
}

/// As shown: a delta is the difference of two of these.
fn rounded(average: f64) -> f64 {
    (average * 100.0).round() / 100.0
}

impl Boards {
    /// Works out here, once, what every query would otherwise go over all the boards for.
    fn new(mut columns: Columns, catalog: Arc<Catalog>) -> Self {
        let _span = buddy_perf::span("boards.new");
        let comp = |name| Comp {
            name,
            boards: Vec::new(),
            tally: Tally::default(),
        };
        let mut boards = Self {
            items: columns
                .items
                .iter()
                .map(|id| ItemFacts::of(&catalog, id))
                .collect(),
            comps: columns.comps.drain(..).map(comp).collect(),
            cells: Vec::with_capacity(columns.len()),
            has_emblem: Vec::with_capacity(columns.len()),
            explorer: Index::default(),
            everyone: None,
            columns,
            catalog,
        };
        for b in boards.all() {
            let items = boards.items_of(b);
            let cell = Cell::of(boards.level(b), items.len());
            let emblem = items.iter().any(|&i| boards.about(i).emblem);
            boards.cells.push(cell);
            boards.has_emblem.push(emblem);
            if let Some(comp) = boards.comp_of(b) {
                let finish = boards.finish(b);
                let comp = &mut boards.comps[usize::from(comp.0)];
                comp.boards.push(b);
                comp.tally.add(finish);
            }
        }
        boards.explorer = Index::of(&boards);
        boards
    }

    /// The boards of one boards file, with its comps file.
    pub fn from_files(boards: &[u8], comps: &[u8], catalog: Arc<Catalog>) -> Result<Self, String> {
        let mut columns = Columns::default();
        columns.push_file(boards)?;
        columns.set_comps(comps)?;
        Ok(Self::new(columns, catalog))
    }

    /// These boards as some of `everyone`'s, which numbers champions and items as these do.
    fn among(self, everyone: Self) -> Self {
        let everyone = Some(Box::new(everyone));
        Self { everyone, ..self }
    }

    fn everyone(&self) -> &Self {
        self.everyone.as_deref().unwrap_or(self)
    }

    pub fn len(&self) -> usize {
        self.columns.len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    fn all(&self) -> impl Iterator<Item = BoardNo> + use<> {
        (0..self.len() as u32).map(BoardNo)
    }

    fn unit_id(&self, unit: UnitNo) -> &str {
        &self.columns.units[usize::from(unit.0)]
    }

    fn item_id(&self, item: ItemNo) -> &str {
        &self.columns.items[usize::from(item.0)]
    }

    /// `None` when no board has it.
    fn unit(&self, id: &str) -> Option<UnitNo> {
        let at = self.columns.units.iter().position(|u| u == id)?;
        Some(UnitNo(at as u8))
    }

    /// `None` when no board has it.
    fn item(&self, id: &str) -> Option<ItemNo> {
        let at = self.columns.items.iter().position(|i| i == id)?;
        Some(ItemNo(at as u8))
    }

    fn about(&self, item: ItemNo) -> ItemFacts {
        self.items[usize::from(item.0)]
    }

    fn comp(&self, comp: CompNo) -> &Comp {
        &self.comps[usize::from(comp.0)]
    }

    fn level(&self, b: BoardNo) -> u8 {
        self.columns.level[b.0 as usize]
    }

    fn finish(&self, b: BoardNo) -> Finish {
        Finish {
            cell: self.cells[b.0 as usize],
            place: self.columns.place[b.0 as usize],
        }
    }

    fn has_emblem(&self, b: BoardNo) -> bool {
        self.has_emblem[b.0 as usize]
    }

    /// `None` on no known comp.
    fn comp_of(&self, b: BoardNo) -> Option<CompNo> {
        self.columns.comp[b.0 as usize]
    }

    /// The board's champions, copies too.
    fn units_of(&self, b: BoardNo) -> &[UnitNo] {
        &self.columns.unit[run(&self.columns.unit_end, b)]
    }

    /// The items on all of them.
    fn items_of(&self, b: BoardNo) -> &[ItemNo] {
        &self.columns.item[run(&self.columns.item_end, b)]
    }

    /// The board's champions, each with its items.
    fn copies_of(&self, b: BoardNo) -> impl Iterator<Item = UnitCopy<'_>> {
        let columns = &self.columns;
        let mut at = run(&columns.item_end, b).start;
        run(&columns.unit_end, b).map(move |copy| {
            let start = at;
            at += usize::from(columns.held[copy]);
            UnitCopy {
                unit: columns.unit[copy],
                star: columns.star[copy],
                items: &columns.item[start..at],
            }
        })
    }
}

/// The board's run in a column whose runs end at `ends`.
fn run(ends: &[u32], b: BoardNo) -> Range<usize> {
    let b = b.0 as usize;
    let start = if b == 0 { 0 } else { ends[b - 1] };
    start as usize..ends[b] as usize
}
