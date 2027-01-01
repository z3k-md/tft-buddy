//! The benchmark the pipelines are scored on: how a saved cut is read, how the reading
//! is compared with its label, and what changed between two runs.
//!
//! The labelled cuts and the tools that label and score them aren't published; the locked cases
//! (`tests/cases.rs`) are held to the same comparison.
//!
//! # Held out
//!
//! Whole matches are held out, those whose folder holds a
//! [`HELD_OUT_MARK`](crate::dataset::HELD_OUT_MARK) file: tune a
//! pipeline on the rest and check a change on these before keeping it. A match shares its board
//! skin, its players' names and its augments across all its cuts, so cuts of one match on both
//! sides would flatter every score. Mark a match before anyone tunes on it, and never read its
//! misses to decide a fix: once they've been studied it's one more tuning match.

mod compare;
mod reader;
mod rounds;
mod runs;

pub use compare::{COVERED, Compare, NAMES, compare, label_key, scores};
pub use reader::{CutRead, CutReader};
pub use rounds::{round_at, stage_in};
pub use runs::{Changes, CutResult, changes};
