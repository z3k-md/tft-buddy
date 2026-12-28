//! The client against a fake server on 127.0.0.1: how it reads each answer, and which error each
//! failure becomes (tests/setpack.rs checks what it sends). Never touches the real server.

mod common;

use std::time::{Duration, Instant};

use buddy_link::*;
use common::*;

fn client_with(url: &str, f: impl FnOnce(&mut ClientConfig)) -> Client {
    let mut config = ClientConfig::new(url);
    f(&mut config);
    Client::new(config).unwrap()
}

#[test]
fn passes_the_servers_error_text_through() {
    let fake = Fake::start(vec![
        json_reply("400 Bad Request", r#"{"error":"Unknown set."}"#),
        json_reply("401 Unauthorized", r#"{"error":"Not allowed."}"#),
        http("502 Bad Gateway", "text/html", "<html>proxy</html>", &[]),
    ]);
    let client = fake.client();

    let e = client.setpack(None).unwrap_err();
    assert!(matches!(&e, LinkError::Http { status: 400, .. }), "{e:?}");
    assert_eq!(e.to_string(), "Unknown set.");
    assert!(!e.is_unreachable());

    let e = client.setpack(None).unwrap_err();
    assert!(matches!(&e, LinkError::Http { status: 401, .. }), "{e:?}");
    assert_eq!(e.to_string(), "Not allowed.");

    let e = client.setpack(None).unwrap_err();
    assert_eq!(e.to_string(), "The server answered 502 Bad Gateway.");
}

#[test]
fn tells_bad_payloads_apart() {
    let mut newer = serde_json::to_value(setpack()).unwrap();
    newer["schema"] = 2.into();
    let fake = Fake::start(vec![
        json_reply("200 OK", &newer.to_string()),
        http(
            "200 OK",
            "text/html",
            "<!doctype html><title>a web page</title>",
            &[],
        ),
        json_reply("200 OK", r#"{"schema":1,"units":"nope"}"#),
    ]);
    let client = fake.client();

    let e = client.setpack(None).unwrap_err();
    assert!(
        matches!(
            e,
            LinkError::Schema {
                found: 2,
                expected: 1
            }
        ),
        "{e:?}"
    );
    let e = client.setpack(None).unwrap_err();
    assert!(
        matches!(&e, LinkError::Decode(m) if m.contains("expected JSON") && m.contains("text/html")),
        "{e:?}"
    );
    let e = client.setpack(None).unwrap_err();
    assert!(
        matches!(&e, LinkError::Decode(m) if m.starts_with("GET /api/setpack")),
        "{e:?}"
    );
}

#[test]
fn a_server_that_isnt_there_is_unreachable() {
    let url = closed_port_url();
    let client = Client::new(ClientConfig::new(&url)).unwrap();
    let started = Instant::now();
    let e = client.setpack(None).unwrap_err();
    assert!(
        matches!(&e, LinkError::Unreachable { url: u, .. } if *u == url),
        "{e:?}"
    );
    assert!(e.is_unreachable());
    assert!(
        e.to_string()
            .starts_with("couldn't reach the server at http://127.0.0.1:")
    );
    // Port 0 fails at once everywhere, with no connect retries.
    assert!(started.elapsed() < Duration::from_secs(1));
}

#[test]
fn a_silent_server_times_out() {
    let fake = Fake::start(vec![Reply::Hang(Duration::from_secs(3))]);
    let client = client_with(&fake.url, |c| c.timeout = Duration::from_millis(300));
    let started = Instant::now();
    let e = client.setpack(None).unwrap_err();
    assert!(matches!(e, LinkError::Timeout), "{e:?}");
    assert!(started.elapsed() < Duration::from_secs(2));
}
