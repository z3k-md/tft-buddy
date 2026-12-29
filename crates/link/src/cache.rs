//! A payload of the catalog server's kept on disk, so the app has it from its first frame and with
//! the server down, and refreshed with `If-None-Match`, so an unchanged one costs a 304.

use std::io;
use std::marker::PhantomData;
use std::path::{Path, PathBuf};

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::client::{Client, Fetched, LinkError};
use crate::files::{now_ms, read_json, write_json};

pub trait Payload: Serialize + DeserializeOwned {
    const ROUTE: &str;
    /// The contract version this app reads.
    const SCHEMA: u32;
    /// The cache file's name.
    const FILE: &str;
    /// Whether the cache file says which server it came from.
    const NOTES_SERVER: bool;

    fn schema(&self) -> u32;

    /// Whether it has everything this app reads. A copy an older build kept is without what that build
    /// didn't know, so it's fetched again, though the server's is unchanged.
    fn complete(&self) -> bool {
        true
    }

    /// What makes a payload unusable though it parsed: such a one is neither loaded nor kept.
    fn problem(&self) -> Option<String> {
        None
    }
}

/// What a cache file holds.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Cached<P> {
    /// `Client::base_url` of the server it came from, for a payload that notes it.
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

    /// `None` when there is no copy, or none this app can use.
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

    pub fn store(&self, cached: &Cached<P>) -> io::Result<()> {
        write_json(&self.path, cached)
    }

    /// [`Cache::refresh_at`] the payload's own route.
    pub fn refresh(
        &self,
        client: &Client,
        cached: Option<Cached<P>>,
    ) -> Result<(Cached<P>, bool), LinkError> {
        self.refresh_at(P::ROUTE, client, cached)
    }

    /// Asks the server at `route` for a newer payload than `cached`, which came from there, and
    /// stores what is now current. Returns it, with whether it is new, even when it couldn't be
    /// written: the app is better off with it in memory than without.
    pub fn refresh_at(
        &self,
        route: &str,
        client: &Client,
        cached: Option<Cached<P>>,
    ) -> Result<(Cached<P>, bool), LinkError> {
        let known = cached.as_ref().filter(|c| c.pack.complete());
        let etag = known.and_then(|c| c.etag.as_deref());
        let (current, new) = match (client.fetch::<P>(route, etag, P::SCHEMA)?, cached) {
            (Fetched::New { value: pack, etag }, _) => {
                if let Some(problem) = pack.problem() {
                    return Err(LinkError::Decode(format!("GET {route}: {problem}")));
                }
                let current = Cached {
                    server: P::NOTES_SERVER.then(|| client.base_url().to_owned()),
                    route: (route != P::ROUTE).then(|| route.to_owned()),
                    etag,
                    fetched_ms: now_ms(),
                    pack,
                };
                (current, true)
            }
            (Fetched::NotModified, Some(cached)) => {
                let fetched_ms = now_ms();
                (
                    Cached {
                        fetched_ms,
                        ..cached
                    },
                    false,
                )
            }
            // The server ignored that it was sent no ETag.
            (Fetched::NotModified, None) => {
                return Err(LinkError::Decode(format!(
                    "GET {route} answered 304 to a request without an ETag"
                )));
            }
        };
        if let Err(e) = self.store(&current) {
            log::warn!("cache {}: couldn't write: {e}", self.path.display());
        }
        Ok((current, new))
    }
}
