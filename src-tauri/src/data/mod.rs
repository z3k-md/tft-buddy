//! What the planner knows of the set and its ranked games: downloads kept on disk, and the bundled
//! data until they come.

pub mod art;
pub mod gamedata;
mod refresh;
pub mod setpack;
pub mod stats;
#[cfg(test)]
pub mod testing;
