//! The cuts: a `.png` and the `.json` beside it, always a pair.

use std::fs;
use std::path::{Path, PathBuf};

use serde::Deserialize;
use serde_json::Value;

use super::labels::{LABELLED_MARK, being_labelled, holds_label, protected};
use crate::cut::{Cut, Region};
use crate::state::Reading;

/// The cuts (`.png` with a `.json` beside it) under `dir`, sorted. Dot folders are skipped:
/// `.jobs` holds label packets and `.culled` cuts set aside. So are the folders of
/// regions no longer read ([`Region::RETIRED`]).
pub fn cuts_in(dir: &Path) -> Vec<PathBuf> {
    fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
        let Ok(entries) = fs::read_dir(dir) else {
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

/// The match a cut came from, by its folder's name.
pub fn game_of(png: &Path) -> String {
    name_of(game_folder(png))
}

/// A cut's identity: its region and capture time, as `<region>/<t_ms>`. It leaves out the
/// match folder, which a match split can change.
pub fn cut_id(png: &Path) -> String {
    let region = name_of(png.parent());
    let t_ms = png.file_stem().unwrap_or_default().to_string_lossy();
    format!("{region}/{t_ms}")
}

pub(super) fn game_folder(png: &Path) -> Option<&Path> {
    png.parent()?.parent()
}

fn name_of(folder: Option<&Path>) -> String {
    let name = folder.and_then(Path::file_name).unwrap_or_default();
    name.to_string_lossy().into_owned()
}

/// Saves a cut in a folder, made if need be, with `extra` in its JSON. Says whether it could.
pub fn save_cut(cut: &Cut, dir: &Path, extra: Value) -> bool {
    let region = cut.region().name();
    let _span = buddy_perf::span_of("collect.save", region);
    let saved = fs::create_dir_all(dir)
        .map_err(|e| e.to_string())
        .and_then(|()| cut.save(&dir.join(cut.meta.t_ms.to_string()), extra));
    if let Err(e) = &saved {
        eprintln!("couldn't keep a {region} cut: {e}");
    }
    saved.is_ok()
}

/// What a cut's pipeline read, by its JSON.
pub fn reading_in(json: &Value) -> Option<Reading> {
    Reading::deserialize(&json["reading"]).ok()
}

/// When the cuts in a region's folder were captured, oldest first.
pub(super) fn times_in(dir: &Path) -> Vec<u64> {
    let files = fs::read_dir(dir).into_iter().flatten().flatten();
    let time = |name: &str| name.strip_suffix(".json")?.parse().ok();
    let mut times: Vec<u64> = files
        .filter_map(|file| time(file.file_name().to_str()?))
        .collect();
    times.sort_unstable();
    times
}

/// Deletes the cuts captured at `times` from a region's folder, but for the protected. Gives those that
/// are gone.
pub fn drop_cuts(root: &Path, dir: &Path, times: Vec<u64>) -> Vec<u64> {
    let asked = being_labelled(root);
    let dropped = |t_ms: &u64| {
        let json = dir.join(format!("{t_ms}.json"));
        // The JSON first, so no reader is left with one and no picture.
        let gone = !protected(&json, &asked) && fs::remove_file(&json).is_ok();
        if gone {
            let _ = fs::remove_file(json.with_extension("png"));
        }
        gone
    };
    times.into_iter().filter(dropped).collect()
}

/// Moves the cuts taken after `since_ms` from one game's region folders to another's. When the old
/// game is marked labelled or a moving cut holds a label, the new game is marked first, so a labelled
/// cut is never in an unmarked folder. A cut that couldn't move stays whole where it was, and the
/// errors are returned.
pub fn move_cuts_after(from: &Path, to: &Path, since_ms: u64) -> Result<(), String> {
    let mut moves: Vec<(PathBuf, PathBuf)> = Vec::new();
    for region in fs::read_dir(from).into_iter().flatten().flatten() {
        let (dir, dest) = (region.path(), to.join(region.file_name()));
        let later = times_in(&dir).into_iter().filter(|t_ms| *t_ms > since_ms);
        moves.extend(later.map(|t_ms| {
            let png = format!("{t_ms}.png");
            (dir.join(&png), dest.join(&png))
        }));
    }
    if moves.is_empty() {
        return Ok(());
    }
    let mut pngs = moves.iter().map(|(png, _)| png);
    if from.join(LABELLED_MARK).exists() || pngs.any(|png| holds_label(&png.with_extension("json")))
    {
        fs::create_dir_all(to)
            .and_then(|()| fs::write(to.join(LABELLED_MARK), ""))
            .map_err(|e| {
                let to = to.display();
                format!("couldn't mark {to} labelled, so moved nothing: {e}")
            })?;
    }
    let failed = moves
        .iter()
        .filter_map(|(png, dest)| move_cut(png, dest).err());
    let errors: Vec<String> = failed.collect();
    if errors.is_empty() {
        return Ok(());
    }
    let (n, errors) = (errors.len(), errors.join("; "));
    Err(format!("couldn't move {n} cuts: {errors}"))
}

/// Moves a cut's `.png` and `.json` to `dest` (its new `.png` path) as a pair. It refuses when
/// either file is missing or either destination exists, and puts the `.png` back when the
/// `.json` fails to follow, so a cut is never split between two folders. The error says what
/// happened, and where each file is when they couldn't be kept together.
pub fn move_cut(png: &Path, dest: &Path) -> Result<(), String> {
    move_cut_with(png, dest, |from, to| fs::rename(from, to))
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
        fs::create_dir_all(dir).map_err(|e| format!("making {}: {e}", dir.display()))?;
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
    use super::*;
    use crate::testing::scratch;

    #[test]
    fn a_retired_regions_folder_is_skipped() {
        let (dir, png) = scratch("retired");
        let old = dir.join("g").join("odds");
        fs::create_dir_all(&old).unwrap();
        for ext in ["png", "json"] {
            fs::write(old.join("1").with_extension(ext), "").unwrap();
        }
        assert_eq!(cuts_in(&dir), [png]);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn a_cut_moves_as_a_pair() {
        let (dir, png) = scratch("pair");
        let dest = dir.join(".culled/g/gold/1.png");
        move_cut(&png, &dest).unwrap();
        assert!(!png.exists() && !png.with_extension("json").exists());
        assert!(dest.exists() && dest.with_extension("json").exists());
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn a_cut_whose_json_has_a_file_in_the_way_does_not_move() {
        let (dir, png) = scratch("blocked");
        let dest = dir.join(".culled/g/gold/1.png");
        fs::create_dir_all(dest.parent().unwrap()).unwrap();
        fs::write(dest.with_extension("json"), b"other").unwrap();
        assert!(move_cut(&png, &dest).is_err());
        assert!(png.exists() && png.with_extension("json").exists());
        assert!(!dest.exists());
        let _ = fs::remove_dir_all(dir);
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
            fs::rename(from, to)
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
            fs::rename(from, to)
        })
        .unwrap_err();
        assert!(err.contains("split"), "{err}");
        let _ = fs::remove_dir_all(dir);
    }
}
