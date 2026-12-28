//! Logging to `%LOCALAPPDATA%\TFT Buddy\logs` (`~/Library/Logs/TFT Buddy` on a Mac), rotated by size. Dev builds log to a folder of
//! their own and also to stderr.

use std::path::PathBuf;
use std::sync::OnceLock;

use flexi_logger::{Cleanup, Criterion, FileSpec, Logger, LoggerHandle, Naming, WriteMode};

static LOGGER: OnceLock<LoggerHandle> = OnceLock::new();

const MAX_LOG_BYTES: u64 = 1024 * 1024;
const KEPT_LOG_FILES: usize = 4;

const LEVELS: &str = if cfg!(debug_assertions) {
    "info, tft_buddy_lib=debug"
} else {
    "info"
};

pub fn init() {
    let dir = log_dir();
    let _ = std::fs::create_dir_all(&dir);
    let mut logger = match Logger::try_with_str(LEVELS) {
        Ok(logger) => logger,
        Err(e) => {
            eprintln!("TFT Buddy logging failed: {e}");
            return;
        }
    }
    .log_to_file(
        FileSpec::default()
            .directory(dir)
            .basename("tft-buddy")
            .suppress_timestamp(),
    )
    .rotate(
        Criterion::Size(MAX_LOG_BYTES),
        Naming::Numbers,
        Cleanup::KeepLogFiles(KEPT_LOG_FILES),
    )
    .append()
    .format_for_files(timestamped)
    .write_mode(WriteMode::Direct);
    if cfg!(debug_assertions) {
        logger = logger.duplicate_to_stderr(flexi_logger::Duplicate::Info);
    }
    match logger.start() {
        Ok(handle) => {
            let _ = LOGGER.set(handle);
        }
        Err(e) => eprintln!("TFT Buddy logging failed: {e}"),
    }

    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let thread = std::thread::current();
        let name = thread.name().unwrap_or("unnamed");
        log::error!("panic on thread {name}: {info}");
        previous(info);
    }));

    log::info!(
        "TFT Buddy {} ({}) starting, pid {}",
        env!("CARGO_PKG_VERSION"),
        if cfg!(debug_assertions) {
            "dev"
        } else {
            "release"
        },
        std::process::id()
    );
}

fn timestamped(
    out: &mut dyn std::io::Write,
    now: &mut flexi_logger::DeferredNow,
    record: &log::Record,
) -> std::io::Result<()> {
    write!(
        out,
        "{} {} [{}] {}",
        now.format("%Y-%m-%d %H:%M:%S%.3f"),
        record.level(),
        record.target(),
        record.args()
    )
}

/// Logging starts before Tauri, so this can't use Tauri's path resolver.
pub fn log_dir() -> PathBuf {
    let dir = if cfg!(target_os = "macos") {
        std::env::home_dir().map(|home| home.join("Library/Logs/TFT Buddy"))
    } else {
        std::env::var_os("LOCALAPPDATA").map(|dir| PathBuf::from(dir).join("TFT Buddy/logs"))
    };
    let dir = dir.unwrap_or_else(|| std::env::temp_dir().join("TFT Buddy/logs"));
    if cfg!(debug_assertions) {
        dir.join("dev")
    } else {
        dir
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_is_local_time_to_the_millisecond_then_level_target_and_message() {
        let mut out = Vec::new();
        let args = format_args!("shop read in {} ms", 4);
        let record = log::Record::builder()
            .level(log::Level::Info)
            .target("tft_buddy_lib::service")
            .args(args)
            .build();
        timestamped(&mut out, &mut flexi_logger::DeferredNow::new(), &record).unwrap();
        let line = String::from_utf8(out).unwrap();

        // e.g. "2026-12-21 14:03:07.123"
        let (stamp, rest) = line.split_at(23);
        let shape: String = stamp
            .chars()
            .map(|c| if c.is_ascii_digit() { '9' } else { c })
            .collect();
        assert_eq!(shape, "9999-99-99 99:99:99.999", "{line}");
        assert_eq!(rest, " INFO [tft_buddy_lib::service] shop read in 4 ms");
    }
}
