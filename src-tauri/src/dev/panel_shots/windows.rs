//! The panel's page through WebView2's CapturePreview, and how long the player's hands are still.

use std::sync::mpsc;
use std::time::Duration;

use tauri::{AppHandle, Manager};
use webview2_com::CapturePreviewCompletedHandler;
use webview2_com::Microsoft::Web::WebView2::Win32::COREWEBVIEW2_CAPTURE_PREVIEW_IMAGE_FORMAT_PNG;
use windows::Win32::Foundation::E_OUTOFMEMORY;
use windows::Win32::System::Com::{IStream, STREAM_SEEK_END, STREAM_SEEK_SET};
use windows::Win32::System::SystemInformation::GetTickCount;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
use windows::Win32::UI::Shell::SHCreateMemStream;

/// How long since the last mouse or keyboard input: only when it was, never what it was.
pub fn input_idle() -> Duration {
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

/// From one `GetTickCount` to a later one; the count starts over every 49.7 days. An input newer
/// than `now` (it came in between the two reads) is no time ago.
fn ticks_since(now: u32, then: u32) -> Duration {
    let ms = now.wrapping_sub(then);
    Duration::from_millis(if ms > u32::MAX / 2 { 0 } else { ms.into() })
}

/// The panel's page as a PNG.
pub fn shoot(app: &AppHandle) -> Result<Vec<u8>, String> {
    let window = app
        .get_webview_window(crate::windows::panel::LABEL)
        .ok_or("no panel window")?;
    let (tx, rx) = mpsc::channel::<Result<Vec<u8>, String>>();
    // Runs on the main thread, where the capture also completes.
    window
        .with_webview(move |webview| {
            let start = || -> windows::core::Result<()> {
                // SAFETY: on the main thread, where WebView2 is used.
                let core = unsafe { webview.controller().CoreWebView2()? };
                // SAFETY: no bytes to start with.
                let stream = unsafe { SHCreateMemStream(None) }.ok_or(E_OUTOFMEMORY)?;
                let done = {
                    let (tx, stream) = (tx.clone(), stream.clone());
                    CapturePreviewCompletedHandler::create(Box::new(move |result| {
                        let png = result.and_then(|()| read_all(&stream));
                        let _ = tx.send(png.map_err(|e| e.to_string()));
                        Ok(())
                    }))
                };
                // SAFETY: on the main thread too; the capture keeps its own hold of both.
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

/// The whole stream, from its start.
fn read_all(stream: &IStream) -> windows::core::Result<Vec<u8>> {
    let mut len = 0u64;
    // SAFETY: the stream is ours, and `len` outlives the call that fills it.
    unsafe {
        stream.Seek(0, STREAM_SEEK_END, Some(&mut len))?;
        stream.Seek(0, STREAM_SEEK_SET, None)?;
    }
    let mut bytes = vec![0u8; len as usize];
    let mut filled = 0usize;
    while filled < bytes.len() {
        let mut read = 0u32;
        let rest = &mut bytes[filled..];
        // SAFETY: as above, and it writes no further than `rest`, whose length it's given.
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn idle_time_survives_the_tick_count_starting_over() {
        assert_eq!(ticks_since(1_000, 600), Duration::from_millis(400));
        assert_eq!(ticks_since(99, u32::MAX - 100), Duration::from_millis(200));
        assert_eq!(ticks_since(600, 601), Duration::ZERO);
    }
}
