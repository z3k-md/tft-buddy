//! What several modules' tests share: painters, and engines that read what they're told to.

use std::collections::VecDeque;
use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;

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

/// A unit of the player's as a board shows it, with no picture to know it by.
pub fn unit(spot: Spot, star: u8) -> BoardUnit {
    BoardUnit {
        place: spot.place(),
        spot,
        star: Some(star),
        unit_id: None,
        size: USUAL_SIZE,
        look: None,
        bar: Px::default(),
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
    let (frame_width, frame_height) = (3440, 1440);
    let at = region.px(&Screen::new(frame_width, frame_height));
    let meta = CutMeta {
        region,
        t_ms: 1,
        frame_width,
        frame_height,
        hud_dx: 0.0,
        x: at.x,
        y: at.y,
    };
    Cut { image, meta }
}

/// A fresh folder with a cut in it, `<dir>/g/gold/1.png` and `.json`.
pub fn scratch(name: &str) -> (PathBuf, PathBuf) {
    let dir = std::env::temp_dir().join(format!(
        "buddy-dataset-{name}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    ));
    let png = dir.join("g/gold/1.png");
    fs::create_dir_all(png.parent().unwrap()).unwrap();
    fs::write(&png, b"png").unwrap();
    fs::write(png.with_extension("json"), b"{}").unwrap();
    (dir, png)
}
