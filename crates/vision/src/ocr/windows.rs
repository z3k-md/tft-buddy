//! Windows' own text recognition (Windows.Media.Ocr).

use image::RgbaImage;
use windows::Globalization::Language;
use windows::Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap};
use windows::Media::Ocr::OcrEngine;
use windows::Storage::Streams::DataWriter;
use windows::Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize};
use windows::core::HSTRING;

use super::{OcrLine, OcrWord, TextReader};
use crate::VisionError;

fn win(e: windows::core::Error) -> VisionError {
    VisionError::Ocr(e.message().to_string())
}

/// Windows has no engine to give: with no language for one, it says so without an error.
fn no_engine(e: windows::core::Error) -> VisionError {
    if e.code().is_ok() {
        return VisionError::Ocr("no language that Windows can read is installed".into());
    }
    win(e)
}

pub struct OsOcr {
    engine: OcrEngine,
    max_dimension: u32,
}

impl OsOcr {
    /// An English OCR engine, falling back to the user's profile languages.
    pub fn new() -> Result<Self, VisionError> {
        // SAFETY: no pointers. Harmless if this thread already joined an apartment.
        unsafe {
            let _ = RoInitialize(RO_INIT_MULTITHREADED);
        }
        let engine = Language::CreateLanguage(&HSTRING::from("en-US"))
            .and_then(|lang| OcrEngine::TryCreateFromLanguage(&lang))
            .or_else(|_| OcrEngine::TryCreateFromUserProfileLanguages())
            .map_err(no_engine)?;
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_language_to_read_is_told_as_such() {
        let told = no_engine(windows::core::Error::empty()).to_string();
        assert_eq!(told, "OCR: no language that Windows can read is installed");
    }
}
