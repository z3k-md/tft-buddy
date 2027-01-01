//! A payload of the catalog server's kept on disk, so the app has it from its first frame and with
//! the server down, and refreshed with `If-None-Match`, so an unchanged one costs a 304.

use std::io;
use std::marker::PhantomData;
use std::path::{Path, PathBuf};
use std::time::Duration;

use buddy_system::{now_ms, read_json, write_json};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::client::{Client, Fetched, LinkError};

pub trait Payload: Serialize + DeserializeOwned {
    const ROUTE: &str;
    /// The contract version this app reads.
    const SCHEMA: u32;
    /// The cache file's name.
    const FILE: &str;
    /// Whether a copy is good only for the server it came from, which its file then names.
    const PER_SERVER: bool;
    /// How long it may take to come, over a slow connection.
    const TIMEOUT: Duration;

    fn schema(&self) -> u32;

    /// Whether it has everything this app reads. A copy an older build kept is without what that build
    /// didn't know, so it's fetched again, though the server's is unchanged.
    fn complete(&self) -> bool {
        true
    }

    /// Whether it's from before the copy kept, which then stays.
    fn older_than(&self, _kept: &Self) -> bool {
        false
    }

    /// What makes a payload unusable though it parsed: such a one is neither loaded nor kept.
    fn problem(&self) -> Option<String> {
        None
    }
}

/// What a cache file holds.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Cached<P> {
    /// `Client::base_url` of the server it came from, for a payload that is [`Payload::PER_SERVER`].
    #[serde(skip_serializing_if = "Option::is_none")]
    pub server: Option<String>,
    /// Where on it, when not at [`Payload::ROUTE`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub route: Option<String>,
    /// As the server sent it, quotes included.
    pub etag: Option<String>,
    /// When it was last confirmed current (fetched, or answered 304), Unix ms.
    pub fetched_ms: u64,
    pub pack: P,
}

impl<P: Payload> Cached<P> {
    fn is_from(&self, client: &Client, route: &str) -> bool {
        (!P::PER_SERVER || self.server.as_deref() == Some(client.base_url()))
            && self.route.as_deref().unwrap_or(P::ROUTE) == route
    }
}

pub struct Cache<P> {
    path: PathBuf,
    payload: PhantomData<P>,
}

impl<P: Payload> Cache<P> {
    /// The cache in the app's cache folder.
    pub fn new(folder: &Path) -> Self {
        Self {
            path: folder.join(P::FILE),
            payload: PhantomData,
        }
    }

    /// The copy kept, wherever it came from; `None` when there is none this app can use.
    pub fn load(&self) -> Option<Cached<P>> {
        let cached: Cached<P> = read_json(&self.path, "cache")?;
        let (found, ours) = (cached.pack.schema(), P::SCHEMA);
        if found != ours {
            let path = self.path.display();
            log::warn!("cache {path}: contract version {found}, not {ours}; ignoring it");
            return None;
        }
        if let Some(problem) = cached.pack.problem() {
            log::warn!("cache {}: {problem}; ignoring it", self.path.display());
            return None;
        }
        Some(cached)
    }

    /// The copy of what `client`'s server has at `route`.
    pub fn load_from(&self, client: &Client, route: &str) -> Option<Cached<P>> {
        self.load().filter(|kept| kept.is_from(client, route))
    }

    pub fn store(&self, cached: &Cached<P>) -> io::Result<()> {
        write_json(&self.path, cached)
    }

    /// [`Cache::refresh_at`] the payload's own route.
    pub fn refresh(&self, client: &Client) -> Result<(Cached<P>, bool), LinkError> {
        self.refresh_at(client, P::ROUTE)
    }

    /// Asks the server at `route` for a newer payload than the copy from there, and stores what is
    /// now current. Returns it, with whether it is new, even when it couldn't be written: the app is
    /// better off with it in memory than without.
    pub fn refresh_at(&self, client: &Client, route: &str) -> Result<(Cached<P>, bool), LinkError> {
        let kept = self.load_from(client, route);
        let known = kept.as_ref().filter(|c| c.pack.complete());
        let etag = known.and_then(|c| c.etag.as_deref());
        let (current, new) = match (client.fetch::<P>(route, etag, P::SCHEMA, P::TIMEOUT)?, kept) {
            (Fetched::New { value: pack, .. }, Some(kept)) if pack.older_than(&kept.pack) => {
                log::info!("GET {route}: older than the copy kept; keeping that");
                return Ok((kept, false));
            }
            (Fetched::New { value: pack, etag }, _) => {
                if let Some(problem) = pack.problem() {
                    return Err(LinkError::Decode(format!("GET {route}: {problem}")));
                }
                let current = Cached {
                    server: P::PER_SERVER.then(|| client.base_url().to_owned()),
                    route: (route != P::ROUTE).then(|| route.to_owned()),
                    etag,
                    fetched_ms: now_ms(),
                    pack,
                };
                (current, true)
            }
            (Fetched::NotModified, kept) => {
                let mut kept = kept.expect("only the kept copy's ETag is answered 304");
                kept.fetched_ms = now_ms();
                (kept, false)
            }
        };
        if let Err(e) = self.store(&current) {
            log::warn!("cache {}: couldn't write: {e}", self.path.display());
        }
        Ok((current, new))
    }
}
