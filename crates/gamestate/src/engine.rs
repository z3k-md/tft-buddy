//! Runs the ingress and pipelines one after another on a single thread, for tools that read
//! recorded frames. The app runs them on threads of their own ([`crate::Hub`]). Like the hub, it
//! starts a new epoch when the player list shows a new match ([`crate::matches`]).

use std::sync::Arc;
use std::time::Instant;

use buddy_vision::ocr::TextReader;
use image::RgbaImage;

use crate::cut::{Cut, Region};
use crate::ingress::Ingress;
use crate::matches::{MatchWatch, NewMatch};
use crate::pipeline::Pipeline;
use crate::pipelines;
use crate::state::{GameState, Reading};

pub struct Engine {
    pub(crate) ingress: Ingress,
    pipelines: Vec<Box<dyn Pipeline>>,
    pub(crate) state: GameState,
    watch: MatchWatch,
}

/// What a cut read as, before the state has it.
pub(crate) struct Fresh {
    pub reading: Reading,
    /// The match that it showed to have begun. The pipelines know of it, the state doesn't yet.
    pub new_match: Option<NewMatch>,
    pub ms: f32,
}

impl Engine {
    /// Every region's pipeline, reading text with `ocr`.
    pub fn new(ocr: Arc<dyn TextReader>) -> Self {
        Self::of(&Region::ALL, &ocr)
    }

    pub(crate) fn of(regions: &[Region], ocr: &Arc<dyn TextReader>) -> Self {
        let make = |region: &Region| pipelines::make(*region, ocr.clone());
        Self {
            ingress: Ingress::new(),
            pipelines: regions.iter().map(make).collect(),
            state: GameState::default(),
            watch: MatchWatch::default(),
        }
    }

    /// Cuts a frame, reads every cut, shows each with its reading to `each`, and returns the state
    /// after them all.
    pub fn analyze(
        &mut self,
        frame: &RgbaImage,
        t_ms: u64,
        mut each: impl FnMut(&Cut, &Reading),
    ) -> &GameState {
        for cut in self.ingress.cut(frame, t_ms) {
            let Some(fresh) = self.read(&cut, t_ms) else {
                continue;
            };
            if let Some(m) = fresh.new_match {
                self.state.new_match(m);
            }
            let lane = self.state.lanes.entry(cut.region().name()).or_default();
            lane.took(t_ms, fresh.ms);
            each(&cut, &fresh.reading);
            self.state.apply(fresh.reading, t_ms);
        }
        &self.state
    }

    /// Reads a cut captured at `t_ms`, if its region has a pipeline here.
    pub(crate) fn read(&mut self, cut: &Cut, t_ms: u64) -> Option<Fresh> {
        let mut pipelines = self.pipelines.iter_mut();
        let pipeline = pipelines.find(|p| p.region() == cut.region())?;
        pipeline.see(&self.state);
        let started = Instant::now();
        let reading = pipeline.read(cut);
        let ms = started.elapsed().as_secs_f32() * 1000.0;
        let new_match = match &reading {
            Reading::Players { players } => self.watch.observe(players.as_deref(), t_ms),
            _ => None,
        };
        if new_match.is_some() {
            self.pipelines.iter_mut().for_each(|p| p.new_match());
        }
        Some(Fresh {
            reading,
            new_match,
            ms,
        })
    }
}
