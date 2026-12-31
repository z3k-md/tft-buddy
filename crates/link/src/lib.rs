//! What the app gets from the catalog server (set data, ranked stats and boards), kept on disk so it
//! works offline, and the answers ranked from it.

pub mod boards;
mod builds;
mod cache;
pub mod client;
pub mod collab;
pub mod files;
pub mod gamedata;
mod held_by;
pub mod sample;
pub mod setpack;
pub mod stats;

pub use boards::{
    BoardStore, Boards, Breakdown, CatalogRules, Champion, Change, Emblem, EmblemSplit, Explored,
    Filter, Finishes, Fit, HeldRows, LevelCell, LevelGrid, Levels, Recipe, Replaced, StarRow,
    Table, TableRow, Term, TooMany, TooManyFilters, Trait,
};
pub use builds::Builds;
pub use cache::{Cache, Cached};
pub use client::{Client, DEFAULT_SERVER_URL, LinkError};
pub use collab::{Finish, Late, LateBoards, StatsCollab, StatsFinish};
pub use files::{read_json, write_atomic, write_json};
pub use held_by::{HeldBy, Holders, holders};
pub use sample::{Rank, RankedBy, Region, Sample};
pub use setpack::*;
pub use stats::{ExplorerFiles, SampleAverage, StatsPack};
