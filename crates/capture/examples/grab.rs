//! Saves whole frames of the game window as JPEGs, for building and testing readers:
//! `cargo run -p buddy-capture --example grab -- <out dir> [seconds between frames] [minutes]`.
//! Defaults: one frame a second for 60 minutes. Waits for the game if it isn't open yet;
//! the minutes start once capture does.
fn main() {
    #[cfg(any(windows, target_os = "macos"))]
    {
        use std::time::{Duration, Instant};

        // Without this, Windows scales the client area down on a scaled display and the frame is cropped.
        #[cfg(windows)]
        // SAFETY: no pointers; first thing the process does.
        unsafe {
            let _ = windows::Win32::UI::HiDpi::SetProcessDpiAwarenessContext(
                windows::Win32::UI::HiDpi::DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
            );
        }

        let mut args = std::env::args().skip(1);
        let out =
            std::path::PathBuf::from(args.next().expect("usage: grab <out dir> [secs] [mins]"));
        let positive = |arg: Option<String>, default: f64, what: &str| -> f64 {
            let v = arg.map_or(Ok(default), |s| s.parse::<f64>());
            match v {
                Ok(v) if v.is_finite() && v > 0.0 => v,
                _ => panic!("{what} must be a positive number"),
            }
        };
        let every = positive(args.next(), 1.0, "seconds between frames");
        let minutes = positive(args.next(), 60.0, "minutes");
        std::fs::create_dir_all(&out).expect("create the out dir");

        let window = loop {
            if let Some(w) = buddy_capture::find_game_window() {
                break w;
            }
            eprintln!("waiting for the game window...");
            std::thread::sleep(Duration::from_secs(2));
        };
        let config = buddy_capture::CaptureConfig {
            name: "grab",
            min_interval: Duration::from_secs_f64(every),
            rows: buddy_capture::RowPicker::new(|_, h| 0..h),
            watcher: None,
        };
        let handle = buddy_capture::start_capture(&window, config).expect("start capture");
        // The minutes count from the first capture, not from waiting for the game.
        let end = Instant::now() + Duration::from_secs_f64(minutes * 60.0);
        let mut saved = 0u32;
        while Instant::now() < end && !handle.is_finished() {
            let Ok(frame) = handle.frames().recv_timeout(Duration::from_secs(5)) else {
                continue;
            };
            let path = out.join(format!("{}.jpg", frame.t_ms()));
            let rgb = image::DynamicImage::ImageRgba8(frame.image.clone()).to_rgb8();
            let file = std::fs::File::create(&path).expect("create a frame file");
            let mut enc = image::codecs::jpeg::JpegEncoder::new_with_quality(
                std::io::BufWriter::new(file),
                92,
            );
            enc.encode_image(&rgb).expect("encode");
            saved += 1;
            if saved.is_multiple_of(30) {
                eprintln!("{saved} frames");
            }
        }
        eprintln!("done: {saved} frames in {}", out.display());
    }
}
