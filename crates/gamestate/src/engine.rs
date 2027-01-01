//! Runs the ingress and pipelines one after another on a single thread, for tools that read
//! recorded frames. The app runs them on threads of their own ([`crate::Hub`]). Like the hub, it
//! starts a new epoch when the player list shows a new match ([`crate::matches`]).

use std::sync::Arc;
use std::time::Instant;

use buddy_vision::ocr::TextReader;
use image::RgbaImage;

use crate::cut::{Cut, Region};
use crate::ingress::Ingress;
use crate::matches::MatchWatch;
use crate::pipeline::Pipeline;
use crate::pipelines;
use crate::state::{Fresh, GameState, Reading};

pub struct Engine {
    ingress: Ingress,
    pipelines: InTurn,
    state: GameState,
}

impl Engine {
    /// Every region's pipeline, reading text with `ocr`.
    pub fn new(ocr: Arc<dyn TextReader>) -> Self {
        Self {
            ingress: Ingress::new(),
            pipelines: InTurn::new(&Region::ALL, &ocr),
            state: GameState::default(),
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
            if let Some(fresh) = self.pipelines.read(&cut, &self.state) {
                each(&cut, &fresh.reading);
                self.state.take(fresh);
            }
        }
        &self.state
    }
}

/// Pipelines that take turns on one thread, and the watch for a new match.
pub(crate) struct InTurn {
    pipelines: Vec<Box<dyn Pipeline>>,
    watch: MatchWatch,
}

impl InTurn {
    pub fn new(regions: &[Region], ocr: &Arc<dyn TextReader>) -> Self {
        let make = |region: &Region| pipelines::make(*region, ocr.clone());
        Self {
            pipelines: regions.iter().map(make).collect(),
            watch: MatchWatch::default(),
        }
    }

    /// Reads that pipeline's region with it from here on, if it's read here at all.
    pub fn replace(&mut self, pipeline: Box<dyn Pipeline>) {
        let mut pipelines = self.pipelines.iter_mut();
        if let Some(own) = pipelines.find(|p| p.region() == pipeline.region()) {
            *own = pipeline;
        }
    }

    /// Reads a cut, if its region has a pipeline here. `state` is as it stands, and is still to take
    /// in what was read. The pipelines know of a new match already.
    pub fn read(&mut self, cut: &Cut, state: &GameState) -> Option<Fresh> {
        let mut pipelines = self.pipelines.iter_mut();
        let pipeline = pipelines.find(|p| p.region() == cut.region())?;
        pipeline.see(state);
        let started = Instant::now();
        let reading = pipeline.read(cut);
        let ms = started.elapsed().as_secs_f32() * 1000.0;
        let fresh = Fresh::new(reading, cut.meta.t_ms, ms, &mut self.watch);
        if fresh.new_match.is_some() {
            self.pipelines.iter_mut().for_each(|p| p.new_match());
        }
        Some(fresh)
    }
}
