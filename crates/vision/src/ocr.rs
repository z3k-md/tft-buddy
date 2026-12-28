//! Text recognition by the operating system's own engine (Windows.Media.Ocr, or Apple's Vision),
//! which runs on the device and needs nothing shipped with the app.

use std::sync::Arc;

use image::RgbaImage;

use crate::enlarge::inverted_gray;
use crate::layout::Px;
use crate::{Bbox, VisionError};

/// A recognized word, in the coordinates of the image passed to the reader.
#[derive(Debug, Clone, PartialEq)]
pub struct OcrWord {
    pub text: String,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl OcrWord {
    pub fn centre(&self) -> (f32, f32) {
        (self.x + self.w / 2.0, self.y + self.h / 2.0)
    }

    /// The word's centre falls inside `b`, edges included.
    pub fn centre_in(&self, b: &Bbox) -> bool {
        let (cx, cy) = self.centre();
        b.contains(cx, cy)
    }

    /// The word's centre falls inside `r`, edges included.
    pub fn inside(&self, r: Px) -> bool {
        self.centre_in(&r.into())
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct OcrLine {
    pub words: Vec<OcrWord>,
}

/// Words whose centres fall inside a region, joined left to right.
pub fn text_in(lines: &[OcrLine], b: &Bbox) -> String {
    joined(
        lines
            .iter()
            .flat_map(|l| &l.words)
            .filter(|w| w.centre_in(b))
            .collect(),
    )
}

/// Each line's words whose centres fall inside a region, joined left to right: one string per
/// line that has any, top to bottom.
pub fn lines_in(lines: &[OcrLine], b: &Bbox) -> Vec<String> {
    let mut out: Vec<(f32, String)> = lines
        .iter()
        .filter_map(|l| {
            let words: Vec<&OcrWord> = l.words.iter().filter(|w| w.centre_in(b)).collect();
            if words.is_empty() {
                return None;
            }
            let y = words.iter().map(|w| w.y).fold(f32::MAX, f32::min);
            Some((y, joined(words).trim().to_owned()))
        })
        .filter(|(_, t)| !t.is_empty())
        .collect();
    out.sort_by(|a, b| a.0.total_cmp(&b.0));
    out.into_iter().map(|(_, t)| t).collect()
}

/// Words joined left to right.
fn joined(mut words: Vec<&OcrWord>) -> String {
    words.sort_by(|a, b| a.x.total_cmp(&b.x));
    let texts: Vec<&str> = words.iter().map(|w| w.text.as_str()).collect();
    texts.join(" ")
}

/// The words of a line of text, each with where it starts and how long it is in UTF-16 units, as
/// Apple's strings count.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn words_utf16(line: &str) -> impl Iterator<Item = (usize, usize, &str)> {
    let units = |s: &str| s.encode_utf16().count();
    line.split_whitespace().map(move |word| {
        let at = word.as_ptr() as usize - line.as_ptr() as usize;
        (units(&line[..at]), units(word), word)
    })
}

pub trait TextReader: Send + Sync {
    fn read(&self, image: &RgbaImage) -> Result<Vec<OcrLine>, VisionError>;
}

/// A shared reader is one too.
impl<T: TextReader + ?Sized> TextReader for Arc<T> {
    fn read(&self, image: &RgbaImage) -> Result<Vec<OcrLine>, VisionError> {
        (**self).read(image)
    }
}

/// Prepares a crop for OCR: resized by `scale`, then grayscale and inverted. Game text is light on
/// busy, dark art; the OS engine reads best with dark text on a plain light background at a
/// comfortable size.
pub fn prepare(crop: &RgbaImage, scale: f32) -> RgbaImage {
    let _span = buddy_perf::span("ocr.prepare").size(crop.dimensions());
    let (mut w, mut h) = crop.dimensions();
    if scale > 0.0 && (scale - 1.0).abs() > f32::EPSILON {
        w = ((w as f32) * scale).round().max(1.0) as u32;
        h = ((h as f32) * scale).round().max(1.0) as u32;
    }
    inverted_gray(crop, w, h)
}

#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
pub use macos::OsOcr;
#[cfg(windows)]
pub use windows_ocr::OsOcr;

#[cfg(windows)]
mod windows_ocr {
    use windows::Globalization::Language;
    use windows::Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap};
    use windows::Media::Ocr::OcrEngine;
    use windows::Storage::Streams::DataWriter;
    use windows::Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize};
    use windows::core::HSTRING;

    use super::{OcrLine, OcrWord, TextReader};
    use crate::VisionError;
    use image::RgbaImage;

    fn win(e: windows::core::Error) -> VisionError {
        VisionError::Ocr(e.message().to_string())
    }

    pub struct OsOcr {
        engine: OcrEngine,
        max_dimension: u32,
    }

    impl OsOcr {
        /// An English OCR engine, falling back to the user's profile languages.
        pub fn new() -> Result<Self, VisionError> {
            // Harmless if this thread already joined an apartment.
            unsafe {
                let _ = RoInitialize(RO_INIT_MULTITHREADED);
            }
            let engine = Language::CreateLanguage(&HSTRING::from("en-US"))
                .and_then(|lang| OcrEngine::TryCreateFromLanguage(&lang))
                .or_else(|_| OcrEngine::TryCreateFromUserProfileLanguages())
                .map_err(win)?;
            let max_dimension = OcrEngine::MaxImageDimension().map_err(win)?;
            Ok(Self {
                engine,
                max_dimension,
            })
        }
    }

    impl TextReader for OsOcr {
        fn read(&self, image: &RgbaImage) -> Result<Vec<OcrLine>, VisionError> {
            let (w, h) = image.dimensions();
            if w == 0 || h == 0 {
                return Ok(Vec::new());
            }
            if w > self.max_dimension || h > self.max_dimension {
                return Err(VisionError::Ocr(format!(
                    "image {w}x{h} exceeds the OCR limit of {}",
                    self.max_dimension
                )));
            }
            let _span = buddy_perf::span("ocr").size((w, h));
            let mut bgra = image.as_raw().clone();
            for px in bgra.as_chunks_mut::<4>().0 {
                px.swap(0, 2);
            }
            let writer = DataWriter::new().map_err(win)?;
            writer.WriteBytes(&bgra).map_err(win)?;
            let buffer = writer.DetachBuffer().map_err(win)?;
            let bitmap = SoftwareBitmap::CreateCopyFromBuffer(
                &buffer,
                BitmapPixelFormat::Bgra8,
                w as i32,
                h as i32,
            )
            .map_err(win)?;
            // It runs on Windows' own threads: its CPU time shows in theirs.
            let recognize = buddy_perf::span("ocr.recognize").size((w, h));
            let result = self
                .engine
                .RecognizeAsync(&bitmap)
                .map_err(win)?
                .join()
                .map_err(win)?;
            drop(recognize);
            let mut lines = Vec::new();
            for line in result.Lines().map_err(win)? {
                let mut words = Vec::new();
                for word in line.Words().map_err(win)? {
                    let rect = word.BoundingRect().map_err(win)?;
                    words.push(OcrWord {
                        text: word.Text().map_err(win)?.to_string(),
                        x: rect.X,
                        y: rect.Y,
                        w: rect.Width,
                        h: rect.Height,
                    });
                }
                lines.push(OcrLine { words });
            }
            Ok(lines)
        }
    }

    // SAFETY: OcrEngine is an agile WinRT object; recognition calls are independent.
    unsafe impl Send for OsOcr {}
    unsafe impl Sync for OsOcr {}
}

/// Stand-in for platforms without an OCR engine: reads nothing.
pub struct NoOcr;

impl TextReader for NoOcr {
    fn read(&self, _image: &RgbaImage) -> Result<Vec<OcrLine>, VisionError> {
        Ok(Vec::new())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_are_found_by_utf16_units() {
        let words: Vec<_> = words_utf16(" Dr.  Mundo é😀 K/DA").collect();
        assert_eq!(
            words,
            [
                (1, 3, "Dr."),
                (6, 5, "Mundo"),
                (12, 3, "é😀"),
                (16, 4, "K/DA")
            ]
        );
    }
}
