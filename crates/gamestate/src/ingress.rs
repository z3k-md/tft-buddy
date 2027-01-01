//! The ingress: judges each frame ([`crate::gate`]) and finds what's worth reading in it, one part
//! per region, for the pipelines. A part lies in the frame until it's cut out ([`Seen::cut`]): most
//! look the same as the last one, and then nothing is copied. The frame itself is the caller's to
//! drop: nothing here keeps it.

use buddy_vision::Frame;

use crate::cut::{Cut, CutMeta, Region, Seen};
use crate::gate::{self, Gate, Scene, Verdict};
use crate::layout::Screen;
use crate::pipelines;
use crate::state::Stage;

#[derive(Default)]
pub struct Ingress {
    /// The bottom HUD's offset where it was last found, reference units. The HUD regions move
    /// with it; frames without a shop on screen keep the last one.
    hud_dx: f32,
    gate: Gate,
    /// What the last frame judged showed, and when the last one that was looked at whole was
    /// captured, Unix ms.
    verdict: Verdict,
    whole_ms: Option<u64>,
}

/// What there is to look at in a frame before it's judged.
pub enum Due<'a> {
    /// All of it: the gate judges it anew ([`Ingress::admit`]).
    Whole,
    /// Only the board, as the last frame that was judged showed it open. If it looks as it did, the
    /// frame has nothing else to say.
    Board(Seen<'a>),
    Nothing,
}

/// How often a frame is looked at whole. Of the ones between only the board is: units are dragged about
/// in a moment, while everything else changes seldom and stays. And the names in the player list are
/// told by how many looks agree, so looks that show the same thing would count for more than they say.
const WHOLE_EVERY_MS: u64 = 100;
/// How much sooner than that is soon enough: frames never come evenly, and one a little early is better
/// than the one after.
const EARLY_MS: u64 = 15;

impl Ingress {
    pub fn new() -> Self {
        Self::default()
    }

    /// What there is to look at in a frame captured at `t_ms`.
    pub fn due<'a>(&mut self, frame: impl Into<Frame<'a>>, t_ms: u64) -> Due<'a> {
        if self.whole(t_ms) {
            return Due::Whole;
        }
        let open = self.verdict.opens(Region::Board);
        let board = self.find(frame.into(), t_ms, |r| open && r == Region::Board);
        board.into_iter().next().map_or(Due::Nothing, Due::Board)
    }

    /// What the last frame judged showed.
    pub fn scene(&self) -> Scene {
        self.verdict.scene
    }

    /// Whether a frame captured at `t_ms` is to be looked at whole.
    fn whole(&self, t_ms: u64) -> bool {
        let last = self.whole_ms;
        last.is_none_or(|last| t_ms.saturating_sub(last) + EARLY_MS >= WHOLE_EVERY_MS)
    }

    /// Judges a frame captured at `t_ms` and finds the regions worth reading in it
    /// ([`crate::gate`]), of those `read`: only the board between two frames looked at whole. `round`
    /// is the last one read off the bar.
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
            let cues = gate::look(frame, &screen);
            let covered = || gate::covered(frame, &screen);
            self.gate.judge(&cues, round, t_ms, covered)
        };
        self.verdict = verdict;
        let whole = self.whole(t_ms);
        if whole {
            self.whole_ms = Some(t_ms);
        }
        let due = |r| whole || r == Region::Board;
        let seen = self.find(frame, t_ms, |r| due(r) && read(r) && verdict.opens(r));
        (verdict, seen)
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
    fn between_frames_looked_at_whole_only_the_board_is() {
        let frame = RgbaImage::new(1920, 1080);
        let mut ingress = Ingress::new();
        for (t_ms, whole) in [
            (1_000, true),
            (1_033, false),
            (1_066, false),
            (1_100, true),
            (1_190, true),
        ] {
            let due = ingress.due(&frame, t_ms);
            assert_eq!(matches!(due, Due::Whole), whole, "{t_ms}");
            ingress.admit(&frame, t_ms, None, |_| true);
        }
        // The board is there while it's open.
        assert!(matches!(ingress.due(&frame, 1_200), Due::Nothing));
        ingress.verdict.board = true;
        let Due::Board(board) = ingress.due(&frame, 1_200) else {
            panic!("no board");
        };
        assert_eq!(board.region(), Region::Board);
    }

    #[test]
    fn a_frame_too_small_for_a_region_leaves_it_out() {
        assert!(Ingress::new().cut(&RgbaImage::new(0, 0), 7).is_empty());
        for c in Ingress::new().cut(&RgbaImage::new(40, 30), 7) {
            assert!(c.meta.check(c.image.dimensions()).is_ok());
        }
    }
}
