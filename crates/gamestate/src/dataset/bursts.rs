//! The bursts of a match, `<root>/<game>/.bursts/<t_ms>-<why>/board/<t_ms>.png` and `.json`: what
//! goes through a match's cuts skips them, as the folder's name starts with a dot.

use std::fs;
use std::path::{Path, PathBuf};

use super::labels::is_spared;

/// The folder in a match's that holds its bursts.
const FOLDER: &str = ".bursts";
/// The matches that keep theirs.
pub const MATCHES_KEPT: usize = 8;

/// When the moment came that a burst is kept for, Unix ms, and what it was.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Burst {
    pub t_ms: u64,
    pub why: Why,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Why {
    /// A unit was picked up, moved or put down.
    Held,
    /// A unit that stands still got another name.
    Renamed,
    /// A unit that stands still lost its name.
    Lost,
    /// The board came back after a fight.
    Back,
}

impl Why {
    const ALL: [Why; 4] = [Why::Held, Why::Renamed, Why::Lost, Why::Back];

    pub fn name(self) -> &'static str {
        match self {
            Why::Held => "held",
            Why::Renamed => "renamed",
            Why::Lost => "lost",
            Why::Back => "back",
        }
    }

    /// The most bursts of it a match keeps.
    pub fn most(self) -> usize {
        match self {
            Why::Held => 3,
            Why::Renamed | Why::Lost | Why::Back => 2,
        }
    }
}

impl Burst {
    /// Its folder in that of the match.
    pub fn folder(self, game: &Path) -> PathBuf {
        let name = format!("{}-{}", self.t_ms, self.why.name());
        game.join(FOLDER).join(name)
    }

    fn named(folder: &str) -> Option<Self> {
        let (t_ms, why) = folder.split_once('-')?;
        Some(Self {
            t_ms: t_ms.parse().ok()?,
            why: Why::ALL.into_iter().find(|w| w.name() == why)?,
        })
    }
}

/// The bursts of the match in the folder `game`, oldest first. The folder of each is a recording.
pub fn bursts_in(game: &Path) -> Vec<Burst> {
    let folders = fs::read_dir(game.join(FOLDER)).into_iter().flatten();
    let named = |e: fs::DirEntry| Burst::named(e.file_name().to_str()?);
    let mut bursts: Vec<Burst> = folders.flatten().filter_map(named).collect();
    bursts.sort();
    bursts
}

/// Deletes the bursts of all but the newest [`MATCHES_KEPT`] matches that have any. A match that is
/// to be kept ([`is_spared`]) keeps its own, and isn't counted.
pub fn prune_bursts(root: &Path) {
    let games = fs::read_dir(root).into_iter().flatten().flatten();
    let mut games: Vec<(Burst, PathBuf)> = games
        .map(|e| e.path())
        .filter(|game| !is_spared(game))
        .filter_map(|game| Some((*bursts_in(&game).last()?, game)))
        .collect();
    games.sort();
    let old = games.len().saturating_sub(MATCHES_KEPT);
    for (_, game) in &games[..old] {
        let _ = fs::remove_dir_all(game.join(FOLDER));
    }
}

/// Moves the bursts taken after `t_ms` from one match's folder to another's.
pub fn move_bursts_after(from: &Path, to: &Path, t_ms: u64) -> std::io::Result<()> {
    for burst in bursts_in(from).into_iter().filter(|b| b.t_ms > t_ms) {
        fs::create_dir_all(to.join(FOLDER))?;
        fs::rename(burst.folder(from), burst.folder(to))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::super::labels::KEEP_MARK;
    use super::*;

    #[test]
    fn only_the_newest_matches_and_the_marked_keep_theirs() {
        let root = std::env::temp_dir().join(format!("buddy-bursts-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let game = |i: usize| root.join(format!("2026-12-01-p{i:02}"));
        for i in 0..MATCHES_KEPT + 3 {
            fs::create_dir_all(game(i).join(FOLDER).join(format!("{i}00-held"))).unwrap();
        }
        fs::write(game(0).join(KEEP_MARK), "").unwrap();
        fs::create_dir_all(root.join("notes")).unwrap();
        prune_bursts(&root);
        let has = |i: usize| !bursts_in(&game(i)).is_empty();
        assert!(has(0) && !has(1) && !has(2) && game(1).exists());
        assert!((3..MATCHES_KEPT + 3).all(has));
        let _ = fs::remove_dir_all(&root);
    }
}
