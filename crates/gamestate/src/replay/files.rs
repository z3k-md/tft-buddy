//! The files of a recording.

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::Value;

/// A recording's frames with when each was captured, Unix ms, oldest first: those its
/// `frames.jsonl` lists (`{"t_ms", "file"}`), or without one the files named by their time.
pub fn frames_in(dir: &Path) -> Result<Vec<(u64, PathBuf)>, String> {
    let mut frames: Vec<(u64, PathBuf)> = match fs::read_to_string(dir.join("frames.jsonl")) {
        Ok(list) => list
            .lines()
            .filter_map(|l| serde_json::from_str::<Value>(l).ok())
            .filter_map(|l| Some((l["t_ms"].as_u64()?, dir.join(l["file"].as_str()?))))
            .collect(),
        Err(_) => fs::read_dir(dir)
            .map_err(|e| format!("{}: {e}", dir.display()))?
            .filter_map(|e| {
                let path = e.ok()?.path();
                Some((path.file_stem()?.to_str()?.parse().ok()?, path))
            })
            .collect(),
    };
    frames.sort();
    Ok(frames)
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
