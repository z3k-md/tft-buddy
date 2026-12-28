//! The ingress: judges each frame ([`crate::gate`]) and cuts what's worth reading in it into one
//! crop per region, for the pipelines. The frame itself is the caller's to drop: nothing here keeps
//! it.

use image::RgbaImage;

use crate::cut::{Cut, CutMeta, Region, crop};
use crate::gate::{self, Gate, Verdict};
use crate::layout::Screen;
use crate::pipelines;
use crate::state::Stage;

#[derive(Default)]
pub struct Ingress {
    /// The bottom HUD's offset where it was last found, reference units. The HUD regions move
    /// with it; frames without a shop on screen keep the last one.
    hud_dx: f32,
    gate: Gate,
}

impl Ingress {
    pub fn new() -> Self {
        Self::default()
    }

    /// Judges a frame captured at `t_ms` and cuts the regions worth reading out of it
    /// ([`crate::gate`]). `round` is the last one read off the bar.
    pub fn admit(
        &mut self,
        frame: &RgbaImage,
        t_ms: u64,
        round: Option<Stage>,
    ) -> (Verdict, Vec<Cut>) {
        let screen = Screen::new(frame.width(), frame.height());
        let verdict = {
            let _span = buddy_perf::span("gate");
            self.gate.judge(&gate::look(frame, &screen), round, t_ms)
        };
        (verdict, self.cut_if(frame, t_ms, |r| verdict.opens(r)))
    }

    /// Cuts every region out of a frame captured at `t_ms`, whatever it shows. Regions wholly off
    /// the frame, those that aren't showing ([`pipelines::shown`]), and cuts whose meta wouldn't
    /// load back ([`CutMeta::check`]) are left out.
    pub fn cut(&mut self, frame: &RgbaImage, t_ms: u64) -> Vec<Cut> {
        self.cut_if(frame, t_ms, |_| true)
    }

    fn cut_if(
        &mut self,
        frame: &RgbaImage,
        t_ms: u64,
        wanted: impl Fn(Region) -> bool,
    ) -> Vec<Cut> {
        if let Some(dx) = buddy_vision::shop::hud_offset(frame) {
            self.hud_dx = dx;
        }
        let (frame_width, frame_height) = frame.dimensions();
        let screen = Screen::new(frame_width, frame_height).with_hud(self.hud_dx);
        Region::ALL
            .into_iter()
            .filter(|&r| wanted(r))
            .filter_map(|region| {
                let r = region.px(&screen);
                if r.is_empty() {
                    return None;
                }
                if !pipelines::shown(region, frame, &screen) {
                    return None;
                }
                let _span = buddy_perf::span_of("frame.cut", region.name()).size((r.w, r.h));
                let image = crop(frame, r);
                let meta = CutMeta {
                    region,
                    t_ms,
                    frame_width,
                    frame_height,
                    hud_dx: self.hud_dx,
                    x: r.x,
                    y: r.y,
                };
                meta.check(image.dimensions()).ok()?;
                Some(Cut { image, meta })
            })
            .collect()
    }

    /// The next frame isn't from the same run.
    pub fn reset(&mut self) {
        *self = Self::new();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_region_is_cut_from_a_frame() {
        let frame = RgbaImage::new(3440, 1440);
        let cuts = Ingress::new().cut(&frame, 7);
        // All but those that a black frame doesn't show.
        assert_eq!(cuts.len(), Region::ALL.len() - Region::PASSING.len());
        for c in &cuts {
            assert_eq!(c.meta.t_ms, 7);
            assert_eq!(c.region().px(&c.screen()).w, c.image.width());
        }
    }

    #[test]
    fn a_frame_that_shows_no_match_gives_no_cuts() {
        let (verdict, cuts) = Ingress::new().admit(&RgbaImage::new(3440, 1440), 7, None);
        assert_eq!(verdict, Verdict::default());
        assert!(cuts.is_empty());
        let (_, cuts) = Ingress::new().admit(&RgbaImage::new(0, 0), 7, None);
        assert!(cuts.is_empty());
    }

    #[test]
    fn a_frame_too_small_for_a_region_leaves_it_out() {
        assert!(Ingress::new().cut(&RgbaImage::new(0, 0), 7).is_empty());
        for c in Ingress::new().cut(&RgbaImage::new(40, 30), 7) {
            assert!(c.meta.check(c.image.dimensions()).is_ok());
        }
    }
}
