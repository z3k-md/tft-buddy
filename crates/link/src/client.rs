//! A blocking client for a file host, which is all a catalog server is.
//!
//! Never call it on Tauri's main thread or inside an async task: it runs on the app's own worker
//! threads, which spares it an async runtime.

use std::io;
use std::time::Duration;

use serde::de::DeserializeOwned;
use ureq::config::ConfigBuilder;
use ureq::http::{HeaderName, Response, StatusCode, Uri, header};
use ureq::typestate::AgentScope;

/// TFT Buddy's own server: static files, published every six hours to a public bucket.
/// `site/vercel.json` passes this address on to it, so the files can move without
/// an app update.
pub const DEFAULT_SERVER_URL: &str = "https://tftbuddy-catalog.zee.md";

/// Largest answer read into memory. The largest files, the stats pack and the game text, are a little
/// over 1 MB; anything near this is something else.
const MAX_BODY: u64 = 16 * 1024 * 1024;
/// To be reached at all; each file has its own limit for the rest.
const CONNECT: Duration = Duration::from_secs(10);
/// In an `Accept` header.
const ANYTHING: &str = "*/*";

/// Shown to the player as it reads.
#[derive(Debug, thiserror::Error)]
pub enum LinkError {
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
    /// opposed to answering with an error.
    pub fn is_unreachable(&self) -> bool {
        matches!(self, LinkError::Unreachable { .. } | LinkError::Timeout)
    }
}

/// The most a file may take: for the whole exchange, body included, and how many bytes.
#[derive(Debug, Clone, Copy)]
pub struct Limits {
    pub timeout: Duration,
    pub bytes: u64,
}

impl Limits {
    pub const fn within(timeout: Duration) -> Self {
        let bytes = MAX_BODY;
        Self { timeout, bytes }
    }
}

/// The result of a conditional GET.
#[derive(Debug)]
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
    base_url: String,
    agent: ureq::Agent,
}

impl Client {
    /// Checks the URL but doesn't contact the server. A URL without a scheme
    /// ("localhost:3000") is taken as http.
    pub fn new(url: &str) -> Result<Self, LinkError> {
        let base_url = base_url(url)?;
        let agent = os_tls(ureq::Agent::config_builder())
            // Error statuses come back as responses, so their JSON `error` can be read.
            .http_status_as_error(false)
            .user_agent(format!("tft-buddy/{}", env!("CARGO_PKG_VERSION")))
            .timeout_connect(Some(CONNECT))
            // A server closes connections left idle; reusing one it is about to close fails the
            // request, so ours go first.
            .max_idle_age(Duration::from_secs(4))
            .build()
            .new_agent();
        Ok(Self { base_url, agent })
    }

    pub fn base_url(&self) -> &str {
        &self.base_url
    }

    /// GETs a file as it is.
    pub fn file(&self, path: &str, limits: Limits) -> Result<Vec<u8>, LinkError> {
        let mut response = self.get(path, ANYTHING, None, limits.timeout)?;
        read_bytes(&mut response, limits, &self.base_url)
    }

    /// GETs a file as it is, unless `etag` is still current.
    pub fn newer_file(
        &self,
        path: &str,
        etag: Option<&str>,
        limits: Limits,
    ) -> Result<Fetched<Vec<u8>>, LinkError> {
        let mut response = self.get(path, ANYTHING, etag, limits.timeout)?;
        if response.status() == StatusCode::NOT_MODIFIED {
            return Ok(Fetched::NotModified);
        }
        Ok(Fetched::New {
            etag: header_text(&response, header::ETAG),
            value: read_bytes(&mut response, limits, &self.base_url)?,
        })
    }

    /// GETs a JSON payload that declares contract version `schema`, unless `etag` is still current.
    /// `timeout` covers the whole exchange, body included.
    pub(crate) fn fetch<T: DeserializeOwned>(
        &self,
        path: &str,
        etag: Option<&str>,
        schema: u32,
        timeout: Duration,
    ) -> Result<Fetched<T>, LinkError> {
        let mut response = self.get(path, "application/json", etag, timeout)?;
        if response.status() == StatusCode::NOT_MODIFIED {
            return Ok(Fetched::NotModified);
        }
        let etag = header_text(&response, header::ETAG);
        let content_type = header_text(&response, header::CONTENT_TYPE).unwrap_or_default();
        let text = read_text(&mut response, &self.base_url)?;
        let value = decode(&text, schema).map_err(|e| match e {
            LinkError::Decode(_) if !content_type.contains("json") => LinkError::Decode(format!(
                "GET {path}: expected JSON, got {}",
                describe_body(&content_type, &text)
            )),
            LinkError::Decode(message) => LinkError::Decode(format!("GET {path}: {message}")),
            other => other,
        })?;
        Ok(Fetched::New { value, etag })
    }

    /// A 2xx response, or the 304 `etag` asks for; any other status is an error, with the server's
    /// message. `timeout` covers the whole exchange, body included.
    fn get(
        &self,
        path: &str,
        accept: &str,
        etag: Option<&str>,
        timeout: Duration,
    ) -> Result<Response<ureq::Body>, LinkError> {
        let mut request = self
            .agent
            .get(format!("{}{path}", self.base_url))
            .header(header::ACCEPT, accept);
        if let Some(etag) = etag {
            request = request.header(header::IF_NONE_MATCH, etag);
        }
        let mut response = request
            .config()
            .timeout_global(Some(timeout))
            .build()
            .call()
            .map_err(|e| from_ureq(e, &self.base_url))?;
        let status = response.status();
        let unchanged = status == StatusCode::NOT_MODIFIED && etag.is_some();
        if status.is_success() || unchanged {
            return Ok(response);
        }
        let body = read_text(&mut response, &self.base_url).unwrap_or_default();
        Err(status_error(status, &body))
    }
}

fn header_text(response: &Response<ureq::Body>, name: HeaderName) -> Option<String> {
    let value = response.headers().get(name)?.to_str().ok()?;
    Some(value.to_owned())
}

/// HTTPS through the OS's own TLS and certificate store (SChannel on Windows, Secure Transport on a
/// Mac). Other builds (Linux, for tests) have no TLS, and an https request fails there.
fn os_tls(config: ConfigBuilder<AgentScope>) -> ConfigBuilder<AgentScope> {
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
fn decode<T: DeserializeOwned>(text: &str, expected: u32) -> Result<T, LinkError> {
    let garbled = |e: serde_json::Error| LinkError::Decode(e.to_string());
    let value: serde_json::Value = serde_json::from_str(text).map_err(garbled)?;
    if let Some(found) = value.get("schema").and_then(serde_json::Value::as_u64)
        && found != u64::from(expected)
    {
        let found = u32::try_from(found).unwrap_or(u32::MAX);
        return Err(LinkError::Schema { found, expected });
    }
    serde_json::from_value(value).map_err(garbled)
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
    let uri: Uri = url.parse().map_err(|_| LinkError::BadUrl(raw.to_owned()))?;
    let web = uri
        .scheme_str()
        .is_some_and(|s| s.eq_ignore_ascii_case("http") || s.eq_ignore_ascii_case("https"));
    let has_host = uri.host().is_some_and(|h| !h.is_empty());
    if !web || !has_host || uri.query().is_some() {
        return Err(LinkError::BadUrl(raw.to_owned()));
    }
    Ok(url)
}

fn read_bytes(
    response: &mut Response<ureq::Body>,
    limits: Limits,
    url: &str,
) -> Result<Vec<u8>, LinkError> {
    let body = response.body_mut().with_config().limit(limits.bytes);
    body.read_to_vec().map_err(|e| from_ureq(e, url))
}

fn read_text(response: &mut Response<ureq::Body>, url: &str) -> Result<String, LinkError> {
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
fn from_ureq(error: ureq::Error, url: &str) -> LinkError {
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
    fn a_silent_server_times_out() {
        // Connections wait in the listener's queue, never answered.
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let client = Client::new(&listener.local_addr().unwrap().to_string()).unwrap();
        let answer = client.file("/", Limits::within(Duration::from_millis(100)));
        assert!(matches!(answer, Err(LinkError::Timeout)));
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
