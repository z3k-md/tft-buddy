//! What the app gets from the catalog server (set data, ranked stats and boards), kept on disk so it
//! works offline, and the answers ranked from it.

pub mod boards;
mod builds;
mod cache;
pub mod client;
pub mod comp;
pub mod explorer;
pub mod files;
pub mod gamedata;
pub mod setpack;
pub mod stats;

pub use boards::{BoardStore, Boards};
pub use builds::Builds;
pub use cache::{Cache, Cached};
pub use client::{Client, DEFAULT_SERVER_URL, LinkError};
pub use comp::{CompAsk, CompView, EmblemSplit, Swap};
pub use explorer::{Exploration, Holding, Recipe};
pub use files::{read_json, write_atomic, write_json};
/// The name `buddy-planner` has for it.
pub use setpack as contract;
pub use setpack::*;
pub use stats::{ExplorerFiles, StatsPack};
