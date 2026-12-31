//! Reads the live game state out of captured frames: the round, the player's level, XP, gold and
//! streak, the shop, the player's board, its traits and their augments, and the lobby (every player's name, place
//! and HP). From pixels and the OS's text recognition alone: no game files, memory or network
//! (docs/compliance.md).
//!
//! It works in three stages:
//!
//! 1. **Gate** ([`gate`]): what the frame shows. The board is let through only as the player's own,
//!    while planning, with nothing over it; the rest of the display in fights too; nothing of a
//!    menu, a choice or a result screen. What isn't let through is never cut or read.
//! 2. **Ingress** ([`Ingress`]): what was let through is found in the frame, one part per
//!    [`Region`] of the screen (the round bar, the level box, the shop, the player list, ...), and a
//!    part that has changed is cut out. Nothing keeps whole frames.
//! 3. **Pipelines** ([`Pipeline`], in [`pipelines`]): one per region, each answering its own
//!    question from its own crop. All they see of each other is the game state so far
//!    ([`Pipeline::see`]), so each can be worked on, tested and locked in on its own: the reads a
//!    pipeline gets right are kept as locked cases (`tests/cases.rs`), and work on a weak one
//!    can't break them.
//!
//! What a cut showed isn't yet what is so: a tooltip covers the gold, a digit is misread. The
//! [`GameState`] keeps each field's last trusted value ([`Known`]) until a reading replaces it, and
//! asks for a second read before it takes a change the game couldn't have made ([`rules`]). The
//! pipelines and their benchmark know nothing of that: they are scored on each cut by itself.
//!
//! The app's features see none of this: they get the [`GameState`] as a `buddy_match` state
//! ([`match_state`]), the interface any source of it keeps.
//!
//! Two runners drive them: [`Hub`] runs each pipeline on a thread of its own, takes frames as
//! fast as they come and keeps the [`GameState`]; [`Engine`] runs them one after another
//! on a single frame. A pipeline whose crop hasn't changed since its
//! last read is skipped, so a still screen costs almost nothing.
//!
//! Some pipelines have a memory. The player list's is a [`roster`] that knows each player by what
//! their name looks like, whatever it says; the trait list's knows the names it has read by their
//! pictures, and the board's holds a fight over until the next round.
//!
//! Who each of the player's units is comes from three things: the shop's buys, [`sight`], which names
//! the unit in a picture, and [`lineup`], which works out who fits the trait list. [`units`] follows
//! units through the match and names them by all three.
//!
//! Shared parts: [`digits`] reads numbers by the digits' pictures and [`names`] a player's name,
//! [`mask`] splits ink into connected blobs, [`panel`] knows the game's tooltips by their shade,
//! [`pixel`] measures pixels and their spread, and [`text`] reads text and redraws glyphs so the OS
//! engine reads them.
//!
//! The `augment_pack` example draws the icons the player's augments are known by, and `face_pack`
//! the portraits of the champions in a trait's tooltip.

pub mod augments;
pub mod bench;
pub mod burst;
pub mod collector;
mod correlation;
pub mod cut;
pub mod digits;
pub mod engine;
pub mod faces;
pub mod gate;
pub mod hub;
pub mod ingress;
pub mod known;
pub mod layout;
pub mod lineup;
pub mod mask;
pub mod match_state;
pub mod matches;
pub mod names;
mod numbers;
pub mod odds;
pub mod panel;
pub mod pipeline;
pub mod pipelines;
pub mod pixel;
pub mod replay;
pub mod roster;
pub mod rows;
pub mod rules;
pub mod set;
pub mod sight;
pub mod state;
#[cfg(test)]
mod testing;
pub mod text;
pub mod units;

pub use cut::{Cut, CutMeta, Region};
pub use engine::Engine;
pub use hub::{GameProcess, Hub, Lanes};
pub use ingress::Ingress;
pub use known::{Known, Sight};
pub use matches::{Epoch, MatchWatch};
pub use pipeline::Pipeline;
pub use state::{GameState, Reading};
