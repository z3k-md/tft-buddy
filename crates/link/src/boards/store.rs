//! The board files on disk: the ones the stats pack names (`GET /api/boards/<name>`). A file never
//! changes under its name, so [`BoardStore::sync`] fetches only the ones that are new.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use buddy_set::Catalog;

use super::Boards;
use super::file::Columns;
use crate::client::{Client, LinkError};
use crate::files::write_atomic;
use crate::sample::Sample;
use crate::stats::ExplorerFiles;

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
        self.read(files, sample, |_, path| Ok(std::fs::read(path)?))
            .inspect_err(|e| log::info!("ranked boards: not all on disk ({e})"))
            .ok()
    }

    /// The boards of `sample` in the listed files, fetching the ones not on disk yet. Files no longer
    /// listed are deleted once all it needs are here.
    pub fn sync(
        &self,
        client: &Client,
        files: &ExplorerFiles,
        sample: &Sample,
    ) -> Result<Boards, LinkError> {
        let boards = self.read(files, sample, |name, path| match std::fs::read(path) {
            Ok(bytes) => Ok(bytes),
            // A first sync is dozens of requests: one dropped connection shouldn't end it.
            Err(_) => match client.board_file(name) {
                Err(LinkError::Unreachable { .. }) => client.board_file(name),
                answer => answer,
            },
        })?;
        self.keep_only(files);
        Ok(boards)
    }

    fn read(
        &self,
        files: &ExplorerFiles,
        sample: &Sample,
        get: impl Fn(&str, &Path) -> Result<Vec<u8>, LinkError>,
    ) -> Result<Boards, LinkError> {
        let _span = buddy_perf::span("boards.read");
        if !sample.is_whole() && files.samples.is_none() {
            return Err(LinkError::Decode(
                "it doesn't say which boards are whose".into(),
            ));
        }
        let mut columns = Columns::default();
        let mut everyone = None;
        for name in files.listed(sample) {
            // The name comes from the server and becomes a path here.
            if !is_file_name(name) {
                return Err(LinkError::Decode(format!(
                    "{name:?} isn't a board file's name"
                )));
            }
            let path = self.dir.join(name);
            let bytes = get(name, &path)?;
            let read = if *name == files.comps {
                columns.set_comps(&bytes)
            } else if files.samples.as_ref() == Some(name) {
                everyone = sample.every_rank().map(|all| (columns.clone(), all));
                let all = everyone.as_mut().map(|(c, all)| c.keep(&bytes, all));
                all.unwrap_or(Ok(()))
                    .and_then(|()| columns.keep(&bytes, sample))
            } else {
                columns.push_file(&bytes)
            };
            if let Err(problem) = read {
                // A damaged copy would fail every time: the next sync fetches it again.
                let _ = std::fs::remove_file(&path);
                return Err(LinkError::Decode(format!("{name}: {problem}")));
            }
            if !path.exists()
                && let Err(e) = write_atomic(&path, &bytes)
            {
                log::warn!("ranked boards {}: couldn't write: {e}", path.display());
            }
        }
        let boards = Boards::new(columns, self.catalog.clone());
        Ok(match everyone {
            Some((columns, _)) => boards.among(Boards::new(columns, self.catalog.clone())),
            None => boards,
        })
    }

    fn keep_only(&self, files: &ExplorerFiles) {
        let listed: HashSet<&str> = files
            .boards
            .iter()
            .chain([&files.comps])
            .chain(&files.samples)
            .map(String::as_str)
            .collect();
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

fn is_file_name(name: &str) -> bool {
    name.len() <= 128
        && name.strip_suffix(".bin").is_some_and(|stem| {
            !stem.is_empty() && stem.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
        })
}

#[cfg(test)]
mod tests {
    use super::*;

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
