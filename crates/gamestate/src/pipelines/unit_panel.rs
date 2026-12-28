//! The panel a right-click on a unit opens at the right of the screen, anyone's unit: its art with
//! its traits listed over it, its name on a plate of its cost's colour, and under those its health,
//! items and ability, which aren't read.
//!
//! The traits say whether the champion has Collab this game, as a shop card's do
//! ([`buddy_planner::collab`]). They are white letters over art, so what's read is how white each
//! pixel is. There are up to three, the last always on the same line, and Collab after a champion's
//! own.

use std::sync::Arc;

use buddy_planner::{ShopNames, SlotKind};
use buddy_vision::ocr::TextReader;
use image::{Rgba, RgbaImage};

use crate::cut::{Cut, Region};
use crate::pipeline::Pipeline;
use crate::pixel::{Stretch, darkest};
use crate::set;
use crate::state::{PanelUnit, Reading};
use crate::text::{self, Word};

// Reference units, from the region's corner.

/// The middle of each trait's line, and of the name's; and how far from it a word's middle may be.
const TRAIT_Y: [f32; 3] = [37.0, 88.0, 139.0];
const NAME_Y: f32 = 192.0;
const NEAR: f32 = 16.0;
/// Where the letters of the traits, right of their icons, and of the name begin, and where the
/// longest end.
const TRAIT_X: f32 = 72.0;
const NAME_X: f32 = 26.0;
const END_X: f32 = 246.0;
/// A pixel's darkest channel where it holds no ink, and where it's all ink.
const INK: (f32, f32) = (110.0, 210.0);
/// How much it's scaled up for the OS engine, which misses a whole line at one and not at another.
const SCALES: [f32; 4] = [2.0, 1.5, 2.5, 3.0];

pub struct UnitPanelPipeline {
    pub ocr: Arc<dyn TextReader>,
}

impl Pipeline for UnitPanelPipeline {
    fn region(&self) -> Region {
        Region::UnitPanel
    }

    fn read(&mut self, cut: &Cut) -> Reading {
        let ink = ink(&cut.in_units());
        let mut unit = None;
        for scale in SCALES {
            let read = self.unit(&ink, scale);
            unit = read.or(unit);
            if unit.as_ref().is_some_and(|u| u.collab.is_some()) {
                break;
            }
        }
        Reading::UnitPanel { unit }
    }
}

impl UnitPanelPipeline {
    /// The unit whose name and traits are in `ink`, read at `scale`.
    fn unit(&self, ink: &RgbaImage, scale: f32) -> Option<PanelUnit> {
        let words = text::read(self.ocr.as_ref(), ink, scale);
        let unit_id = named(&line(&words, NAME_Y))?;
        let mut lines = TRAIT_Y.map(|y| line(&words, y)).to_vec();
        // The last is Collab's when it has it, so without that one nothing says it hasn't.
        let last_read = lines.last().is_some_and(|l| !l.is_empty());
        lines.retain(|l| !l.is_empty());
        let groups = set::collab().filter(|_| last_read);
        let collab = groups.and_then(|g| g.says(set::catalog(), &unit_id, &lines));
        Some(PanelUnit { unit_id, collab })
    }
}

/// The panel's letters alone, white on black.
fn ink(image: &RgbaImage) -> RgbaImage {
    let ink = Stretch::new(INK.0, INK.1);
    let on_line = |x: f32, y: f32| {
        let near = |middle: f32| (y - middle).abs() < NEAR;
        x < END_X
            && (x >= TRAIT_X && TRAIT_Y.iter().any(|&t| near(t)) || x >= NAME_X && near(NAME_Y))
    };
    RgbaImage::from_fn(image.width(), image.height(), |x, y| {
        let v = if on_line(x as f32, y as f32) {
            ink.channel(f32::from(darkest(image.get_pixel(x, y))))
        } else {
            0
        };
        Rgba([v, v, v, 255])
    })
}

/// The words of the line whose middle is at `y`.
fn line(words: &[Word], y: f32) -> String {
    text::join(words.iter().filter(|w| (w.y + w.h / 2.0 - y).abs() < NEAR))
}

/// The champion that goes by a name, if only one does.
fn named(name: &str) -> Option<String> {
    let names = ShopNames::new(set::catalog());
    match names.classify(name, true) {
        (SlotKind::Resolved, mut ids, _) => ids.pop(),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use buddy_vision::VisionError;
    use buddy_vision::ocr::OcrLine;

    use super::*;
    use crate::cut::CutMeta;
    use crate::layout::Screen;

    /// An engine that finds these words, each on a line of the panel.
    struct Lines(Vec<(f32, &'static str)>);

    impl TextReader for Lines {
        fn read(&self, image: &RgbaImage) -> Result<Vec<OcrLine>, VisionError> {
            // As `text::read` scales and pads it.
            let margin = 24.0;
            let scale = (image.width() as f32 - 2.0 * margin) / 280.0;
            let word = |&(y, text): &(f32, &str)| Word {
                text: text.into(),
                x: 80.0 * scale + margin,
                y: (y - 8.0) * scale + margin,
                w: 60.0 * scale,
                h: 16.0 * scale,
            };
            let words = self.0.iter().map(word).collect();
            Ok(vec![OcrLine { words }])
        }
    }

    fn read(lines: &[(f32, &'static str)]) -> Option<PanelUnit> {
        let region = Region::UnitPanel;
        let at = region.px(&Screen::new(3440, 1440));
        let cut = Cut {
            image: RgbaImage::new(at.w, at.h),
            meta: CutMeta {
                region,
                t_ms: 1,
                frame_width: 3440,
                frame_height: 1440,
                hud_dx: 0.0,
                x: at.x,
                y: at.y,
            },
        };
        let ocr = Arc::new(Lines(lines.to_vec()));
        match (UnitPanelPipeline { ocr }).read(&cut) {
            Reading::UnitPanel { unit } => unit,
            r => panic!("{r:?}"),
        }
    }

    #[test]
    fn a_panel_says_whether_its_champion_has_collab() {
        let [first, second, last] = TRAIT_Y;
        let zeri = |collab| {
            let unit_id = "DA_Zeri19".into();
            Some(PanelUnit { unit_id, collab })
        };
        let without = read(&[(second, "Goth"), (last, "Swiftstriker"), (NAME_Y, "Zeri")]);
        assert_eq!(without, zeri(Some(false)));
        let with = [
            (first, "Goth"),
            (second, "Swiftstriker"),
            (last, "Collab"),
            (NAME_Y, "Zeri"),
        ];
        assert_eq!(read(&with), zeri(Some(true)));
        // The last line missed, and the first.
        let missed = [(first, "Goth"), (second, "Swiftstriker"), (NAME_Y, "Zeri")];
        assert_eq!(read(&missed), zeri(None));
        assert_eq!(
            read(&[(last, "Swiftstriker"), (NAME_Y, "Zeri")]),
            zeri(None)
        );
        assert_eq!(read(&[(last, "Collab"), (NAME_Y, "Nobody")]), None);
    }
}
