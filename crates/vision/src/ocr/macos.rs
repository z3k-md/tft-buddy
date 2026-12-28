//! Apple's Vision framework: on the device, and nothing shipped with the app.

use std::ptr;

use image::RgbaImage;
use objc2::AnyThread;
use objc2::rc::autoreleasepool;
use objc2_core_foundation::{CFData, CFRetained, CGRect};
use objc2_core_graphics::{
    CGBitmapInfo, CGColorRenderingIntent, CGColorSpace, CGDataProvider, CGImage, CGImageAlphaInfo,
    kCGColorSpaceSRGB,
};
use objc2_foundation::{NSArray, NSDictionary, NSRange, NSString};
use objc2_vision::{
    VNImageRequestHandler, VNRecognizeTextRequest, VNRecognizedText, VNRequestTextRecognitionLevel,
};

use super::{OcrLine, OcrWord, TextReader, words_utf16};
use crate::VisionError;

/// English text recognition by the operating system.
pub struct OsOcr;

impl OsOcr {
    pub fn new() -> Result<Self, VisionError> {
        Ok(Self)
    }

    /// Has Vision load its models. That takes about a tenth of a second in each process, and half
    /// a minute when macOS has yet to compile them for the app. Until it's done a read waits.
    pub fn warm(&self) -> Result<(), VisionError> {
        // Without letters in it, it never gets to reading them: "HILL", in strokes.
        let mut image = RgbaImage::from_pixel(220, 80, image::Rgba([255; 4]));
        let strokes = [
            (30, 20, 6, 40),
            (50, 20, 6, 40),
            (36, 37, 14, 6),
            (76, 20, 6, 40),
            (102, 20, 6, 40),
            (108, 54, 18, 6),
            (146, 20, 6, 40),
            (152, 54, 18, 6),
        ];
        for (x, y, w, h) in strokes {
            for (x, y) in (x..x + w).flat_map(|x| (y..y + h).map(move |y| (x, y))) {
                image.put_pixel(x, y, image::Rgba([0, 0, 0, 255]));
            }
        }
        autoreleasepool(|_| {
            recognize(&image, VNRequestTextRecognitionLevel::Accurate)?;
            recognize(&image, VNRequestTextRecognitionLevel::Fast)
        })
        .map(drop)
    }
}

impl TextReader for OsOcr {
    fn read(&self, image: &RgbaImage) -> Result<Vec<OcrLine>, VisionError> {
        let size = image.dimensions();
        if size.0 == 0 || size.1 == 0 {
            return Ok(Vec::new());
        }
        let _span = buddy_perf::span("ocr").size(size);
        // The reader's threads have no pool of their own to free what Vision leaves behind.
        autoreleasepool(|_| {
            let lines = recognize(image, VNRequestTextRecognitionLevel::Accurate)?;
            if !lines.is_empty() {
                return Ok(lines);
            }
            // It reads words, and passes over a row of single digits. The fast engine goes letter
            // by letter.
            recognize(image, VNRequestTextRecognitionLevel::Fast)
        })
    }
}

fn recognize(
    image: &RgbaImage,
    level: VNRequestTextRecognitionLevel,
) -> Result<Vec<OcrLine>, VisionError> {
    let picture =
        picture(image).ok_or_else(|| VisionError::Ocr("couldn't make a picture".into()))?;
    let request = VNRecognizeTextRequest::new();
    request.setRecognitionLevel(level);
    // Names aren't words: correcting them to English ones loses them.
    request.setUsesLanguageCorrection(false);
    request.setRecognitionLanguages(&NSArray::from_retained_slice(&[NSString::from_str(
        "en-US",
    )]));
    // SAFETY: no options, so none of the wrong type.
    let handler = unsafe {
        VNImageRequestHandler::initWithCGImage_options(
            VNImageRequestHandler::alloc(),
            &picture,
            &NSDictionary::new(),
        )
    };
    let recognize = buddy_perf::span("ocr.recognize").size(image.dimensions());
    let requests = NSArray::from_slice(&[request.as_ref()]);
    handler
        .performRequests_error(&requests)
        .map_err(|e| VisionError::Ocr(e.localizedDescription().to_string()))?;
    drop(recognize);

    let found = request.results().map(|r| r.to_vec()).unwrap_or_default();
    let best = found
        .iter()
        // Vision also reads text that's upside down, and takes "9 9 9" for "6 6 6" that way.
        // SAFETY: plain reads.
        .filter(|f| unsafe { f.topLeft().y > f.bottomLeft().y })
        .filter_map(|f| f.topCandidates(1).firstObject());
    Ok(best
        .map(|text| line(&text, image.dimensions()))
        .filter(|l| !l.words.is_empty())
        .collect())
}

/// A line's words, each where Vision says its letters are.
fn line(text: &VNRecognizedText, (w, h): (u32, u32)) -> OcrLine {
    let string = text.string().to_string();
    let word = |(start, len, word): (usize, usize, &str)| {
        // SAFETY: the range is of whole letters of the text's own string.
        let at = unsafe { text.boundingBoxForRange_error(NSRange::new(start, len)) }.ok()?;
        // SAFETY: a plain read.
        let CGRect { origin, size } = unsafe { at.boundingBox() };
        // Fractions of the picture, from its bottom left.
        Some(OcrWord {
            text: word.to_owned(),
            x: (origin.x * f64::from(w)) as f32,
            y: ((1.0 - origin.y - size.height) * f64::from(h)) as f32,
            w: (size.width * f64::from(w)) as f32,
            h: (size.height * f64::from(h)) as f32,
        })
    };
    OcrLine {
        words: words_utf16(&string).filter_map(word).collect(),
    }
}

fn picture(image: &RgbaImage) -> Option<CFRetained<CGImage>> {
    let (w, h) = image.dimensions();
    let pixels = CGDataProvider::with_cf_data(Some(&CFData::from_bytes(image.as_raw())))?;
    // SAFETY: a constant of the system's.
    let srgb = CGColorSpace::with_name(Some(unsafe { kCGColorSpaceSRGB }))?;
    // SAFETY: the pixels are `h` rows of `w` times four bytes, and there's no decode array.
    unsafe {
        CGImage::new(
            w as usize,
            h as usize,
            8,
            32,
            w as usize * 4,
            Some(&srgb),
            CGBitmapInfo(CGImageAlphaInfo::NoneSkipLast.0),
            Some(&pixels),
            ptr::null(),
            false,
            CGColorRenderingIntent::RenderingIntentDefault,
        )
    }
}
