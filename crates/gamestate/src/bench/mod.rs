//! The benchmark the pipelines are scored on: how a reading is compared with its label, which
//! cuts there are, and which are held out.
//!
//! The labelled cuts and the tools that label and score them aren't published; the locked cases
//! (`tests/cases.rs`) are held to the same comparison.
//!
//! # Held out
//!
//! Whole matches are held out, those whose folder holds a [`HELD_OUT_MARK`] file: tune a
//! pipeline on the rest and check a change on these before keeping it. A match shares its board
//! skin, its players' names and its augments across all its cuts, so cuts of one match on both
//! sides would flatter every score. Mark a match before anyone tunes on it, and never read its
//! misses to decide a fix: once they've been studied it's one more tuning match.

mod compare;
mod files;
mod reader;
mod rounds;
mod runs;

pub use compare::{COVERED, Compare, NAMES, compare, label_key, scores};
pub use files::{
    HELD_OUT_MARK, being_labelled, collected, cut_id, cuts_in, dataset, frames_in, game_of,
    images_in, is_held_out, move_cut,
};
pub use reader::{CutRead, CutReader};
pub use rounds::{round_at, stage_in};
pub use runs::{Changes, CutResult, changes};
