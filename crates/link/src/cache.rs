//! What the set pack's cache ([`crate::setpack`]) and the stats pack's ([`crate::stats`]) share: a
//! server payload kept in one file with its ETag, and refreshed with `If-None-Match`, so an
//! unchanged payload costs a 304.

use std::io;
use std::path::Path;

use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::client::{Fetched, LinkError};
use crate::files::{now_ms, read_json, write_atomic};

/// What a cache file holds.
pub(crate) trait Cached: Serialize + DeserializeOwned {
    /// The file, as log lines name it.
    const WHAT: &str;
    /// Where the payload comes from, as errors name it.
    const ROUTE: &str;
    /// The contract version this app reads.
    const SCHEMA: u32;

    /// The contract version it was written under.
    fn schema(&self) -> u32;
    fn etag(&self) -> Option<&str>;
    /// Notes that the server confirmed it current at `now_ms`.
    fn confirm(&mut self, now_ms: u64);
}

/// The copy at `path`; `None` when there is none, it can't be read, or it was written under
/// another contract version (logged).
pub(crate) fn load<C: Cached>(path: &Path) -> Option<C> {
    read_json::<C>(path, C::WHAT).filter(|c| {
        let ours = c.schema() == C::SCHEMA;
        if !ours {
            log::warn!(
                "{} {}: contract version {}, not {}; ignoring it",
                C::WHAT,
                path.display(),
                c.schema(),
                C::SCHEMA
            );
        }
        ours
    })
}

/// Writes whole or not at all ([`write_atomic`]).
pub(crate) fn store<C: Cached>(path: &Path, cached: &C) -> io::Result<()> {
    write_atomic(path, &serde_json::to_vec(cached).map_err(io::Error::other)?)
}

/// Asks the server (`fetch`, given the ETag to send) for a newer payload than `cached`, stores
/// what is now current and returns it, with whether it is new. `keep` makes a new payload the
/// cached copy, given its ETag and the time, or refuses it.
///
/// A copy that couldn't be written to disk is still returned (and the failure logged): the app is
/// better off with it in memory than without.
pub(crate) fn refresh<C: Cached, P>(
    path: &Path,
    cached: Option<C>,
    fetch: impl FnOnce(Option<&str>) -> Result<Fetched<P>, LinkError>,
    keep: impl FnOnce(P, Option<String>, u64) -> Result<C, LinkError>,
) -> Result<(C, bool), LinkError> {
    let (current, new) = match fetch(cached.as_ref().and_then(C::etag))? {
        Fetched::NotModified => {
            // Without a copy, only possible if the server ignores that we sent no If-None-Match.
            let mut cached = cached.ok_or_else(|| {
                LinkError::Decode(format!(
                    "{} answered 304 to a request without an ETag",
                    C::ROUTE
                ))
            })?;
            cached.confirm(now_ms());
            (cached, false)
        }
        Fetched::New { value, etag } => (keep(value, etag, now_ms())?, true),
    };
    if let Err(e) = store(path, &current) {
        log::warn!("{} {}: couldn't write: {e}", C::WHAT, path.display());
    }
    Ok((current, new))
}
