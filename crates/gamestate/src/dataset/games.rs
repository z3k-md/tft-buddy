//! The games' folders. A game is one match: the game process (`YYYY-MM-DD-p<pid>`, the day it was first
//! captured) for its first, and `-m<unix s>` after it for each later one, since TFT plays match after
//! match in one process.

use std::fs;
use std::path::{Path, PathBuf};

use super::cuts::{reading_in, times_in};
use super::labels::{being_labelled, holds_protected, is_spared};
use crate::matches::shows_hurt;
use crate::state::Reading;

/// Unlabelled games kept (a game is up to ~60 MB, mostly shop bands); older ones are deleted
/// when a new game starts.
pub(crate) const UNLABELLED_KEPT: usize = 20;

const DAY_MS: u64 = 86_400_000;

/// The folder the game process `pid` began in, as far as is known at `t_ms`: past midnight, a restarted
/// app finds it under yesterday's date.
pub fn first_match(root: &Path, pid: u32, t_ms: u64) -> String {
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
pub fn newest_match(root: &Path, base: &str) -> String {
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

/// When the newest player list kept in `dir` that showed a match under way was taken; `None`
/// when none did. A partial list, or one at full HP, says nothing about the match before it.
pub fn last_hurt(dir: &Path) -> Option<u64> {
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

/// The folder of the match that was seen to have begun at `at_ms`, in the process of `first`.
pub fn later_match(first: &str, at_ms: u64) -> String {
    format!("{first}-m{}", at_ms / 1000)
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

/// When the newest cut in a game's folder was captured; `None` when it has none. The folder's own
/// time says nothing: it changes when its bursts are dropped or a mark is put in it.
fn newest_cut(game: &Path) -> Option<u64> {
    let regions = fs::read_dir(game).into_iter().flatten().flatten();
    regions.filter_map(|r| times_in(&r.path()).pop()).max()
}

/// Deletes the oldest unlabelled games past [`UNLABELLED_KEPT`], by their newest cuts: only match
/// folders, never `current`, one that [`is_spared`], or one with a protected cut.
pub fn prune_games(root: &Path, current: &str) {
    let Ok(entries) = fs::read_dir(root) else {
        return;
    };
    let mut games: Vec<(Option<u64>, PathBuf)> = entries
        .filter_map(|e| e.ok())
        .filter(|e| e.path().is_dir())
        .filter(|e| {
            let name = e.file_name();
            let name = name.to_string_lossy();
            name != current && is_match_folder(&name)
        })
        .map(|e| e.path())
        .filter(|game| !is_spared(game))
        .map(|game| (newest_cut(&game), game))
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
    use super::super::{Burst, MATCHES_KEPT, Why, prune_bursts};
    use super::*;
    use crate::testing::TempDir;

    #[test]
    fn the_matches_longest_over_go_first_whatever_was_last_done_in_their_folders() {
        let root = TempDir::new();
        let game = |i: usize| root.join(format!("2026-12-{:02}-p7", i + 1));
        let games = UNLABELLED_KEPT + 1;
        // The newest is written first, as one is that was brought in before the rest.
        for i in (0..games).rev() {
            let t_ms = i as u64 * DAY_MS;
            fs::create_dir_all(game(i).join("gold")).unwrap();
            fs::write(game(i).join(format!("gold/{t_ms}.json")), "{}").unwrap();
            // Only some have bursts: the oldest lose theirs, which changes their folders.
            if i < MATCHES_KEPT + 2 {
                let burst = Burst {
                    t_ms,
                    why: Why::Held,
                };
                fs::create_dir_all(burst.folder(&game(i))).unwrap();
            }
        }
        prune_bursts(&root);
        prune_games(&root, "2026-12-31-p8");
        let gone: Vec<usize> = (0..games).filter(|i| !game(*i).exists()).collect();
        assert_eq!(gone, [0, 1]);
    }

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
