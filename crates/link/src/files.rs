//! The app's small files on disk: written whole or not at all, and read back leniently.

use std::io::{self, Write};
use std::path::{Path, PathBuf};

use serde::Serialize;
use serde::de::DeserializeOwned;

/// Writes `bytes` to `path` whole or not at all, so a crash mid-write never leaves half a file:
/// through `<path>.tmp` beside it, flushed to disk, then a rename over the old file (Windows too:
/// `MoveFileEx` with `REPLACE_EXISTING`). The flush means a power cut after the rename finds the
/// new bytes, not an empty file. Makes the folder when it's missing.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir)?;
    }
    let mut temp = path.as_os_str().to_owned();
    temp.push(".tmp");
    let temp = PathBuf::from(temp);
    write_synced(&temp, bytes).inspect_err(|_| {
        let _ = std::fs::remove_file(&temp);
    })?;
    std::fs::rename(&temp, path).inspect_err(|_| {
        let _ = std::fs::remove_file(&temp);
    })
}

fn write_synced(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut f = std::fs::File::create(path)?;
    f.write_all(bytes)?;
    f.sync_all()
}

/// Writes `value` to `path` as JSON, whole or not at all ([`write_atomic`]).
pub fn write_json<T: Serialize>(path: &Path, value: &T) -> io::Result<()> {
    write_atomic(path, &serde_json::to_vec(value)?)
}

/// The time now, Unix ms (0 if the clock is before 1970).
pub(crate) fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// `path` read as JSON; `None` when it's missing, or (logged, naming it `what`) when it can't be
/// read or parsed.
pub fn read_json<T: DeserializeOwned>(path: &Path, what: &str) -> Option<T> {
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return None,
        Err(e) => {
            log::warn!("{what} {}: {e}", path.display());
            return None;
        }
    };
    serde_json::from_slice(&bytes)
        .inspect_err(|e| log::warn!("{what} {}: {e}; ignoring it", path.display()))
        .ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_replace_whole_files_and_reads_skip_bad_ones() {
        let dir = std::env::temp_dir().join(format!("buddy-files-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("deep/x.json");
        assert_eq!(read_json::<u32>(&path, "x"), None);
        write_json(&path, &1).unwrap();
        write_json(&path, &22).unwrap();
        assert_eq!(read_json::<u32>(&path, "x"), Some(22));
        assert!(!dir.join("deep/x.json.tmp").exists());
        write_atomic(&path, b"{ not json").unwrap();
        assert_eq!(read_json::<u32>(&path, "x"), None);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
