//! The dataset's folders and a recording's files. A cut lies in `<match>/<region>/<t_ms>.png`, its
//! JSON beside it.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::cut::Region;

/// Where dev builds keep what they collect. It isn't in the app's own folders, so nothing that clears
/// those takes it along.
pub fn collected() -> PathBuf {
    let caches = if cfg!(target_os = "macos") {
        Path::new(&std::env::var_os("HOME").unwrap_or_default()).join("Library/Caches")
    } else {
        PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default())
    };
    caches.join("tft-buddy-lab")
}

/// Where dev builds collect their cuts.
pub fn dataset() -> PathBuf {
    collected().join("dataset")
}

/// The cuts (`.png` with a `.json` beside it) under `dir`, sorted. Dot folders are skipped:
/// `.jobs` holds label packets and `.culled` cuts set aside. So are the folders of
/// regions no longer read ([`Region::RETIRED`]).
pub fn cuts_in(dir: &Path) -> Vec<PathBuf> {
    fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for path in entries.filter_map(|e| e.ok().map(|e| e.path())) {
            let skip = path.file_name().is_some_and(|n| {
                let n = n.to_string_lossy();
                n.starts_with('.') || Region::RETIRED.contains(&n.as_ref())
            });
            if path.is_dir() && !skip {
                walk(&path, out);
            } else if path.extension().is_some_and(|x| x == "png")
                && path.with_extension("json").exists()
            {
                out.push(path);
            }
        }
    }
    let mut out = Vec::new();
    walk(dir, &mut out);
    out.sort();
    out
}

/// A recording's frames with when each was captured, Unix ms, oldest first: those its
/// `frames.jsonl` lists (`{"t_ms", "file"}`), or without one the files named by their time.
pub fn frames_in(dir: &Path) -> Result<Vec<(u64, PathBuf)>, String> {
    let mut frames: Vec<(u64, PathBuf)> = match std::fs::read_to_string(dir.join("frames.jsonl")) {
        Ok(list) => list
            .lines()
            .filter_map(|l| serde_json::from_str::<Value>(l).ok())
            .filter_map(|l| Some((l["t_ms"].as_u64()?, dir.join(l["file"].as_str()?))))
            .collect(),
        Err(_) => std::fs::read_dir(dir)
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
        let Ok(entries) = std::fs::read_dir(&input) else {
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

/// The match a cut came from, by its folder's name.
pub fn game_of(png: &Path) -> String {
    name_of(game_folder(png))
}

/// The file whose presence in a match's folder holds the whole match out.
pub const HELD_OUT_MARK: &str = ".held-out";

/// Whether a cut is held out: its match's folder holds a [`HELD_OUT_MARK`].
pub fn is_held_out(png: &Path) -> bool {
    game_folder(png).is_some_and(|game| game.join(HELD_OUT_MARK).exists())
}

/// A cut's identity: its region and capture time, as `<region>/<t_ms>`. It leaves out the
/// match folder, which a match split can change.
pub fn cut_id(png: &Path) -> String {
    let region = name_of(png.parent());
    let t_ms = png.file_stem().unwrap_or_default().to_string_lossy();
    format!("{region}/{t_ms}")
}

fn game_folder(png: &Path) -> Option<&Path> {
    png.parent()?.parent()
}

fn name_of(folder: Option<&Path>) -> String {
    let name = folder.and_then(Path::file_name).unwrap_or_default();
    name.to_string_lossy().into_owned()
}

/// The cuts out in a round of labelling, by [`cut_id`]: a vote on one is still to come,
/// and it must be there to take it. Its packets are folders in the dataset's `.jobs`, each batch
/// a JSON with the `cuts` it asks about.
pub fn being_labelled(dataset: &Path) -> BTreeSet<String> {
    let files = |dir: &Path| {
        let entries = std::fs::read_dir(dir).into_iter().flatten().flatten();
        entries.map(|e| e.path()).collect::<Vec<_>>()
    };
    files(&dataset.join(".jobs"))
        .iter()
        .flat_map(|packet| files(packet))
        .filter(|f| f.extension().is_some_and(|x| x == "json"))
        .filter_map(|f| serde_json::from_str::<Value>(&std::fs::read_to_string(f).ok()?).ok())
        .filter_map(|batch| serde_json::from_value::<Vec<PathBuf>>(batch["cuts"].clone()).ok())
        .flatten()
        .map(|cut| cut_id(&cut))
        .collect()
}

/// Moves a cut's `.png` and `.json` to `dest` (its new `.png` path) as a pair. It refuses when
/// either file is missing or either destination exists, and puts the `.png` back when the
/// `.json` fails to follow, so a cut is never split between two folders. The error says what
/// happened, and where each file is when they couldn't be kept together.
pub fn move_cut(png: &Path, dest: &Path) -> Result<(), String> {
    move_cut_with(png, dest, |from, to| std::fs::rename(from, to))
}

fn move_cut_with(
    png: &Path,
    dest: &Path,
    mut rename: impl FnMut(&Path, &Path) -> std::io::Result<()>,
) -> Result<(), String> {
    let (json, dest_json) = (png.with_extension("json"), dest.with_extension("json"));
    for (from, to) in [(png, dest), (json.as_path(), dest_json.as_path())] {
        if !from.exists() {
            return Err(format!("{} is missing", from.display()));
        }
        if to.exists() {
            return Err(format!("{} already exists", to.display()));
        }
    }
    if let Some(dir) = dest.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("making {}: {e}", dir.display()))?;
    }
    rename(png, dest).map_err(|e| format!("moving {}: {e}", png.display()))?;
    if let Err(e) = rename(&json, &dest_json) {
        return Err(match rename(dest, png) {
            Ok(()) => format!("moving {}: {e}; its .png was put back", json.display()),
            Err(back) => format!(
                "moving {}: {e}; putting its .png back failed too ({back}): the cut is split, \
                 its .png at {} and its .json at {}",
                json.display(),
                dest.display(),
                json.display()
            ),
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_marked_match_is_held_out_whole() {
        let (dir, png) = scratch("held");
        assert!(!is_held_out(&png));
        std::fs::write(dir.join("g").join(HELD_OUT_MARK), b"").unwrap();
        assert!(is_held_out(&png));
        assert!(is_held_out(&dir.join("g/timer/2.png")));
        assert!(!is_held_out(&dir.join("other/gold/1.png")));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_retired_regions_folder_is_skipped() {
        let (dir, png) = scratch("retired");
        let old = dir.join("g").join("odds");
        std::fs::create_dir_all(&old).unwrap();
        for ext in ["png", "json"] {
            std::fs::write(old.join("1").with_extension(ext), "").unwrap();
        }
        assert_eq!(cuts_in(&dir), [png]);
        let _ = std::fs::remove_dir_all(dir);
    }

    /// A fresh folder with a cut in it, `<dir>/g/gold/1.png` and `.json`.
    fn scratch(name: &str) -> (PathBuf, PathBuf) {
        let dir = std::env::temp_dir().join(format!(
            "buddy-bench-{name}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        ));
        let png = dir.join("g/gold/1.png");
        std::fs::create_dir_all(png.parent().unwrap()).unwrap();
        std::fs::write(&png, b"png").unwrap();
        std::fs::write(png.with_extension("json"), b"{}").unwrap();
        (dir, png)
    }

    #[test]
    fn cuts_out_to_be_labelled_are_known_by_id() {
        let (dir, png) = scratch("jobs");
        assert!(being_labelled(&dir).is_empty(), "no packets");
        let packet = dir.join(".jobs/round-1");
        std::fs::create_dir_all(&packet).unwrap();
        let write = |file: PathBuf, text: String| std::fs::write(file, text).unwrap();
        // As the labelling tool writes them: the cuts by their JSON.
        let batch = json!({
            "seat": "one", "region": "gold",
            "cuts": [png.with_extension("json"), dir.join("g/timer/2.json")],
        });
        write(packet.join("01.json"), batch.to_string());
        let other = json!({ "cuts": [dir.join("h/stage/3.json")] });
        write(packet.join("02.json"), other.to_string());
        // Neither a batch: the round's seats, a batch cut short, its instructions.
        let seats = json!({ "seats": ["one"] });
        write(dir.join(".jobs/roster.json"), seats.to_string());
        write(packet.join("03.json"), r#"{"cuts": ["g/xp/4.js"#.into());
        write(packet.join("01.md"), "Read these".into());
        let ids = ["gold/1", "stage/3", "timer/2"].map(String::from);
        assert_eq!(being_labelled(&dir), BTreeSet::from(ids));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_cut_moves_as_a_pair() {
        let (dir, png) = scratch("pair");
        let dest = dir.join(".culled/g/gold/1.png");
        move_cut(&png, &dest).unwrap();
        assert!(!png.exists() && !png.with_extension("json").exists());
        assert!(dest.exists() && dest.with_extension("json").exists());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_cut_whose_json_has_a_file_in_the_way_does_not_move() {
        let (dir, png) = scratch("blocked");
        let dest = dir.join(".culled/g/gold/1.png");
        std::fs::create_dir_all(dest.parent().unwrap()).unwrap();
        std::fs::write(dest.with_extension("json"), b"other").unwrap();
        assert!(move_cut(&png, &dest).is_err());
        assert!(png.exists() && png.with_extension("json").exists());
        assert!(!dest.exists());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_png_moved_without_its_json_goes_back() {
        let (dir, png) = scratch("rollback");
        let dest = dir.join(".culled/g/gold/1.png");
        let mut calls = 0;
        let err = move_cut_with(&png, &dest, |from, to| {
            calls += 1;
            if calls == 2 {
                return Err(std::io::Error::other("locked"));
            }
            std::fs::rename(from, to)
        })
        .unwrap_err();
        assert!(err.contains("put back"), "{err}");
        assert!(png.exists() && png.with_extension("json").exists());
        assert!(!dest.exists());

        // When even the way back fails, the error says where each file is.
        let mut calls = 0;
        let err = move_cut_with(&png, &dest, |from, to| {
            calls += 1;
            if calls >= 2 {
                return Err(std::io::Error::other("locked"));
            }
            std::fs::rename(from, to)
        })
        .unwrap_err();
        assert!(err.contains("split"), "{err}");
        let _ = std::fs::remove_dir_all(dir);
    }
}
