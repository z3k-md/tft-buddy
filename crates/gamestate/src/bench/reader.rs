//! Saved cuts read the way they're scored.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use buddy_vision::ocr::TextReader;
use serde_json::Value;

use super::{round_at, stage_in};
use crate::cut::{Cut, Region};
use crate::dataset::game_of;
use crate::panel;
use crate::pipelines;
use crate::pipelines::board::{BoardPipeline, Phase, RoundKind};
use crate::state::{Reading, Stage};

/// Reads saved cuts the way they're scored: each alone, by a new pipeline, a board cut in the
/// kind of round it was captured in.
pub struct CutReader {
    ocr: Arc<dyn TextReader>,
    /// Each match's stage cuts, `(t_ms, round)`: the round labelled, or else read.
    stages: BTreeMap<String, Vec<(u64, Option<Stage>)>>,
}

/// What a [`CutReader`] made of a cut.
pub struct CutRead {
    pub reading: Reading,
    /// Whether the cut can be scored. A board cut kept before cuts saved their round, in a match
    /// whose stage cuts don't tell it either, can't when the reader asks for the round: live, the
    /// stage lane would have told it.
    pub fair: bool,
    /// Whether it's a board with a panel over it, which the gate keeps from the reader
    /// ([`COVERED`]).
    pub covered: bool,
}

impl CutReader {
    /// A reader of the cuts in `pngs`, reading text with `ocr`.
    pub fn new(ocr: Arc<dyn TextReader>, pngs: &[PathBuf]) -> Self {
        let mut stages: BTreeMap<String, Vec<(u64, Option<Stage>)>> = BTreeMap::new();
        for png in pngs {
            if let Some(seen) = stage_in(png) {
                stages.entry(game_of(png)).or_default().push(seen);
            }
        }
        Self { ocr, stages }
    }

    /// Reads one cut, with the JSON saved beside it.
    pub fn read(&self, png: &Path, cut: &Cut, json: &Value) -> CutRead {
        if cut.region() != Region::Board {
            return CutRead {
                reading: pipelines::make(cut.region(), self.ocr.clone()).read(cut),
                fair: true,
                covered: false,
            };
        }
        let saved: Option<RoundKind> =
            serde_json::from_value(json["reading"]["round"].clone()).ok();
        let round = saved.unwrap_or_else(|| {
            self.stages
                .get(&game_of(png))
                .map_or(RoundKind::Unknown, |s| round_at(s, cut.meta.t_ms))
        });
        let (board, phase) = BoardPipeline::default().read_in(cut, round);
        CutRead {
            fair: saved.is_some() || phase != Phase::Unsure,
            covered: panel::covers(&cut.image, cut.screen().scale),
            reading: Reading::Board {
                board,
                phase,
                round,
            },
        }
    }
}
