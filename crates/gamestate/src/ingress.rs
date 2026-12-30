//! The ingress: judges each frame ([`crate::gate`]) and finds what's worth reading in it, one part
//! per region, for the pipelines. A part lies in the frame until it's cut out ([`Seen::cut`]): most
//! look the same as the last one, and then nothing is copied. The frame itself is the caller's to
//! drop: nothing here keeps it.

use buddy_vision::Frame;

use crate::cut::{Cut, CutMeta, Region, Seen};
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
    /// When each region was last looked at, Unix ms, in [`Region::ALL`]'s order.
    looked_ms: [Option<u64>; Region::ALL.len()],
}

/// How much sooner than it's due ([`Region::every_ms`]) a region may be looked at: frames never come
/// evenly, and one a little early is better than the one after.
const EARLY_MS: u64 = 15;

impl Ingress {
    pub fn new() -> Self {
        Self::default()
    }

    /// Judges a frame captured at `t_ms` and finds the regions worth reading in it
    /// ([`crate::gate`]), of those `read` that are due another look ([`Region::every_ms`]). `round` is
    /// the last one read off the bar.
    pub fn admit<'a>(
        &mut self,
        frame: impl Into<Frame<'a>>,
        t_ms: u64,
        round: Option<Stage>,
        read: impl Fn(Region) -> bool,
    ) -> (Verdict, Vec<Seen<'a>>) {
        let frame = frame.into();
        let screen = Screen::new(frame.width(), frame.height());
        let verdict = {
            let _span = buddy_perf::span("gate");
            self.gate.judge(&gate::look(frame, &screen), round, t_ms)
        };
        let due = Region::ALL.map(|r| self.due(r, t_ms));
        let wanted = |r| place(r).is_some_and(|i| due[i]) && read(r) && verdict.opens(r);
        let seen = self.find(frame, t_ms, wanted);
        for i in seen.iter().filter_map(|s| place(s.meta.region)) {
            self.looked_ms[i] = Some(t_ms);
        }
        (verdict, seen)
    }

    /// Whether a region is to be looked at again in a frame captured at `t_ms`.
    fn due(&self, region: Region, t_ms: u64) -> bool {
        let last = place(region).and_then(|i| self.looked_ms[i]);
        last.is_none_or(|last| t_ms.saturating_sub(last) + EARLY_MS >= region.every_ms())
    }

    /// Cuts every region out of a frame captured at `t_ms`, whatever it shows. Regions wholly off
    /// the frame, those that aren't showing ([`pipelines::shown`]), and cuts whose meta wouldn't
    /// load back ([`CutMeta::check`]) are left out.
    pub fn cut<'a>(&mut self, frame: impl Into<Frame<'a>>, t_ms: u64) -> Vec<Cut> {
        let seen = self.find(frame.into(), t_ms, |_| true);
        seen.iter().map(Seen::cut).collect()
    }

    pub(crate) fn find<'a>(
        &mut self,
        frame: Frame<'a>,
        t_ms: u64,
        wanted: impl Fn(Region) -> bool,
    ) -> Vec<Seen<'a>> {
        if Region::ON_HUD.into_iter().any(&wanted)
            && let Some(dx) = buddy_vision::shop::hud_offset(frame)
        {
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
                let pixels = frame.part(r);
                let meta = CutMeta {
                    region,
                    t_ms,
                    frame_width,
                    frame_height,
                    hud_dx: self.hud_dx,
                    x: r.x,
                    y: r.y,
                };
                meta.check(pixels.dimensions()).ok()?;
                Some(Seen { meta, pixels })
            })
            .collect()
    }

    /// The next frame isn't from the same run.
    pub fn reset(&mut self) {
        *self = Self::new();
    }
}

/// A region's place in [`Region::ALL`].
fn place(region: Region) -> Option<usize> {
    Region::ALL.iter().position(|&r| r == region)
}

#[cfg(test)]
mod tests {
    use image::RgbaImage;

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
        let (whole, empty) = (RgbaImage::new(3440, 1440), RgbaImage::new(0, 0));
        let (verdict, cuts) = Ingress::new().admit(&whole, 7, None, |_| true);
        assert_eq!(verdict, Verdict::default());
        assert!(cuts.is_empty());
        let (_, cuts) = Ingress::new().admit(&empty, 7, None, |_| true);
        assert!(cuts.is_empty());
    }

    #[test]
    fn only_the_board_is_due_every_frame() {
        let mut ingress = Ingress::new();
        let board = place(Region::Board).unwrap();
        let level = place(Region::Level).unwrap();
        for (t_ms, due) in [(1_000, true), (1_033, false), (1_066, false), (1_100, true)] {
            assert!(ingress.due(Region::Board, t_ms));
            assert_eq!(ingress.due(Region::Level, t_ms), due, "{t_ms}");
            ingress.looked_ms[board] = Some(t_ms);
            if due {
                ingress.looked_ms[level] = Some(t_ms);
            }
        }
    }

    #[test]
    fn a_frame_too_small_for_a_region_leaves_it_out() {
        assert!(Ingress::new().cut(&RgbaImage::new(0, 0), 7).is_empty());
        for c in Ingress::new().cut(&RgbaImage::new(40, 30), 7) {
            assert!(c.meta.check(c.image.dimensions()).is_ok());
        }
    }
}
