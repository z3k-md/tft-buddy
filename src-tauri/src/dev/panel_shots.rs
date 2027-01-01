//! Dev builds screenshot the planner panel while it's open, about once a second as long as it
//! changes, so a change to the UI can be discussed against what was just on it. The page says when it
//! may look different (src/panel/shots.ts): one that stands still costs nothing. A capture holds up
//! the panel's mouse input (about 90 ms on Windows, 30 on a Mac), so each one waits until the
//! player's hands are still ([`QUIET`]): never mid-drag.
//!
//! The panel's own page is captured (WebView2's CapturePreview, or WKWebView's snapshot on a Mac):
//! never the game or another window. A frame the same as the last one is skipped, and only the newest
//! [`KEEP`] stay, as `<unix ms>.png` in [`FOLDER`].

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use buddy_link::now_ms;
use tauri::AppHandle;
#[cfg(any(windows, target_os = "macos"))]
use tauri::Manager;

use crate::threads;

pub const FOLDER: &str = "panel-shots";
/// How many screenshots are kept; older ones are deleted.
const KEEP: usize = 300;
const EVERY: Duration = Duration::from_secs(1);
/// How long the mouse and keyboard must have been still before a screenshot.
const QUIET: Duration = Duration::from_millis(400);
/// How often a screenshot that is due checks for that.
const QUIET_POLL: Duration = Duration::from_millis(50);

/// The panel may look different since the last screenshot.
static CHANGED: AtomicBool = AtomicBool::new(true);

/// From the panel's page, in dev builds.
#[tauri::command]
pub fn panel_changed() {
    CHANGED.store(true, Ordering::Relaxed);
}

/// Screenshots the panel, [`EVERY`] at most, while it's open and changes, for the life of the app.
pub fn start(app: AppHandle, dir: PathBuf) {
    let shown = dir.display().to_string();
    let started = threads::spawn("buddy-panel-shots", "the panel screenshots", move || {
        let mut last = None;
        let mut failed = false;
        loop {
            std::thread::sleep(EVERY);
            while crate::windows::panel::is_open() && input_idle() < QUIET {
                std::thread::sleep(QUIET_POLL);
            }
            if !crate::windows::panel::is_open() {
                CHANGED.store(true, Ordering::Relaxed);
                continue;
            }
            // Said once: it would repeat every second.
            if let Err(e) = shoot_changed(&CHANGED, &mut last, &dir, || shoot(&app))
                && !std::mem::replace(&mut failed, true)
            {
                log::warn!("couldn't screenshot the panel: {e}");
            }
        }
    });
    if started {
        log::info!("dev: screenshotting the open panel into {shown}");
    }
}

/// Saves a screenshot if the panel has `changed` and looks different from the `last`. One that fails
/// is still due.
fn shoot_changed(
    changed: &AtomicBool,
    last: &mut Option<Vec<u8>>,
    dir: &Path,
    shoot: impl FnOnce() -> Result<Vec<u8>, String>,
) -> Result<(), String> {
    // Before the screenshot: what changes during it is for the next.
    if !changed.swap(false, Ordering::Relaxed) {
        return Ok(());
    }
    let _span = buddy_perf::span("panel_shot");
    let saved = shoot().and_then(|png| {
        if last.as_ref() != Some(&png) {
            save(dir, &png).map_err(|e| e.to_string())?;
            *last = Some(png);
        }
        Ok(())
    });
    saved.inspect_err(|_| changed.store(true, Ordering::Relaxed))
}

/// How long since the last mouse or keyboard input: only when it was, never what it was.
#[cfg(windows)]
fn input_idle() -> Duration {
    use windows::Win32::System::SystemInformation::GetTickCount;
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};

    let mut last = LASTINPUTINFO {
        cbSize: size_of::<LASTINPUTINFO>() as u32,
        dwTime: 0,
    };
    // SAFETY: `last` is ours and says its own size.
    if !unsafe { GetLastInputInfo(&mut last) }.as_bool() {
        return Duration::MAX;
    }
    // SAFETY: no arguments.
    ticks_since(unsafe { GetTickCount() }, last.dwTime)
}

#[cfg(target_os = "macos")]
fn input_idle() -> Duration {
    use objc2_core_graphics::{CGEventSource, CGEventSourceStateID, CGEventType};

    /// `kCGAnyInputEventType`.
    const ANY: CGEventType = CGEventType(u32::MAX);
    let seconds = CGEventSource::seconds_since_last_event_type(
        CGEventSourceStateID::CombinedSessionState,
        ANY,
    );
    Duration::try_from_secs_f64(seconds).unwrap_or(Duration::MAX)
}

#[cfg(not(any(windows, target_os = "macos")))]
fn input_idle() -> Duration {
    Duration::MAX
}

/// From one `GetTickCount` to a later one; the count starts over every 49.7 days. An input newer
/// than `now` (it came in between the two reads) is no time ago.
#[cfg_attr(not(windows), allow(dead_code))]
fn ticks_since(now: u32, then: u32) -> Duration {
    let ms = now.wrapping_sub(then);
    Duration::from_millis(if ms > u32::MAX / 2 { 0 } else { ms.into() })
}

/// Writes one screenshot and deletes the oldest past [`KEEP`].
fn save(dir: &Path, png: &[u8]) -> std::io::Result<()> {
    fs::create_dir_all(dir)?;
    fs::write(dir.join(format!("{}.png", now_ms())), png)?;
    let mut shots: Vec<PathBuf> = fs::read_dir(dir)?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "png"))
        .collect();
    // Same-length millisecond names: by name is by time.
    shots.sort();
    let excess = shots.len().saturating_sub(KEEP);
    for old in &shots[..excess] {
        let _ = fs::remove_file(old);
    }
    Ok(())
}

/// The panel's page as a PNG.
#[cfg(windows)]
fn shoot(app: &AppHandle) -> Result<Vec<u8>, String> {
    use std::sync::mpsc;

    use webview2_com::CapturePreviewCompletedHandler;
    use webview2_com::Microsoft::Web::WebView2::Win32::COREWEBVIEW2_CAPTURE_PREVIEW_IMAGE_FORMAT_PNG;
    use windows::Win32::System::Com::{IStream, STREAM_SEEK_END, STREAM_SEEK_SET};
    use windows::Win32::UI::Shell::SHCreateMemStream;

    /// The whole stream, from its start.
    fn read_all(stream: &IStream) -> windows::core::Result<Vec<u8>> {
        let mut len = 0u64;
        unsafe {
            stream.Seek(0, STREAM_SEEK_END, Some(&mut len))?;
            stream.Seek(0, STREAM_SEEK_SET, None)?;
        }
        let mut bytes = vec![0u8; len as usize];
        let mut filled = 0usize;
        while filled < bytes.len() {
            let mut read = 0u32;
            let rest = &mut bytes[filled..];
            unsafe { stream.Read(rest.as_mut_ptr().cast(), rest.len() as u32, Some(&mut read)) }
                .ok()?;
            if read == 0 {
                break;
            }
            filled += read as usize;
        }
        bytes.truncate(filled);
        Ok(bytes)
    }

    let window = app
        .get_webview_window(crate::windows::panel::LABEL)
        .ok_or("no panel window")?;
    let (tx, rx) = mpsc::channel::<Result<Vec<u8>, String>>();
    // Runs on the main thread, where the capture also completes.
    window
        .with_webview(move |webview| {
            let start = || -> windows::core::Result<()> {
                let core = unsafe { webview.controller().CoreWebView2()? };
                let stream = unsafe { SHCreateMemStream(None) }.ok_or_else(|| {
                    windows::core::Error::from(windows::Win32::Foundation::E_OUTOFMEMORY)
                })?;
                let done = {
                    let (tx, stream) = (tx.clone(), stream.clone());
                    CapturePreviewCompletedHandler::create(Box::new(move |result| {
                        let png = result.and_then(|()| read_all(&stream));
                        let _ = tx.send(png.map_err(|e| e.to_string()));
                        Ok(())
                    }))
                };
                unsafe {
                    core.CapturePreview(
                        COREWEBVIEW2_CAPTURE_PREVIEW_IMAGE_FORMAT_PNG,
                        &stream,
                        &done,
                    )
                }
            };
            if let Err(e) = start() {
                let _ = tx.send(Err(e.to_string()));
            }
        })
        .map_err(|e| e.to_string())?;
    rx.recv_timeout(Duration::from_secs(3))
        .map_err(|_| "the capture didn't finish".to_owned())?
}

/// The panel's page as a PNG.
#[cfg(target_os = "macos")]
fn shoot(app: &AppHandle) -> Result<Vec<u8>, String> {
    use std::sync::mpsc;

    use block2::RcBlock;
    use objc2_app_kit::{NSBitmapImageFileType, NSBitmapImageRep, NSImage};
    use objc2_foundation::{NSData, NSDictionary, NSError};
    use objc2_web_kit::WKWebView;

    fn png(tiff: Vec<u8>) -> Option<Vec<u8>> {
        let bitmap = NSBitmapImageRep::imageRepWithData(&NSData::from_vec(tiff))?;
        // SAFETY: no properties, so none of the wrong type.
        let png = unsafe {
            bitmap.representationUsingType_properties(
                NSBitmapImageFileType::PNG,
                &NSDictionary::new(),
            )
        };
        Some(png?.to_vec())
    }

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

#[cfg(not(any(windows, target_os = "macos")))]
fn shoot(_: &AppHandle) -> Result<Vec<u8>, String> {
    Err("panel screenshots need Windows or a Mac".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::testing::TempDir;

    #[test]
    fn idle_time_survives_the_tick_count_starting_over() {
        assert_eq!(ticks_since(1_000, 600), Duration::from_millis(400));
        assert_eq!(ticks_since(99, u32::MAX - 100), Duration::from_millis(200));
        assert_eq!(ticks_since(600, 601), Duration::ZERO);
    }

    #[test]
    fn a_screenshot_that_fails_is_still_due() {
        let dir = TempDir::new("panel-shots-due");
        let (changed, mut last) = (AtomicBool::new(true), None);
        let mut shoot = |shot: Result<&[u8], &str>| {
            let shot = shot.map(<[u8]>::to_vec).map_err(str::to_owned);
            shoot_changed(&changed, &mut last, &dir, || shot)
        };
        assert!(shoot(Err("it didn't finish")).is_err());
        shoot(Ok(b"page")).unwrap();
        // Nothing changed since.
        shoot(Err("not asked for")).unwrap();
        assert_eq!(fs::read_dir(&*dir).unwrap().count(), 1);
    }

    #[test]
    fn saving_keeps_only_the_newest() {
        let dir = TempDir::new("panel-shots");
        for ms in 0..(KEEP as u64 + 5) {
            fs::write(
                dir.join(format!("{:013}.png", 1_000_000_000_000 + ms)),
                b"x",
            )
            .unwrap();
        }
        save(&dir, b"new").unwrap();
        let mut names: Vec<String> = fs::read_dir(&*dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        assert_eq!(names.len(), KEEP);
        // The 6 oldest went; the new one stayed.
        assert_eq!(names[0], format!("{:013}.png", 1_000_000_000_006u64));
        assert!(fs::read(dir.join(names.last().unwrap())).unwrap() == b"new");
    }
}
