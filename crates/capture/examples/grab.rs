//! Saves whole frames of the game window as JPEGs, for building and testing readers:
//! `cargo run -p buddy-capture --example grab -- <out dir> [seconds between frames] [minutes]`.
//! Defaults: one frame a second for 60 minutes. Waits for the game if it isn't open yet;
//! the minutes start once capture does.

use std::fs::File;
use std::io::BufWriter;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use buddy_capture::{CaptureConfig, RowPicker, find_game_window, start_capture};
use image::DynamicImage;
use image::codecs::jpeg::JpegEncoder;

fn main() {
    // Without this, Windows scales the client area down on a scaled display and the frame is cropped.
    #[cfg(windows)]
    // SAFETY: no pointers; first thing the process does.
    unsafe {
        let _ = windows::Win32::UI::HiDpi::SetProcessDpiAwarenessContext(
            windows::Win32::UI::HiDpi::DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
        );
    }

    let mut args = std::env::args().skip(1);
    let out = PathBuf::from(args.next().expect("usage: grab <out dir> [secs] [mins]"));
    let every = positive(args.next(), 1.0, "seconds between frames");
    let minutes = positive(args.next(), 60.0, "minutes");
    std::fs::create_dir_all(&out).expect("create the out dir");

    let window = loop {
        if let Some(window) = find_game_window() {
            break window;
        }
        eprintln!("waiting for the game window...");
        std::thread::sleep(Duration::from_secs(2));
    };
    let config = CaptureConfig {
        name: "grab",
        min_interval: Duration::from_secs_f64(every),
        rows: RowPicker::new(|_, h| 0..h),
        watcher: None,
    };
    let handle = start_capture(&window, config).expect("start capture");
    let end = Instant::now() + Duration::from_secs_f64(minutes * 60.0);
    let mut saved = 0u32;
    while Instant::now() < end && !handle.is_finished() {
        let Ok(frame) = handle.frames().recv_timeout(Duration::from_secs(5)) else {
            continue;
        };
        let path = out.join(format!("{}.jpg", frame.t_ms()));
        let rgb = DynamicImage::ImageRgba8(frame.image.clone()).to_rgb8();
        let file = File::create(&path).expect("create a frame file");
        JpegEncoder::new_with_quality(BufWriter::new(file), 92)
            .encode_image(&rgb)
            .expect("encode");
        saved += 1;
        if saved.is_multiple_of(30) {
            eprintln!("{saved} frames");
        }
    }
    eprintln!("done: {saved} frames in {}", out.display());
}

fn positive(arg: Option<String>, default: f64, what: &str) -> f64 {
    match arg.map_or(Ok(default), |s| s.parse()) {
        Ok(v) if v > 0.0 && v.is_finite() => v,
        _ => panic!("{what} must be a positive number"),
    }
}
