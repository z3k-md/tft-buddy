//! Reads the live match out of captured frames: the round, the shop, the player's level, gold,
//! board, traits and augments, and every player's place and HP. From pixels and the OS's text
//! recognition alone: no game files, memory or network (docs/compliance.md).
//!
//! docs/reader.md follows a frame through it: the gate says what's worth reading, the ingress cuts
//! it out, a pipeline reads each [`Region`] on its own, and the [`GameState`] keeps what can be
//! trusted of it all. A pipeline knows only its own crop and the state so far ([`Pipeline::see`]),
//! so work on one can't break another, and each is held to its locked cases (`tests/cases.rs`).
//!
//! [`Hub`] runs the pipelines live, each on a thread of its own; [`Engine`] runs them one after
//! another, for tools. The app's features see none of this: they get the state as a `buddy_match`
//! one ([`GameState::match_state`]).

pub mod augments;
pub mod bench;
pub mod collector;
mod correlation;
pub mod cut;
pub mod dataset;
pub mod digits;
pub mod engine;
pub mod faces;
pub mod gate;
pub mod hub;
pub mod ingress;
mod known;
pub mod layout;
pub mod lineup;
pub mod mask;
mod match_state;
pub mod matches;
mod numbers;
pub mod odds;
pub mod panel;
pub mod pipeline;
pub mod pipelines;
pub mod pixel;
pub mod players;
pub mod replay;
mod rules;
pub mod set;
pub mod sight;
pub mod state;
#[cfg(test)]
mod testing;
pub mod text;
pub mod units;

pub use cut::{Cut, CutFile, CutMeta, CutNotes, Region};
pub use engine::Engine;
pub use hub::{GameProcess, Hub, Lanes};
pub use ingress::Ingress;
pub use known::{Known, Visibility};
pub use matches::{Epoch, Generation, MatchWatch};
pub use pipeline::Pipeline;
pub use state::{GameState, Reading};
