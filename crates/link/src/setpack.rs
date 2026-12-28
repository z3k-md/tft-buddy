//! The set pack kept on disk, so the app has ids from its first frame even when the server is
//! down, and refreshed with `If-None-Match` so an unchanged pack costs a 304.

use std::io;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::cache::{self, Cached};
use crate::client::{Client, LinkError};
use crate::contract::{SCHEMA, SetPack};
use crate::files::write_json;

/// What the cache file holds.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CachedPack {
    /// The ETag the server sent with it, quotes included.
    pub etag: Option<String>,
    /// When it was last confirmed current (fetched, or answered 304), Unix ms.
    pub fetched_ms: u64,
    pub pack: SetPack,
}

impl Cached for CachedPack {
    const WHAT: &str = "set pack cache";
    const ROUTE: &str = "GET /api/setpack";
    const SCHEMA: u32 = SCHEMA;

    fn schema(&self) -> u32 {
        self.pack.schema
    }

    fn etag(&self) -> Option<&str> {
        self.etag.as_deref()
    }

    fn confirm(&mut self, now_ms: u64) {
        self.fetched_ms = now_ms;
    }
}

pub struct SetPackCache {
    path: PathBuf,
}

impl SetPackCache {
    /// The cache file's name inside the app's cache directory.
    pub const FILE: &str = "setpack.json";

    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }

    /// The cached pack; `None` when there is none, it can't be read, or it was written under
    /// another contract version.
    pub fn load(&self) -> Option<CachedPack> {
        cache::load(&self.path)
    }

    /// Writes whole or not at all.
    pub fn store(&self, cached: &CachedPack) -> io::Result<()> {
        write_json(&self.path, cached)
    }

    /// Asks the server for a newer pack than the cached one and stores what comes back. Returns
    /// the pack now current and whether it is new; a pack that couldn't be written is still
    /// returned.
    pub fn refresh(&self, client: &Client) -> Result<(CachedPack, bool), LinkError> {
        cache::refresh(
            &self.path,
            self.load(),
            |etag| client.setpack(etag),
            |pack, etag, fetched_ms| {
                Ok(CachedPack {
                    etag,
                    fetched_ms,
                    pack,
                })
            },
        )
    }
}
