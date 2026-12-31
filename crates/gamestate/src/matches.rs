//! Where one match ends and the next begins, read off the player list.
//!
//! TFT plays match after match in one game process, so a new match isn't a new window: it shows
//! in the player list, every row back at full HP after rows had lost some. [`MatchWatch`] is that
//! rule alone, with no files or threads, fed each player-list reading in turn; the hub acts on what
//! it says ([`crate::Hub`]) and the collector moves the dataset along ([`crate::collector`]).
//!
//! The rule: a match is under way once one read shows [`HURT_ROWS`] rows below full HP (fewer is
//! a misread). After that, [`FRESH_READS`] reads in a row with [`FRESH_ROWS`] rows at full HP and
//! none below it start a new match; a read with the list off screen breaks the run.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::state::Player;

/// Rows below full HP in one read that show the match is under way: more than a misread.
pub const HURT_ROWS: usize = 3;
/// Rows that must all show full HP, in [`FRESH_READS`] reads running, to start a new match.
pub const FRESH_ROWS: usize = 7;
pub const FRESH_READS: u32 = 2;
const FULL_HP: u32 = 100;

/// Watches the player list for the start of a new match.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct MatchWatch {
    /// When the list last showed the match under way, Unix ms.
    hurt_ms: Option<u64>,
    /// Reads in a row with every row at full HP.
    fresh: u32,
}

/// A new match began: what was captured after `since_ms` is the new match's.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct NewMatch {
    /// The last time the old match was seen under way, Unix ms.
    pub since_ms: u64,
    /// The read that settled it, Unix ms.
    pub at_ms: u64,
}

/// One stretch of readings that belong together: the hub starts a new one, and forgets every
/// reading and every pipeline's memory, at each capture restart and each new match. A reading
/// is only ever applied, and a cut only ever kept, in the epoch it was captured in.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, TS)]
pub struct Epoch {
    /// Counts up from 0 with each new epoch: what tells a consumer the state started over.
    pub generation: u64,
    pub cause: Cause,
}

/// Why an epoch began.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, TS)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Cause {
    /// The hub started and has seen no game yet.
    #[default]
    Start,
    /// The capture (re)started: a new game window, or the same one after a gap.
    Restart,
    /// A new match began in the same game process.
    NewMatch(NewMatch),
}

impl MatchWatch {
    /// A watch that knows the match was last seen under way at `hurt_ms`, if ever: what a restart
    /// picks up from the dataset or from the run before it.
    pub fn resume(hurt_ms: Option<u64>) -> Self {
        Self { hurt_ms, fresh: 0 }
    }

    /// When the match was last seen under way.
    pub fn hurt_ms(&self) -> Option<u64> {
        self.hurt_ms
    }

    /// Takes in one player-list reading at `t_ms` (`None`: the list wasn't on screen), and says
    /// whether it settled a new match. After one, the watch starts over on the new match.
    pub fn observe(&mut self, rows: Option<&[Player]>, t_ms: u64) -> Option<NewMatch> {
        let Some(rows) = rows else {
            self.fresh = 0;
            return None;
        };
        let (full, lost) = hp_rows(rows.iter().map(|r| r.hp));
        if lost >= HURT_ROWS {
            self.hurt_ms = Some(t_ms);
        }
        self.fresh = if lost == 0 && full >= FRESH_ROWS {
            self.fresh + 1
        } else {
            0
        };
        let since_ms = self.hurt_ms?;
        if self.fresh < FRESH_READS {
            return None;
        }
        *self = Self::default();
        Some(NewMatch {
            since_ms,
            at_ms: t_ms,
        })
    }
}

/// Of a player list's rows' HP: how many are full, and how many have lost some.
pub fn hp_rows(hps: impl Iterator<Item = Option<u32>>) -> (usize, usize) {
    hps.fold((0, 0), |(full, lost), hp| match hp {
        Some(FULL_HP) => (full + 1, lost),
        Some(hp) if hp < FULL_HP => (full, lost + 1),
        _ => (full, lost),
    })
}

/// Whether rows with these HPs show a match under way.
pub fn shows_hurt(hps: impl Iterator<Item = Option<u32>>) -> bool {
    hp_rows(hps).1 >= HURT_ROWS
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows(hps: &[Option<u32>]) -> Vec<Player> {
        hps.iter()
            .enumerate()
            .map(|(slot, &hp)| Player {
                slot,
                name: None,
                hp,
                you: false,
                id: None,
            })
            .collect()
    }

    const FRESH: [Option<u32>; 8] = [Some(100); 8];
    const HURT: [Option<u32>; 8] = [
        Some(90),
        Some(80),
        Some(70),
        Some(60),
        Some(100),
        Some(100),
        Some(100),
        Some(100),
    ];

    #[test]
    fn a_new_match_needs_a_match_under_way_then_two_fresh_reads() {
        let mut w = MatchWatch::default();
        // A first match starts at full HP: nothing to split from.
        assert_eq!(w.observe(Some(&rows(&FRESH)), 1_000), None);
        assert_eq!(w.observe(Some(&rows(&FRESH)), 2_000), None);
        // One misread row isn't a match under way.
        let one = [
            Some(100),
            Some(10),
            Some(100),
            Some(100),
            Some(100),
            Some(100),
            Some(100),
            Some(100),
        ];
        assert_eq!(w.observe(Some(&rows(&one)), 3_000), None);
        assert_eq!(w.observe(Some(&rows(&FRESH)), 4_000), None);
        assert_eq!(w.observe(Some(&rows(&FRESH)), 5_000), None);
        assert_eq!(w.observe(Some(&rows(&HURT)), 6_000), None);
        assert_eq!(w.observe(Some(&rows(&FRESH)), 7_000), None);
        assert_eq!(
            w.observe(Some(&rows(&FRESH)), 8_000),
            Some(NewMatch {
                since_ms: 6_000,
                at_ms: 8_000
            })
        );
        // The watch starts over on the new match.
        assert_eq!(w, MatchWatch::default());
    }

    #[test]
    fn a_missing_or_partial_list_breaks_the_fresh_run() {
        let mut w = MatchWatch::resume(Some(1_000));
        assert_eq!(w.observe(Some(&rows(&FRESH)), 2_000), None);
        assert_eq!(w.observe(None, 3_000), None);
        assert_eq!(w.observe(Some(&rows(&FRESH)), 4_000), None);
        // Six rows read at full HP, two unread: not enough to call it fresh.
        let partial = [
            Some(100),
            Some(100),
            Some(100),
            Some(100),
            Some(100),
            Some(100),
            None,
            None,
        ];
        assert_eq!(w.observe(Some(&rows(&partial)), 5_000), None);
        assert_eq!(w.observe(Some(&rows(&FRESH)), 6_000), None);
        assert!(w.observe(Some(&rows(&FRESH)), 7_000).is_some());
    }

    #[test]
    fn a_resumed_watch_knows_the_hurt_and_wants_a_whole_fresh_run() {
        let mut w = MatchWatch::resume(Some(1_000));
        assert_eq!(w.observe(Some(&rows(&FRESH)), 3_000), None);
        assert_eq!(
            w.observe(Some(&rows(&FRESH)), 4_000).map(|m| m.since_ms),
            Some(1_000)
        );
    }
}
