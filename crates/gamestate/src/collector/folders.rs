//! The dataset's folders: a match's name, moving cuts from one to another, and dropping old ones.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use super::log::rejected_reason_in;
use crate::bench::{HELD_OUT_MARK, being_labelled, cut_id};
use crate::cut::Cut;
use crate::matches::shows_hurt;

/// Unlabelled games kept (a game is up to ~60 MB, mostly shop bands); older ones are deleted
/// when a new game starts.
pub const UNLABELLED_KEPT: usize = 20;
/// The file labelling leaves in a game's folder once any of its cuts is labelled.
pub const LABELLED_MARK: &str = ".labelled";
/// The file that keeps a game from being dropped, whatever is in it.
pub const KEEP_MARK: &str = ".keep";

pub(super) const DAY_MS: u64 = 86_400_000;

/// The game's folder name: the day (UTC) of `t_ms` and the game's process id.
pub(super) fn game_name(pid: u32, t_ms: u64) -> String {
    let (y, m, d) = civil_date(t_ms / DAY_MS);
    format!("{y:04}-{m:02}-{d:02}-p{pid}")
}
/// Deletes a kept cut, its JSON first so no reader is left with a JSON and no picture. Says
/// whether it's gone.
pub(super) fn remove_cut(dir: &Path, t: u64) -> bool {
    if fs::remove_file(dir.join(format!("{t}.json"))).is_err() {
        return false;
    }
    let _ = fs::remove_file(dir.join(format!("{t}.png")));
    true
}

/// When the newest player list kept in `dir` that showed a match under way was taken; `None`
/// when none did. A partial list, or one at full HP, says nothing about the match before it.
pub(super) fn last_hurt(dir: &Path) -> Option<u64> {
    let mut times: Vec<u64> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().into_string().ok()?;
            name.strip_suffix(".json")?.parse().ok()
        })
        .collect();
    times.sort_unstable();
    times.into_iter().rev().find(|t| {
        let Ok(text) = fs::read_to_string(dir.join(format!("{t}.json"))) else {
            return false;
        };
        let Ok(json) = serde_json::from_str::<serde_json::Value>(&text) else {
            return false;
        };
        json["reading"]["players"].as_array().is_some_and(|rows| {
            shows_hurt(
                rows.iter()
                    .map(|r| r["hp"].as_u64().and_then(|hp| u32::try_from(hp).ok())),
            )
        })
    })
}

/// Whether a cut's JSON holds a label or a vote, or can't be read (and so might).
pub(super) fn protected(json: &Path) -> bool {
    let Ok(text) = fs::read_to_string(json) else {
        return json.exists();
    };
    serde_json::from_str::<serde_json::Value>(&text).map_or(true, |j| {
        j.get("expect").is_some() || j.get("label").is_some()
    })
}

/// Whether any cut in a game's folder is protected ([`protected`]) or out to be labelled (`asked`);
/// a folder that can't be read counts as one with such a cut.
fn holds_labels(game: &Path, asked: &BTreeSet<String>) -> bool {
    let Ok(regions) = fs::read_dir(game) else {
        return true;
    };
    for region in regions {
        let Ok(region) = region else { return true };
        let path = region.path();
        if !path.is_dir() {
            continue;
        }
        let Ok(files) = fs::read_dir(&path) else {
            return true;
        };
        for file in files {
            let Ok(file) = file else { return true };
            let p = file.path();
            if p.extension().is_some_and(|x| x == "json")
                && (asked.contains(&cut_id(&p)) || protected(&p))
            {
                return true;
            }
        }
    }
    false
}

/// The times and fingerprints of the cuts already in a region's folder, oldest first, each with
/// the reason its board wasn't read if it's in that sample ([`rejected_reason_in`]).
pub(super) fn kept_cuts(dir: &Path) -> Vec<(u64, Vec<u8>, Option<String>)> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut kept: Vec<(u64, Vec<u8>, Option<String>)> = entries
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "png"))
        .filter_map(|p| Cut::load(&p).ok())
        .map(|(cut, json)| (cut.meta.t_ms, cut.fingerprint(), rejected_reason_in(&json)))
        .collect();
    kept.sort_by_key(|(t, _, _)| *t);
    kept
}

/// Moves the cuts taken after `t_ms` from one game's region folders to another's, each PNG and
/// its JSON together. When the old game is marked labelled or a moving cut is protected, the new
/// game is marked first, so a labelled cut is never in an unmarked folder. Every move is
/// checked: a cut that couldn't move stays whole where it was, and the errors are returned.
pub(super) fn move_cuts_after(from: &Path, to: &Path, t_ms: u64) -> Result<(), String> {
    let mut moves: Vec<(PathBuf, PathBuf, u64)> = Vec::new();
    for region in fs::read_dir(from).into_iter().flatten().flatten() {
        let src = region.path();
        if !src.is_dir() {
            continue;
        }
        let mut times: Vec<u64> = fs::read_dir(&src)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|f| {
                let name = f.file_name().into_string().ok()?;
                let stem = name
                    .strip_suffix(".json")
                    .or_else(|| name.strip_suffix(".png"))?;
                stem.parse::<u64>().ok().filter(|&t| t > t_ms)
            })
            .collect();
        times.sort_unstable();
        times.dedup();
        let dest = to.join(region.file_name());
        moves.extend(times.into_iter().map(|t| (src.clone(), dest.clone(), t)));
    }
    if moves.is_empty() {
        return Ok(());
    }
    let labelled = from.join(LABELLED_MARK).exists()
        || moves
            .iter()
            .any(|(src, _, t)| protected(&src.join(format!("{t}.json"))));
    if labelled {
        fs::create_dir_all(to)
            .and_then(|()| fs::write(to.join(LABELLED_MARK), ""))
            .map_err(|e| {
                format!(
                    "couldn't mark {} labelled, so moved nothing: {e}",
                    to.display()
                )
            })?;
    }
    let mut errors = Vec::new();
    for (src, dest, t) in moves {
        if let Err(e) = move_cut(&src, &dest, t) {
            errors.push(format!("{}/{t}: {e}", src.display()));
        }
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "couldn't move {} cuts: {}",
            errors.len(),
            errors.join("; ")
        ))
    }
}

/// Moves one cut's PNG, then its JSON; puts the PNG back if the JSON won't go.
fn move_cut(src: &Path, dest: &Path, t: u64) -> std::io::Result<()> {
    fs::create_dir_all(dest)?;
    let (png, json) = (format!("{t}.png"), format!("{t}.json"));
    let has_png = src.join(&png).exists();
    if has_png {
        fs::rename(src.join(&png), dest.join(&png))?;
    }
    if src.join(&json).exists()
        && let Err(e) = fs::rename(src.join(&json), dest.join(&json))
    {
        if has_png {
            let _ = fs::rename(dest.join(&png), src.join(&png));
        }
        return Err(e);
    }
    Ok(())
}

/// The newest match folder of the game process `base`: `base` itself, or the latest
/// `base-m<unix s>` after it.
pub(super) fn newest_match(root: &Path, base: &str) -> String {
    let prefix = format!("{base}-m");
    fs::read_dir(root)
        .into_iter()
        .flatten()
        .filter_map(|e| e.ok()?.file_name().into_string().ok())
        .filter_map(|n| {
            let s: u64 = n.strip_prefix(&prefix)?.parse().ok()?;
            Some((s, n))
        })
        .max()
        .map_or_else(|| base.to_string(), |(_, n)| n)
}

/// Whether a folder's name is a match folder's: `YYYY-MM-DD-p<pid>`, maybe with `-m<unix s>`.
fn is_match_folder(name: &str) -> bool {
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    let Some((date, rest)) = name.split_at_checked(10) else {
        return false;
    };
    let date_ok = date.split('-').map(str::len).eq([4, 2, 2]) && date.split('-').all(digits);
    let Some(rest) = rest.strip_prefix("-p") else {
        return false;
    };
    let pid_ok = match rest.split_once("-m") {
        Some((pid, m)) => digits(pid) && digits(m),
        None => digits(rest),
    };
    date_ok && pid_ok
}

/// Whether a game's folder is marked as one never to be dropped.
pub(crate) fn is_spared(game: &Path) -> bool {
    let marks = [LABELLED_MARK, HELD_OUT_MARK, KEEP_MARK];
    marks.iter().any(|mark| game.join(mark).exists())
}

/// Deletes the oldest unlabelled games past [`UNLABELLED_KEPT`]: only match folders
/// ([`is_match_folder`]), never `current`, one marked to be kept ([`is_spared`]), or one that holds a label, a
/// vote or a cut out to be labelled. Labelling keeps its job packets beside them, in
/// `.jobs`.
pub(super) fn prune_games(root: &Path, current: &str) {
    let Ok(entries) = fs::read_dir(root) else {
        return;
    };
    let mut games: Vec<(std::time::SystemTime, PathBuf)> = entries
        .filter_map(|e| e.ok())
        .filter(|e| e.path().is_dir())
        .filter(|e| {
            let name = e.file_name();
            let name = name.to_string_lossy();
            name != current && is_match_folder(&name)
        })
        .filter(|e| !is_spared(&e.path()))
        .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path())))
        .collect();
    games.sort();
    let asked = being_labelled(root);
    // Room for `current` among the kept; a game found to hold labels doesn't count.
    let mut unlabelled = games.len() + 1;
    for (_, dir) in games {
        if unlabelled <= UNLABELLED_KEPT {
            break;
        }
        unlabelled -= 1;
        if !holds_labels(&dir, &asked) {
            let _ = fs::remove_dir_all(dir);
        }
    }
}

/// The calendar date of a day counted from 1970-01-01 (Howard Hinnant's `civil_from_days`).
fn civil_date(days: u64) -> (i64, u32, u32) {
    let z = days as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let y = yoe + era * 400 + i64::from(m <= 2);
    (y, m, d)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_a_game_by_its_day_and_process() {
        // 2026-12-22T19:14:46Z
        assert_eq!(game_name(3668, 1_797_966_886_000), "2026-12-22-p3668");
        assert_eq!(game_name(1, 0), "1970-01-01-p1");
        assert_eq!(game_name(1, 951_782_400_000), "2000-02-29-p1");
    }

    #[test]
    fn tells_match_folders_from_others() {
        for name in ["2026-12-22-p3668", "2026-12-22-p3668-m1798045965"] {
            assert!(is_match_folder(name), "{name}");
        }
        for name in [
            ".jobs",
            ".culled",
            "notes",
            "2026-12-22",
            "2026-12-22-p",
            "2026-12-22-px",
            "2026-12-22-p1-m",
            "2026-12-22-p1-x",
            "2026-1-222-p1",
            "abcd-ef-gh-p1",
        ] {
            assert!(!is_match_folder(name), "{name}");
        }
    }
}
