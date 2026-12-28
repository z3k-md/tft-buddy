//! Runs the ingress and every pipeline one after another on a single thread, for tools that read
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
use crate::state::{GameState, Reading};

pub struct Engine {
    ingress: Ingress,
    pipelines: Vec<Box<dyn Pipeline>>,
    state: GameState,
    watch: MatchWatch,
}

impl Engine {
    /// Every region's pipeline, reading text with `ocr`.
    pub fn new(ocr: Arc<dyn TextReader>) -> Self {
        Self {
            ingress: Ingress::new(),
            pipelines: Region::ALL
                .into_iter()
                .map(|r| pipelines::make(r, ocr.clone()))
                .collect(),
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
            let region = cut.region();
            let Some(pipeline) = self.pipelines.iter_mut().find(|p| p.region() == region) else {
                continue;
            };
            let started = Instant::now();
            pipeline.see(&self.state);
            let reading = pipeline.read(&cut);
            let ms = started.elapsed().as_secs_f32() * 1000.0;
            let lane = self.state.lanes.entry(region.name()).or_default();
            lane.took(t_ms, ms);
            if let Reading::Players { players } = &reading
                && let Some(m) = self.watch.observe(players.as_deref(), t_ms)
            {
                self.state.new_match(m);
                for p in &mut self.pipelines {
                    p.new_match();
                }
            }
            each(&cut, &reading);
            self.state.apply(reading, t_ms);
        }
        &self.state
    }
}
