//! A blocking client for a catalog server: the set pack, the stats pack and its board files. The
//! server is any file host with the same three paths.
//!
//! Blocking on purpose: the app calls it from its own worker threads and doesn't want an async
//! runtime. Never call it on Tauri's main thread or inside an async task; use `spawn_blocking` or a
//! thread.
//!
//! Every failure becomes a [`LinkError`] whose text can be shown to the player as is: the server
//! answers errors as JSON `{ "error": "..." }`, and that message is passed through.

use std::io;
use std::time::Duration;

use serde::de::DeserializeOwned;
use ureq::config::ConfigBuilder;
use ureq::http::{self, Method, StatusCode};
use ureq::typestate::AgentScope;

use crate::contract::{SCHEMA, SetPack};
use crate::explorer::{MAX_COMPONENTS, MAX_HELD};
use crate::stats::{STATS_SCHEMA, StatsPack};

/// TFT Buddy's own server: static files, published every six hours to a public bucket.
/// `site/vercel.json` passes this address on to it, so the files can move without
/// an app update.
pub const DEFAULT_SERVER_URL: &str = "https://tftbuddy-catalog.zee.md";

/// Largest answer read into memory. The set pack is under 100 KB, the stats pack about 500 KB and a
/// board file about 1 MB; anything near this is not a catalog server.
const MAX_BODY: u64 = 16 * 1024 * 1024;
/// For a board file: 1 MB has to make it over a slow connection.
const BOARD_FILE_TIMEOUT: Duration = Duration::from_secs(60);

#[derive(Debug, thiserror::Error)]
pub enum LinkError {
    #[error(
        "Explorer takes at most {} picks, {} of them components.",
        MAX_HELD,
        MAX_COMPONENTS
    )]
    InvalidSelection,
    #[error(
        "{0:?} isn't a server URL; expected one like https://example.com or http://localhost:3000"
    )]
    BadUrl(String),
    #[error("couldn't reach the server at {url}: {message}")]
    Unreachable { url: String, message: String },
    #[error("the server took too long to answer")]
    Timeout,
    /// A non-2xx answer, with the server's `error` text (or the status line).
    #[error("{message}")]
    Http { status: u16, message: String },
    #[error("the server sent something unexpected: {0}")]
    Decode(String),
    #[error("the server speaks contract version {found}, this app {expected}; update one of them")]
    Schema { found: u32, expected: u32 },
    #[error("{0}")]
    Io(#[from] std::io::Error),
}

impl LinkError {
    /// Whether the server couldn't be reached at all (down, wrong address, too slow), as
    /// opposed to answering with an error. Callers back off on these and fall back to caches.
    pub fn is_unreachable(&self) -> bool {
        matches!(self, LinkError::Unreachable { .. } | LinkError::Timeout)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ClientConfig {
    /// e.g. "http://localhost:3000", without a trailing slash (one is trimmed).
    pub base_url: String,
    /// For every request.
    pub timeout: Duration,
}

impl ClientConfig {
    /// Defaults: 10 s requests.
    pub fn new(base_url: impl Into<String>) -> Self {
        Self {
            base_url: base_url.into(),
            timeout: Duration::from_secs(10),
        }
    }
}

/// The result of a conditional GET.
#[derive(Debug, Clone, PartialEq)]
pub enum Fetched<T> {
    /// 304: the copy we have is current.
    NotModified,
    New {
        value: T,
        etag: Option<String>,
    },
}

/// Cheap to clone; clones share connections.
#[derive(Clone)]
pub struct Client {
    config: ClientConfig,
    agent: ureq::Agent,
}

impl std::fmt::Debug for Client {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Client")
            .field("base_url", &self.config.base_url)
            .finish()
    }
}

impl Client {
    /// Checks the URL but doesn't contact the server. A URL without a scheme
    /// ("localhost:3000") is taken as http.
    pub fn new(mut config: ClientConfig) -> Result<Self, LinkError> {
        config.base_url = base_url(&config.base_url)?;
        let agent = os_tls(ureq::Agent::config_builder())
            // Error statuses come back as responses, so their JSON `error` can be read.
            .http_status_as_error(false)
            .user_agent(format!("tft-buddy/{}", env!("CARGO_PKG_VERSION")))
            .timeout_connect(Some(config.timeout))
            // Bun closes idle keep-alive connections after 10 s; reusing one it is about to close
            // fails the request, so let ours go first.
            .max_idle_age(Duration::from_secs(4))
            .build()
            .new_agent();
        Ok(Self { config, agent })
    }

    pub fn base_url(&self) -> &str {
        &self.config.base_url
    }

    /// `GET /api/setpack`, conditional on `etag` (as the server sent it, quotes included).
    pub fn setpack(&self, etag: Option<&str>) -> Result<Fetched<SetPack>, LinkError> {
        self.fetch("/api/setpack", etag, SCHEMA)
    }

    /// `GET /api/pack`: the stats pack, conditional on `etag`.
    pub fn stats_pack(&self, etag: Option<&str>) -> Result<Fetched<StatsPack>, LinkError> {
        self.fetch("/api/pack", etag, STATS_SCHEMA)
    }

    /// `GET /api/boards/<name>`: a board file the stats pack names.
    pub(crate) fn board_file(&self, name: &str) -> Result<Vec<u8>, LinkError> {
        let timeout = self.config.timeout.max(BOARD_FILE_TIMEOUT);
        let mut response = self.get(&format!("/api/boards/{name}"), None, timeout)?;
        response
            .body_mut()
            .with_config()
            .limit(MAX_BODY)
            .read_to_vec()
            .map_err(|e| from_ureq(e, self.base_url()))
    }

    /// A conditional GET of a payload that declares contract version `schema`.
    fn fetch<T: DeserializeOwned>(
        &self,
        path: &str,
        etag: Option<&str>,
        schema: u32,
    ) -> Result<Fetched<T>, LinkError> {
        let mut response = self.get(path, etag, self.config.timeout)?;
        if response.status() == StatusCode::NOT_MODIFIED {
            return Ok(Fetched::NotModified);
        }
        let etag = response
            .headers()
            .get(http::header::ETAG)
            .and_then(|v| v.to_str().ok())
            .map(str::to_owned);
        let value = self.read_json(&mut response, &format!("GET {path}"), schema)?;
        Ok(Fetched::New { value, etag })
    }

    // ---- plumbing ----

    /// GETs `path`, conditional on `etag` when given, and returns a 2xx or 304 response; any
    /// other status becomes the matching error, with the server's message. `timeout` covers the
    /// whole exchange, body included.
    fn get(
        &self,
        path: &str,
        etag: Option<&str>,
        timeout: Duration,
    ) -> Result<http::Response<ureq::Body>, LinkError> {
        let url = format!("{}{path}", self.config.base_url);
        let mut builder = http::Request::builder()
            .method(Method::GET)
            .uri(&url)
            .header(http::header::ACCEPT, "application/json");
        if let Some(etag) = etag {
            builder = builder.header(http::header::IF_NONE_MATCH, etag);
        }
        let request = builder
            .body(())
            .map_err(|e| LinkError::BadUrl(format!("{url} ({e})")))?;
        let request = self
            .agent
            .configure_request(request)
            .timeout_global(Some(timeout))
            .build();
        let mut response = self
            .agent
            .run(request)
            .map_err(|e| from_ureq(e, &self.config.base_url))?;
        let status = response.status();
        if status.is_success() || status == StatusCode::NOT_MODIFIED {
            return Ok(response);
        }
        let body = read_text(&mut response, &self.config.base_url).unwrap_or_default();
        Err(status_error(status, &body))
    }

    fn read_json<T: DeserializeOwned>(
        &self,
        response: &mut http::Response<ureq::Body>,
        what: &str,
        schema: u32,
    ) -> Result<T, LinkError> {
        let content_type = response
            .headers()
            .get(http::header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .unwrap_or_default()
            .to_owned();
        let text = read_text(response, &self.config.base_url)?;
        decode_schema(&text, schema).map_err(|e| match e {
            LinkError::Decode(_) if !content_type.contains("json") => LinkError::Decode(format!(
                "{what}: expected JSON, got {}",
                describe_body(&content_type, &text)
            )),
            LinkError::Decode(message) => LinkError::Decode(format!("{what}: {message}")),
            other => other,
        })
    }
}

/// HTTPS through the OS's own TLS and certificate store (SChannel on Windows, Secure Transport on a
/// Mac). Other builds (Linux, for tests) have no TLS, and an https request fails there.
pub fn os_tls(config: ConfigBuilder<AgentScope>) -> ConfigBuilder<AgentScope> {
    #[cfg(any(windows, target_os = "macos"))]
    let config = {
        use ureq::tls::{RootCerts, TlsConfig, TlsProvider};
        // The OS's own certificate store: ureq's default hands native-tls Mozilla's list
        // instead, and some CDNs' chains end outside it.
        config.tls_config(
            TlsConfig::builder()
                .provider(TlsProvider::NativeTls)
                .root_certs(RootCerts::PlatformVerifier)
                .build(),
        )
    };
    config
}

/// Parses a payload, checking its contract version first, so a server on another version is
/// reported as that rather than as whichever field moved.
fn decode_schema<T: DeserializeOwned>(text: &str, expected: u32) -> Result<T, LinkError> {
    let value: serde_json::Value =
        serde_json::from_str(text).map_err(|e| LinkError::Decode(e.to_string()))?;
    if let Some(found) = schema_mismatch(&value, expected) {
        return Err(LinkError::Schema { found, expected });
    }
    serde_json::from_value(value).map_err(|e| LinkError::Decode(e.to_string()))
}

/// The `schema` a payload declares when it isn't ours.
fn schema_mismatch(value: &serde_json::Value, expected: u32) -> Option<u32> {
    value
        .get("schema")
        .and_then(serde_json::Value::as_u64)
        .filter(|&s| s != u64::from(expected))
        .map(|s| u32::try_from(s).unwrap_or(u32::MAX))
}

/// The base URL as requests use it: trimmed, scheme checked, no trailing slash.
fn base_url(raw: &str) -> Result<String, LinkError> {
    let trimmed = raw.trim();
    let (scheme, rest) = trimmed.split_once("://").unwrap_or(("http", trimmed));
    let rest = rest.trim_end_matches('/');
    if rest.is_empty() {
        return Err(LinkError::BadUrl(raw.to_owned()));
    }
    let url = format!("{scheme}://{rest}");
    let uri: http::Uri = url.parse().map_err(|_| LinkError::BadUrl(raw.to_owned()))?;
    let web = uri
        .scheme_str()
        .is_some_and(|s| s.eq_ignore_ascii_case("http") || s.eq_ignore_ascii_case("https"));
    let has_host = uri.host().is_some_and(|h| !h.is_empty());
    if !web || !has_host || uri.query().is_some() {
        return Err(LinkError::BadUrl(raw.to_owned()));
    }
    Ok(url)
}

fn read_text(response: &mut http::Response<ureq::Body>, url: &str) -> Result<String, LinkError> {
    response
        .body_mut()
        .with_config()
        .limit(MAX_BODY)
        .lossy_utf8(true)
        .read_to_string()
        .map_err(|e| from_ureq(e, url))
}

/// The error for a non-2xx answer: the server's `{ "error": "..." }` text when it sent one,
/// else a short plain-text body, else the status line.
fn status_error(status: StatusCode, body: &str) -> LinkError {
    let from_json = serde_json::from_str::<serde_json::Value>(body)
        .ok()
        .and_then(|v| v.get("error")?.as_str().map(str::to_owned));
    let plain = body.trim();
    let message = from_json
        .or_else(|| {
            (!plain.is_empty() && plain.len() <= 300 && !plain.starts_with('<'))
                .then(|| plain.to_owned())
        })
        .unwrap_or_else(|| match status.canonical_reason() {
            Some(reason) => format!("The server answered {} {reason}.", status.as_u16()),
            None => format!("The server answered {}.", status.as_u16()),
        });
    LinkError::Http {
        status: status.as_u16(),
        message,
    }
}

/// What an unexpected body was, for an error message: its type and how it starts.
fn describe_body(content_type: &str, body: &str) -> String {
    let start: String = body.trim().chars().take(60).collect();
    let kind = if content_type.is_empty() {
        "no content type"
    } else {
        content_type
    };
    if start.is_empty() {
        format!("an empty answer ({kind}); is this a catalog server?")
    } else {
        format!("{kind} starting {start:?}; is this a catalog server?")
    }
}

/// A transport error as the caller sees it: can't connect, too slow, or garbled.
pub(crate) fn from_ureq(error: ureq::Error, url: &str) -> LinkError {
    let unreachable = |message: String| LinkError::Unreachable {
        url: url.to_owned(),
        message,
    };
    match error {
        ureq::Error::Timeout(_) => LinkError::Timeout,
        ureq::Error::HostNotFound => unreachable("no such host".into()),
        ureq::Error::ConnectionFailed => unreachable("the connection failed".into()),
        ureq::Error::Io(e) => from_io_kind(e, url),
        ureq::Error::BadUri(s) => LinkError::BadUrl(s),
        ureq::Error::BodyExceedsLimit(n) => {
            LinkError::Decode(format!("the answer is larger than {n} bytes"))
        }
        ureq::Error::Protocol(e) => LinkError::Decode(format!("not HTTP: {e}")),
        other => unreachable(other.to_string()),
    }
}

fn from_io_kind(error: io::Error, url: &str) -> LinkError {
    use io::ErrorKind as K;
    match error.kind() {
        K::TimedOut | K::WouldBlock => LinkError::Timeout,
        K::ConnectionRefused
        | K::ConnectionReset
        | K::ConnectionAborted
        | K::NotConnected
        | K::AddrNotAvailable
        | K::NetworkUnreachable
        | K::HostUnreachable
        | K::NetworkDown
        | K::BrokenPipe
        | K::UnexpectedEof => LinkError::Unreachable {
            url: url.to_owned(),
            message: error.to_string(),
        },
        _ => LinkError::Io(error),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base_urls() {
        assert_eq!(
            base_url("http://localhost:3000/").unwrap(),
            "http://localhost:3000"
        );
        assert_eq!(
            base_url(" localhost:3000 ").unwrap(),
            "http://localhost:3000"
        );
        assert_eq!(
            base_url("HTTP://10.0.0.5:3000").unwrap(),
            "HTTP://10.0.0.5:3000"
        );
        assert_eq!(
            base_url("http://localhost/catalog/").unwrap(),
            "http://localhost/catalog"
        );
        assert_eq!(
            base_url("https://stats.example.com/").unwrap(),
            "https://stats.example.com"
        );
        for bad in [
            "",
            "/",
            "ftp://localhost",
            "http://",
            "http://localhost?x=1",
        ] {
            assert!(
                matches!(base_url(bad), Err(LinkError::BadUrl(_))),
                "{bad:?}"
            );
        }
    }

    #[test]
    fn a_short_plain_text_error_is_passed_through_trimmed() {
        // JSON errors and HTML bodies: tests/client.rs, passes_the_servers_error_text_through.
        let e = status_error(StatusCode::SERVICE_UNAVAILABLE, "busy\n");
        assert_eq!(e.to_string(), "busy");
    }

    #[test]
    fn a_server_that_is_down_or_gone_is_unreachable() {
        use io::ErrorKind as K;
        let url = "http://192.168.1.9:3000";
        for kind in [
            K::ConnectionRefused,
            K::ConnectionReset,
            K::AddrNotAvailable,
            K::HostUnreachable,
        ] {
            let e = from_io_kind(io::Error::from(kind), url);
            assert!(
                matches!(e, LinkError::Unreachable { ref url, .. } if url == "http://192.168.1.9:3000"),
                "{kind:?}: {e:?}"
            );
        }
        assert!(matches!(
            from_io_kind(io::Error::from(K::TimedOut), url),
            LinkError::Timeout
        ));
        assert!(matches!(
            from_io_kind(io::Error::from(K::PermissionDenied), url),
            LinkError::Io(_)
        ));
    }
}
