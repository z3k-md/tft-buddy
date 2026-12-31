//! The dataset on disk: `<root>/<game>/<region>/<t_ms>.png` and `.json`, the cut's meta and what its
//! pipeline read.
//!
//! A game is one match: the game process (`YYYY-MM-DD-p<pid>`, the day it was first captured) for its
//! first, and `-m<unix s>` after it for each later one, since TFT plays match after match in one
//! process.
//!
//! Labelling adds votes (`label`) and the true answer (`expect`) to each cut's JSON, and marks the game
//! ([`LABELLED_MARK`]). A cut with either is never dropped, nor one that is out to be labelled
//! ([`being_labelled`]): a game can be labelled while it's still being collected.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use serde::Deserialize;
use serde_json::Value;

use crate::bench::{HELD_OUT_MARK, being_labelled, cut_id, move_cut};
use crate::cut::Cut;
use crate::matches::shows_hurt;
use crate::state::Reading;

/// Unlabelled games kept (a game is up to ~60 MB, mostly shop bands); older ones are deleted
/// when a new game starts.
pub(super) const UNLABELLED_KEPT: usize = 20;
/// The file labelling leaves in a game's folder once any of its cuts is labelled.
pub(super) const LABELLED_MARK: &str = ".labelled";
/// The file that keeps a game from being dropped, whatever is in it.
pub(super) const KEEP_MARK: &str = ".keep";

const DAY_MS: u64 = 86_400_000;

/// The folder the game process `pid` began in, as far as is known at `t_ms`: past midnight, a restarted
/// app finds it under yesterday's date.
pub(super) fn first_match(root: &Path, pid: u32, t_ms: u64) -> String {
    let yesterday = game_name(pid, t_ms.saturating_sub(DAY_MS));
    if root.join(&yesterday).is_dir() {
        return yesterday;
    }
    game_name(pid, t_ms)
}

/// A process's first folder: the day (UTC) of `t_ms` and its id.
fn game_name(pid: u32, t_ms: u64) -> String {
    let (y, m, d) = civil_date(t_ms / DAY_MS);
    format!("{y:04}-{m:02}-{d:02}-p{pid}")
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

/// Saves a cut in a folder, made if need be, with `extra` in its JSON. Says whether it could.
pub(super) fn save_cut(cut: &Cut, dir: &Path, extra: Value) -> bool {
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
pub(super) fn reading_in(json: &Value) -> Option<Reading> {
    Reading::deserialize(&json["reading"]).ok()
}

/// When the cuts in a region's folder were captured, oldest first.
fn times_in(dir: &Path) -> Vec<u64> {
    let files = fs::read_dir(dir).into_iter().flatten().flatten();
    let time = |name: &str| name.strip_suffix(".json")?.parse().ok();
    let mut times: Vec<u64> = files
        .filter_map(|file| time(file.file_name().to_str()?))
        .collect();
    times.sort_unstable();
    times
}

/// When the newest player list kept in `dir` that showed a match under way was taken; `None`
/// when none did. A partial list, or one at full HP, says nothing about the match before it.
pub(super) fn last_hurt(dir: &Path) -> Option<u64> {
    let hurt = |t_ms: &u64| {
        let text = fs::read_to_string(dir.join(format!("{t_ms}.json"))).ok()?;
        match reading_in(&serde_json::from_str(&text).ok()?)? {
            Reading::Players { players } => Some(shows_hurt(players?.iter().map(|p| p.hp))),
            _ => None,
        }
    };
    let mut newest_first = times_in(dir).into_iter().rev();
    newest_first.find(|t_ms| hurt(t_ms) == Some(true))
}

/// Deletes the cuts captured at `times` from a region's folder, but for the protected. Gives those that
/// are gone.
pub(super) fn drop_cuts(root: &Path, dir: &Path, times: Vec<u64>) -> Vec<u64> {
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

/// Whether a cut, by its JSON, is out to be labelled (`asked`), or [`holds_label`].
fn protected(json: &Path, asked: &BTreeSet<String>) -> bool {
    asked.contains(&cut_id(json)) || holds_label(json)
}

/// Whether a cut's JSON holds a label or a vote, or can't be read (and so might).
fn holds_label(json: &Path) -> bool {
    let Ok(text) = fs::read_to_string(json) else {
        return json.exists();
    };
    serde_json::from_str::<Value>(&text).map_or(true, |j| {
        j.get("expect").is_some() || j.get("label").is_some()
    })
}

/// Whether any cut in a game's folder is [`protected`]; a folder that can't be read counts as one with such a cut.
fn holds_protected(game: &Path, asked: &BTreeSet<String>) -> bool {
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
            if p.extension().is_some_and(|x| x == "json") && protected(&p, asked) {
                return true;
            }
        }
    }
    false
}

/// Moves the cuts taken after `since_ms` from one game's region folders to another's. When the old
/// game is marked labelled or a moving cut holds a label, the new game is marked first, so a labelled
/// cut is never in an unmarked folder. A cut that couldn't move stays whole where it was, and the
/// errors are returned.
pub(super) fn move_cuts_after(from: &Path, to: &Path, since_ms: u64) -> Result<(), String> {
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

/// Whether a game's folder is marked never to be dropped.
pub(crate) fn is_spared(game: &Path) -> bool {
    let marks = [LABELLED_MARK, HELD_OUT_MARK, KEEP_MARK];
    marks.iter().any(|mark| game.join(mark).exists())
}

/// Deletes the oldest unlabelled games past [`UNLABELLED_KEPT`]: only match folders, never `current`,
/// one that [`is_spared`], or one with a protected cut.
pub(super) fn prune_games(root: &Path, current: &str) {
    let Ok(entries) = fs::read_dir(root) else {
        return;
    };
    let mut games: Vec<(SystemTime, PathBuf)> = entries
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
        if !holds_protected(&dir, &asked) {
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
