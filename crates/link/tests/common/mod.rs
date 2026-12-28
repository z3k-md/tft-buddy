//! Shared by the link crate's integration tests: fixtures, a JSON comparison that catches
//! dropped fields, and a fake server on 127.0.0.1.

#![allow(dead_code)]

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use buddy_link::*;
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

// ---- fixtures ----

pub fn fixture_path(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

pub fn fixture(name: &str) -> String {
    let path = fixture_path(name);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

pub fn setpack() -> SetPack {
    serde_json::from_str(&fixture("setpack.json")).unwrap()
}

/// Holds a fixture to `now`, or writes it with `BLESS=1`. As text: serde_json doesn't read every
/// float back bit for bit.
pub fn kept(name: &str, now: &impl Serialize) {
    let now = serde_json::to_string_pretty(now).unwrap() + "\n";
    let path = fixture_path(name);
    if std::env::var_os("BLESS").is_some() {
        std::fs::write(&path, &now).unwrap();
    }
    let kept = std::fs::read_to_string(&path).unwrap_or_default();
    assert!(
        kept.replace("\r\n", "\n") == now,
        "{name} is out of date: rerun with BLESS=1"
    );
}

// ---- comparing JSON ----

/// Paths where `reference` has something `other` lacks or disagrees on. Keys only `other` has
/// (defaults filled in) are fine. Numbers compare as f64, so `3` and `3.0` agree.
pub fn missing_in(reference: &Value, other: &Value) -> Vec<String> {
    let mut out = Vec::new();
    walk(reference, other, "$", &mut out);
    out
}

fn walk(a: &Value, b: &Value, path: &str, out: &mut Vec<String>) {
    match (a, b) {
        (Value::Object(a), Value::Object(b)) => {
            for (key, value) in a {
                match b.get(key) {
                    Some(other) => walk(value, other, &format!("{path}.{key}"), out),
                    None => out.push(format!("{path}.{key} (absent)")),
                }
            }
        }
        (Value::Array(a), Value::Array(b)) if a.len() == b.len() => {
            for (i, (x, y)) in a.iter().zip(b).enumerate() {
                walk(x, y, &format!("{path}[{i}]"), out);
            }
        }
        (Value::Number(x), Value::Number(y)) => {
            let (x, y) = (x.as_f64().unwrap(), y.as_f64().unwrap());
            // f32 confidences come back through f32.
            if (x - y).abs() > 1e-6 * x.abs().max(1.0) {
                out.push(format!("{path} ({x} vs {y})"));
            }
        }
        _ if a == b => {}
        _ => out.push(format!("{path} ({a} vs {b})")),
    }
}

/// JSON text read as `T` and written back, as a `Value`: what the Rust side makes of a payload.
pub fn through<T: DeserializeOwned + Serialize>(text: &str) -> Result<Value, String> {
    let value: T = serde_json::from_str(text).map_err(|e| e.to_string())?;
    serde_json::to_value(&value).map_err(|e| e.to_string())
}

// ---- a fake server ----

/// What the fake server answers one connection with.
pub enum Reply {
    /// A whole HTTP response, sent at once.
    Now(Vec<u8>),
    /// Reads the request, then says nothing for this long and closes.
    Hang(Duration),
}

/// One request as the fake server saw it.
#[derive(Debug, Clone)]
pub struct Seen {
    pub method: String,
    /// Path and query.
    pub target: String,
    pub headers: Vec<(String, String)>,
    pub body: String,
}

impl Seen {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }
}

/// A server on 127.0.0.1 that answers each new connection with the next reply, in order, and
/// reports what it was asked.
pub struct Fake {
    pub url: String,
    seen: mpsc::Receiver<Seen>,
}

impl Fake {
    pub fn start(replies: Vec<Reply>) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let (tx, seen) = mpsc::channel();
        thread::spawn(move || {
            for reply in replies {
                let Ok((stream, _)) = listener.accept() else {
                    return;
                };
                let tx = tx.clone();
                // Handled on its own thread so a hanging reply doesn't hold up the next one.
                thread::spawn(move || answer(stream, reply, tx));
            }
        });
        Self { url, seen }
    }

    /// The next request the server saw.
    pub fn next(&self) -> Seen {
        self.seen
            .recv_timeout(Duration::from_secs(5))
            .expect("the fake server saw no request")
    }

    pub fn client(&self) -> Client {
        Client::new(ClientConfig::new(&self.url)).unwrap()
    }
}

fn answer(stream: TcpStream, reply: Reply, tx: mpsc::Sender<Seen>) {
    let mut reader = BufReader::new(stream.try_clone().unwrap());
    let mut request_line = String::new();
    if reader.read_line(&mut request_line).unwrap_or(0) == 0 {
        return;
    }
    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or_default().to_owned();
    let target = parts.next().unwrap_or_default().to_owned();
    let mut headers = Vec::new();
    loop {
        let mut line = String::new();
        reader.read_line(&mut line).unwrap();
        let line = line.trim_end();
        if line.is_empty() {
            break;
        }
        if let Some((name, value)) = line.split_once(':') {
            headers.push((name.trim().to_owned(), value.trim().to_owned()));
        }
    }
    let length: usize = headers
        .iter()
        .find(|(n, _)| n.eq_ignore_ascii_case("content-length"))
        .map(|(_, v)| v.parse().unwrap())
        .unwrap_or(0);
    let mut body = vec![0; length];
    reader.read_exact(&mut body).unwrap();
    let _ = tx.send(Seen {
        method,
        target,
        headers,
        body: String::from_utf8(body).unwrap(),
    });
    let mut stream = stream;
    match reply {
        Reply::Now(bytes) => {
            let _ = stream.write_all(&bytes);
        }
        Reply::Hang(time) => thread::sleep(time),
    }
}

/// A whole response with a body and `Connection: close`.
pub fn http(status: &str, content_type: &str, body: &str, extra: &[(&str, &str)]) -> Reply {
    let mut text = format!(
        "HTTP/1.1 {status}\r\ncontent-length: {}\r\nconnection: close\r\n",
        body.len()
    );
    if !content_type.is_empty() {
        text.push_str(&format!("content-type: {content_type}\r\n"));
    }
    for (name, value) in extra {
        text.push_str(&format!("{name}: {value}\r\n"));
    }
    text.push_str("\r\n");
    text.push_str(body);
    Reply::Now(text.into_bytes())
}

/// A board file.
pub fn file_reply(body: &[u8]) -> Reply {
    let mut bytes = format!(
        "HTTP/1.1 200 OK\r\ncontent-length: {}\r\ncontent-type: application/octet-stream\r\nconnection: close\r\n\r\n",
        body.len()
    )
    .into_bytes();
    bytes.extend(body);
    Reply::Now(bytes)
}

pub fn json_reply(status: &str, body: &str) -> Reply {
    http(status, "application/json;charset=utf-8", body, &[])
}

/// An address nothing listens on. Port 0 fails the connect at once, where a closed port would
/// cost about 2 s on Windows, which retries a refused connect.
pub fn closed_port_url() -> String {
    "http://127.0.0.1:0".into()
}

/// A fresh, empty directory under the target dir.
pub fn temp_dir(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join("buddy-link")
        .join(format!("{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}
