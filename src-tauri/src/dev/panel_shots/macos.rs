//! The panel's page through WKWebView's snapshot, and how long the player's hands are still.

use std::sync::mpsc;
use std::time::Duration;

use block2::RcBlock;
use objc2_app_kit::{NSBitmapImageFileType, NSBitmapImageRep, NSImage};
use objc2_core_graphics::{CGEventSource, CGEventSourceStateID, CGEventType};
use objc2_foundation::{NSData, NSDictionary, NSError};
use objc2_web_kit::WKWebView;
use tauri::{AppHandle, Manager};

/// How long since the last mouse or keyboard input: only when it was, never what it was.
pub fn input_idle() -> Duration {
    /// `kCGAnyInputEventType`.
    const ANY: CGEventType = CGEventType(u32::MAX);
    let seconds = CGEventSource::seconds_since_last_event_type(
        CGEventSourceStateID::CombinedSessionState,
        ANY,
    );
    Duration::try_from_secs_f64(seconds).unwrap_or(Duration::MAX)
}

/// The panel's page as a PNG.
pub fn shoot(app: &AppHandle) -> Result<Vec<u8>, String> {
    let window = app
        .get_webview_window(crate::windows::panel::LABEL)
        .ok_or("no panel window")?;
    let (tx, rx) = mpsc::channel::<Result<Vec<u8>, String>>();
    // Runs on the main thread, where the snapshot also completes.
    window
        .with_webview(move |webview| {
            let done = RcBlock::new(move |image: *mut NSImage, error: *mut NSError| {
                // SAFETY: each is null or an object that lives through this call.
                let shot = match unsafe { (image.as_ref(), error.as_ref()) } {
                    (Some(image), _) => image
                        .TIFFRepresentation()
                        .map(|tiff| tiff.to_vec())
                        .ok_or("no picture in it".to_owned()),
                    (_, Some(error)) => Err(error.localizedDescription().to_string()),
                    _ => Err("no answer".to_owned()),
                };
                let _ = tx.send(shot);
            });
            // SAFETY: the panel's own page, on the main thread, and a block that takes what this
            // passes it.
            unsafe {
                if let Some(page) = webview.inner().cast::<WKWebView>().as_ref() {
                    page.takeSnapshotWithConfiguration_completionHandler(None, &done);
                }
            }
        })
        .map_err(|e| e.to_string())?;
    let tiff = rx
        .recv_timeout(Duration::from_secs(3))
        .map_err(|_| "the capture didn't finish".to_owned())??;
    // On this thread: it takes about 70 ms, and the main one brings the panel its mouse.
    objc2::rc::autoreleasepool(|_| png(tiff)).ok_or("no picture in it".to_owned())
}

fn png(tiff: Vec<u8>) -> Option<Vec<u8>> {
    let bitmap = NSBitmapImageRep::imageRepWithData(&NSData::from_vec(tiff))?;
    // SAFETY: no properties, so none of the wrong type.
    let png = unsafe {
        bitmap.representationUsingType_properties(NSBitmapImageFileType::PNG, &NSDictionary::new())
    };
    Some(png?.to_vec())
}
