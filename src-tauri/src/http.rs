//! The app's HTTPS client, for its downloads (icons, game text), and reading a reply with a cap.

use std::io::Read;
use std::time::Duration;

pub fn agent() -> ureq::Agent {
    buddy_link::client::os_tls(ureq::Agent::config_builder())
        .timeout_global(Some(Duration::from_secs(20)))
        .user_agent("tft-buddy")
        .build()
        .into()
}

/// The reply's body, refused as "too big for `what`" past `max` bytes.
pub fn read_capped(
    response: ureq::http::Response<ureq::Body>,
    max: u64,
    what: &str,
) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    response
        .into_body()
        .into_reader()
        .take(max + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() as u64 > max {
        return Err(format!("too big for {what}"));
    }
    Ok(bytes)
}
