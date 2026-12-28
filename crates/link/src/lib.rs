//! The link to a catalog server, and the payload types the app shares with one:
//!
//! - [`contract`]: every payload type of the server contract, mirrored with
//!   serde so the JSON matches field for field;
//! - [`Client`]: a blocking client for the set pack, the stats pack and the board files, with timeouts;
//! - [`gamedata`]: the game's tooltip text (trait effects, roles, unlocks), trimmed from an
//!   export of the client files;
//! - [`SetPackCache`]: the set pack kept on disk and refreshed with `If-None-Match`, so the app
//!   starts with ids even when the server is down;
//! - [`stats`]: the stats pack (comps, item builds, emblems from ranked games), its cache, and
//!   the ranking of a unit's builds;
//! - [`boards`]: the ranked boards themselves, kept on disk, and [`explorer`], which finds
//!   the strongest comps for what the player has in them;
//! - [`files`]: small files written whole or not at all, and read back leniently.
//!
//! The server's own files named here and in the tests (`packContract.ts`, `src/analysis/…`,
//! `contract/…`) are in its repo, not this one.
//!
//! Portable: builds and tests on Linux. Nothing here reads the game or knows about Tauri.

pub mod boards;
mod cache;
pub mod client;
pub mod comp;
pub mod contract;
pub mod explorer;
pub mod files;
pub mod gamedata;
pub mod setpack;
pub mod stats;

pub use boards::{BoardStore, Boards};
pub use client::{Client, ClientConfig, DEFAULT_SERVER_URL, Fetched, LinkError};
pub use comp::{CompAsk, CompView, EmblemSplit, Swap};
pub use contract::*;
pub use explorer::{Exploration, Holding, Recipe};
pub use files::{read_json, write_atomic, write_json};
pub use setpack::{CachedPack, SetPackCache};
pub use stats::{CachedStats, ExplorerFiles, StatsCache, StatsPack};
