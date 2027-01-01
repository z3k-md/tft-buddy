//! The board files on disk: the ones the stats pack names. A file never changes under its name, so
//! [`BoardStore::sync`] fetches only the ones that are new.

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use buddy_set::Catalog;
use buddy_system::write_atomic;

use super::Boards;
use super::file::Columns;
use crate::client::{Client, Limits, LinkError};
use crate::sample::Sample;
use crate::stats::ExplorerFiles;

/// For one file: 1 MB has to make it over a slow connection.
const LIMITS: Limits = Limits::within(Duration::from_secs(60));

/// The board files on disk, in a folder of their own.
pub struct BoardStore {
    dir: PathBuf,
    catalog: Arc<Catalog>,
}

impl BoardStore {
    /// The folder's name inside the app's cache directory.
    pub const DIR: &str = "boards";

    pub fn new(dir: impl Into<PathBuf>, catalog: Arc<Catalog>) -> Self {
        let dir = dir.into();
        Self { dir, catalog }
    }

    /// The boards of `sample` in the listed files, with every rank's beside them, from disk alone;
    /// `None` when a file is missing or can't be read.
    pub fn load(&self, files: &ExplorerFiles, sample: &Sample) -> Option<Boards> {
        self.read(files, sample, None)
            .inspect_err(|e| log::info!("ranked boards: not all on disk ({e})"))
            .ok()
    }

    /// The boards of `sample` in the listed files, fetching the ones not on disk yet, or damaged
    /// there. Files no longer listed are deleted once all it needs are here.
    pub fn sync(
        &self,
        client: &Client,
        files: &ExplorerFiles,
        sample: &Sample,
    ) -> Result<Boards, LinkError> {
        let boards = self.read(files, sample, Some(client))?;
        self.keep_only(files);
        Ok(boards)
    }

    fn read(
        &self,
        files: &ExplorerFiles,
        sample: &Sample,
        server: Option<&Client>,
    ) -> Result<Boards, LinkError> {
        let _span = buddy_perf::span("boards.read");
        let samples = match &files.samples {
            _ if sample.is_whole() => None,
            Some(name) => Some(name),
            None => {
                let problem = "it doesn't say which boards are whose";
                return Err(LinkError::Decode(problem.into()));
            }
        };
        let mut columns = Columns::default();
        for name in &files.boards {
            self.open(name, server, |bytes| columns.push_file(bytes))?;
        }
        self.open(&files.comps, server, |bytes| columns.set_comps(bytes))?;

        let boards = |columns| Boards::new(columns, self.catalog.clone());
        let Some(samples) = samples else {
            return Ok(boards(columns));
        };
        let every_rank = sample.every_rank();
        let (some, everyone) = self.open(samples, server, |bytes| {
            let everyone = every_rank.as_ref().map(|all| columns.sampled(bytes, all));
            Ok((columns.sampled(bytes, sample)?, everyone.transpose()?))
        })?;
        Ok(match everyone {
            Some(everyone) => boards(some).among(boards(everyone)),
            None => boards(some),
        })
    }

    /// What `read` makes of the file called `name`: the copy on disk or, when that is missing or
    /// damaged, the one on `server`, which is then kept.
    fn open<T>(
        &self,
        name: &str,
        server: Option<&Client>,
        mut read: impl FnMut(&[u8]) -> Result<T, String>,
    ) -> Result<T, LinkError> {
        // The name comes from the server and becomes a path here.
        if !is_file_name(name) {
            let problem = format!("{name:?} isn't a board file's name");
            return Err(LinkError::Decode(problem));
        }
        let mut read = |bytes: &[u8]| {
            read(bytes).map_err(|problem| LinkError::Decode(format!("{name}: {problem}")))
        };
        let path = self.dir.join(name);
        let kept = std::fs::read(&path).map_err(LinkError::from);
        let server = match (kept.and_then(|bytes| read(&bytes)), server) {
            (Err(_), Some(server)) => server,
            (kept, _) => return kept,
        };
        let bytes = download(server, name, LIMITS)?;
        let found = read(&bytes)?;
        if let Err(e) = write_atomic(&path, &bytes) {
            log::warn!("ranked boards {}: couldn't write: {e}", path.display());
        }
        Ok(found)
    }

    fn keep_only(&self, files: &ExplorerFiles) {
        let listed: HashSet<&str> = files.names().map(String::as_str).collect();
        let Ok(entries) = std::fs::read_dir(&self.dir) else {
            return;
        };
        for entry in entries.flatten() {
            let name = entry.file_name();
            if name
                .to_str()
                .is_some_and(|n| is_file_name(n) && !listed.contains(n))
            {
                let _ = std::fs::remove_file(entry.path());
            }
        }
    }
}

fn download(server: &Client, name: &str, limits: Limits) -> Result<Vec<u8>, LinkError> {
    let path = format!("/api/boards/{name}");
    match server.file(&path, limits) {
        // A first sync is dozens of requests: one that's dropped or stalls shouldn't end it.
        Err(e) if e.is_unreachable() => server.file(&path, limits),
        answer => answer,
    }
}

fn is_file_name(name: &str) -> bool {
    name.len() <= 128
        && name.strip_suffix(".bin").is_some_and(|stem| {
            !stem.is_empty() && stem.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
        })
}

#[cfg(test)]
mod tests {
    use std::io::{Read, Write};
    use std::net::TcpListener;

    use super::*;

    #[test]
    fn a_download_that_stalls_is_tried_once_more() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let server = Client::new(&listener.local_addr().unwrap().to_string()).unwrap();
        std::thread::spawn(move || {
            let _stalled = listener.accept().unwrap();
            let (mut second, _) = listener.accept().unwrap();
            let _ = second.read(&mut [0; 1024]);
            let answer = b"HTTP/1.1 200 OK\r\ncontent-length: 2\r\nconnection: close\r\n\r\nok";
            second.write_all(answer).unwrap();
        });
        let limits = Limits::within(Duration::from_millis(500));
        assert_eq!(download(&server, "comps-1.bin", limits).unwrap(), b"ok");
    }

    #[test]
    fn only_plain_names_become_paths() {
        assert!(is_file_name("boards-12-19bqliiaroo0m.bin"));
        for bad in [
            "",
            ".bin",
            "../x.bin",
            "a/b.bin",
            "a\\b.bin",
            "C:x.bin",
            "x.bin.exe",
            "x",
        ] {
            assert!(!is_file_name(bad), "{bad:?}");
        }
    }
}
