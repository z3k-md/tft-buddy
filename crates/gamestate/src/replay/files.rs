//! The files of a recording.

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::Value;

/// A file of a recording: a whole frame, or a cut of one.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Recorded {
    /// When it was captured, Unix ms.
    pub t_ms: u64,
    pub path: PathBuf,
}

/// A recording's frames, oldest first: those its `frames.jsonl` lists (`{"t_ms", "file"}`), or
/// without one the files named by their time.
pub fn frames_in(dir: &Path) -> Result<Vec<Recorded>, String> {
    let mut frames: Vec<Recorded> = match fs::read_to_string(dir.join("frames.jsonl")) {
        Ok(list) => list
            .lines()
            .filter_map(|l| serde_json::from_str::<Value>(l).ok())
            .filter_map(|l| {
                Some(Recorded {
                    t_ms: l["t_ms"].as_u64()?,
                    path: dir.join(l["file"].as_str()?),
                })
            })
            .collect(),
        Err(_) => fs::read_dir(dir)
            .map_err(|e| format!("{}: {e}", dir.display()))?
            .filter_map(|e| named_by_time(e.ok()?.path()))
            .collect(),
    };
    frames.sort();
    Ok(frames)
}

/// A file whose name is when it was captured.
pub(super) fn named_by_time(path: PathBuf) -> Option<Recorded> {
    let t_ms = path.file_stem()?.to_str()?.parse().ok()?;
    Some(Recorded { t_ms, path })
}

/// Every image named, those in a folder in name order.
pub fn images_in(inputs: Vec<PathBuf>) -> Vec<PathBuf> {
    let is_image = |p: &PathBuf| {
        p.extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("jpg") || e.eq_ignore_ascii_case("png"))
    };
    let mut files = Vec::new();
    for input in inputs {
        let Ok(entries) = fs::read_dir(&input) else {
            files.push(input);
            continue;
        };
        let paths = entries.filter_map(|e| e.ok().map(|e| e.path()));
        let mut inside: Vec<PathBuf> = paths.filter(is_image).collect();
        inside.sort();
        files.extend(inside);
    }
    files
}
