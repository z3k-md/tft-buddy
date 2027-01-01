//! What several modules' tests share: painters, and engines that read what they're told to.

use std::collections::VecDeque;
use std::fs;
use std::ops::Deref;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering};

use buddy_vision::VisionError;
use buddy_vision::ocr::{OcrLine, OcrWord, TextReader};
use image::{Rgba, RgbaImage};

use crate::cut::{Cut, CutMeta, Region};
use crate::layout::{Px, Screen};
use crate::sight::USUAL_SIZE;
use crate::state::{BoardUnit, Spot};

/// Fills a box of an image with one colour.
pub fn fill(image: &mut RgbaImage, x: u32, y: u32, w: u32, h: u32, [r, g, b]: [u8; 3]) {
    for yy in y..y + h {
        for xx in x..x + w {
            image.put_pixel(xx, yy, Rgba([r, g, b, 255]));
        }
    }
}

/// A black frame with the shape of a round label ("2-1") where the expanded round bar shows it, so
/// it's of a match and the stage pipeline has something to read.
pub fn with_round() -> RgbaImage {
    let mut frame = RgbaImage::new(3440, 1440);
    // Two digits and a dash between them.
    for (x, y, w, h) in [(1466, 14, 13, 19), (1483, 25, 6, 3), (1492, 14, 13, 19)] {
        fill(&mut frame, x, y, w, h, [230, 220, 200]);
    }
    frame
}

/// A mask drawn in rows of `#` and `.`, and its size.
pub fn grid(rows: &[&str]) -> (Vec<bool>, u32, u32) {
    let ink = rows.concat().chars().map(|c| c == '#').collect();
    (ink, rows[0].len() as u32, rows.len() as u32)
}

/// The health bar of a unit standing on a spot. One with more stars is larger, so it hangs higher.
pub fn bar_over(spot: Spot, star: u8) -> Px {
    let (x, y) = match spot {
        Spot::Hex { row, column } => (1_200 + 165 * u32::from(column), 450 + 105 * u32::from(row)),
        Spot::Bench(slot) => (900 + 163 * u32::from(slot), 955),
    };
    Px {
        x,
        y: y - 12 * u32::from(star),
        w: 116,
        h: 9,
    }
}

/// A unit of the player's as a board shows it, with no picture to know it by.
pub fn unit(spot: Spot, star: u8) -> BoardUnit {
    BoardUnit {
        spot,
        star: Some(star),
        unit_id: None,
        size: USUAL_SIZE,
        look: None,
        bar: bar_over(spot, star),
        body: Px::default(),
    }
}

/// A read of one word that fills the image.
pub fn one_word(text: &str, image: &RgbaImage) -> Vec<OcrLine> {
    let word = OcrWord {
        text: text.into(),
        x: 0.0,
        y: 0.0,
        w: image.width() as f32,
        h: image.height() as f32,
    };
    vec![OcrLine { words: vec![word] }]
}

/// An engine that reads the same word in everything.
pub struct Says(pub &'static str);

impl TextReader for Says {
    fn read(&self, image: &RgbaImage) -> Result<Vec<OcrLine>, VisionError> {
        Ok(one_word(self.0, image))
    }
}

/// An engine that reads one text after another, and then nothing.
pub struct SaysEach(Mutex<VecDeque<&'static str>>);

impl SaysEach {
    pub fn of(reads: &[&'static str]) -> Self {
        Self(Mutex::new(reads.iter().copied().collect()))
    }
}

impl TextReader for SaysEach {
    fn read(&self, image: &RgbaImage) -> Result<Vec<OcrLine>, VisionError> {
        let next = self.0.lock().unwrap().pop_front();
        Ok(one_word(next.unwrap_or_default(), image))
    }
}

/// An image as the cut of a region, in a window 3440 by 1440 pixels.
pub fn cut(region: Region, image: RgbaImage) -> Cut {
    let meta = meta(region, 1);
    let at = region.px(&Screen::new(meta.frame_width, meta.frame_height));
    let meta = CutMeta {
        x: at.x,
        y: at.y,
        ..meta
    };
    Cut { image, meta }
}

/// The meta of a cut from the corner of such a window.
pub fn meta(region: Region, t_ms: u64) -> CutMeta {
    CutMeta {
        region,
        t_ms,
        frame_width: 3440,
        frame_height: 1440,
        hud_dx: 0.0,
        x: 0,
        y: 0,
    }
}

/// An empty folder of a test's own, which goes when the test ends, passed or failed.
pub struct TempDir(PathBuf);

impl TempDir {
    pub fn new() -> Self {
        static MADE: AtomicU32 = AtomicU32::new(0);
        let n = MADE.fetch_add(1, Ordering::Relaxed);
        let name = format!("buddy-gamestate-{}-{n}", std::process::id());
        let dir = std::env::temp_dir().join(name);
        // One that an earlier process of the same id left.
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("a folder");
        Self(dir)
    }
}

impl Deref for TempDir {
    type Target = Path;

    fn deref(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// A folder with a cut in it, `<dir>/g/gold/1.png` and `.json`.
pub fn scratch() -> (TempDir, PathBuf) {
    let dir = TempDir::new();
    let png = dir.join("g/gold/1.png");
    fs::create_dir_all(png.parent().unwrap()).unwrap();
    fs::write(&png, b"png").unwrap();
    fs::write(png.with_extension("json"), b"{}").unwrap();
    (dir, png)
}
