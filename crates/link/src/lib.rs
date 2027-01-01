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
mod overview;
pub mod sample;
mod setpack;
pub mod stats;

pub use boards::{
    BoardStore, Boards, Breakdown, Change, Choice, EmblemSplit, Explored, Filter, Finishes, Fit,
    HeldRows, HolderRow, LevelCell, LevelGrid, Levels, MAX_FILTERS, MAX_TERMS, MIN_TEAM, Part,
    Replaced, StarRow, Table, TableRow, Term, TooMany, TooManyFilters,
};
pub use builds::{Builds, THIN_COPIES};
pub use cache::{Cache, Cached};
pub use client::{Client, DEFAULT_SERVER_URL, LinkError};
pub use collab::{Finish, Late, LateBoards, StatsCollab, StatsFinish};
pub use files::{now_ms, read_json, write_atomic, write_json};
pub use held_by::{HeldBy, Holders, holders};
pub use overview::{OverviewPack, StatsOverview, StatsStatus};
pub use sample::{Rank, RankedBy, Region, Sample};
pub use stats::{ExplorerFiles, SampleAverage, StatsPack};
