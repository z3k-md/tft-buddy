//! What the computer gives every part of the app: small files written whole, the time, and on
//! Windows its runtime.

mod files;
#[cfg(windows)]
mod winrt;

pub use files::{read_json, write_atomic, write_json};
#[cfg(windows)]
pub use winrt::keep_winrt;

/// Unix ms.
pub fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}
