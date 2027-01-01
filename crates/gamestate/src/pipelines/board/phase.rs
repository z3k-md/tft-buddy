//! Whether a cut shows the planning board, the only one that's read, and what takes more than the cut
//! to tell: the kind of round on ([`Rounds`]) and what a fight leaves behind ([`Fight`]).

use serde::{Deserialize, Serialize};

use crate::state::{BoardRead, Reading, RoundSeen, Stage};

/// What a cut of the board shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Shown {
    Planning(BoardRead),
    /// Each as the [`Phase`] of its name.
    Held,
    Unsure,
    Not(NotPlanning),
}

impl Shown {
    pub fn phase(&self) -> Phase {
        match *self {
            Shown::Planning(_) => Phase::Planning,
            Shown::Held => Phase::Held,
            Shown::Unsure => Phase::Unsure,
            Shown::Not(why) => Phase::Not(why),
        }
    }

    pub fn board(self) -> Option<BoardRead> {
        match self {
            Shown::Planning(board) => Some(board),
            _ => None,
        }
    }

    /// As it's saved, in the kind of round it was read in.
    pub fn reading(self, round: RoundKind) -> Reading {
        Reading::Board {
            phase: self.phase(),
            board: self.board(),
            round,
        }
    }
}

/// What the board pipeline made of a cut, without the board.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    /// The planning board, read.
    Planning,
    /// The planning board by the cut alone, held back after a fight until the fallen are back.
    Held,
    /// Not the planning board, for this reason.
    Not(NotPlanning),
    /// The planning board only if the round is fought against monsters, and the round isn't
    /// known: neither read nor dropped.
    Unsure,
}

/// Why a cut doesn't show the planning board. Where several hold, the first here does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NotPlanning {
    /// A loading or transition screen dims the arena, sometimes with bars still drawn at full
    /// brightness.
    Dark,
    /// A unit has crossed the middle.
    Fighting,
    /// No unit of the player's in sight: another board, a carousel, or an empty one.
    NoUnits,
    /// A fielded unit stands off its hex: a survivor, where the fight left it.
    OffHex,
    /// A fielded unit has lost health: a fight before anyone has crossed the middle, or its
    /// survivors still on their hexes.
    Hurt,
    /// Champions stand on the bench with no bar over any: a fight hides the bench's bars.
    BenchHidden,
    /// Another player's units in a round fought against a player: they come only with the fight.
    PvpFight,
}

impl Phase {
    /// The phase as one word, for the dataset's sample of boards not read: as it's saved.
    pub fn name(self) -> &'static str {
        match self {
            Phase::Planning => "planning",
            Phase::Held => "held",
            Phase::Unsure => "unsure",
            Phase::Not(NotPlanning::Dark) => "dark",
            Phase::Not(NotPlanning::Fighting) => "fighting",
            Phase::Not(NotPlanning::NoUnits) => "no_units",
            Phase::Not(NotPlanning::OffHex) => "off_hex",
            Phase::Not(NotPlanning::Hurt) => "hurt",
            Phase::Not(NotPlanning::BenchHidden) => "bench_hidden",
            Phase::Not(NotPlanning::PvpFight) => "pvp_fight",
        }
    }

    /// Whether a fight is on. Units off their hexes don't say so: one may be on its way anywhere.
    pub fn is_fight(self) -> bool {
        use NotPlanning::{BenchHidden, Fighting, Hurt, PvpFight};
        matches!(self, Phase::Not(Fighting | Hurt | BenchHidden | PvpFight))
    }
}

/// Whether the round on is fought against monsters or another player, as far as the board knows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RoundKind {
    /// Stage 1 and each stage's seventh round: monsters, which stand on the far half through
    /// planning.
    Pve,
    Pvp,
    /// No fresh round to go by.
    Unknown,
}

impl RoundKind {
    pub fn of(stage: Stage) -> Self {
        if stage.stage <= 1 || stage.round == Stage::LAST_ROUND {
            Self::Pve
        } else {
            Self::Pvp
        }
    }
}

/// How far apart a board cut and the stage lane's newest cut may be captured for the round it
/// saw to count for the board: the lane takes every frame it isn't busy with, so it is never far
/// behind while it can read the round.
pub const ROUND_FRESH_MS: u64 = 5_000;

/// How long after the player's units are first seen in a match stage 1 may still be on: its
/// rounds take under four minutes. Past it, no round read means none known, so a stage lane that
/// can't read the round bar at all doesn't pass a match's fights off as stage 1's monsters.
const STAGE_1_MS: u64 = 360_000;

/// The rounds of the match being played, as the stage lane has read them.
#[derive(Default)]
pub struct Rounds {
    last: Option<RoundSeen>,
    past_stage_1: bool,
    /// When the player's units were first in sight, Unix ms.
    units_since: Option<u64>,
}

impl Rounds {
    pub fn see(&mut self, last: Option<RoundSeen>) {
        self.last = last;
        let stage = last.and_then(|seen| seen.stage);
        self.past_stage_1 |= stage.is_some_and(|s| s.stage > 1);
    }

    pub fn units_in_sight(&mut self, t_ms: u64) {
        self.units_since.get_or_insert(t_ms);
    }

    /// The kind of round on at `t_ms`. The lane reading none (the bar covered, or the match's opening
    /// before it shows) means stage 1 while that may still be on.
    pub fn kind_at(&self, t_ms: u64) -> RoundKind {
        let fresh = |seen: &RoundSeen| seen.t_ms.abs_diff(t_ms) <= ROUND_FRESH_MS;
        let young = |since| t_ms.saturating_sub(since) <= STAGE_1_MS;
        match self.last.filter(fresh).map(|seen| seen.stage) {
            Some(Some(stage)) => RoundKind::of(stage),
            Some(None) if !self.past_stage_1 && self.units_since.is_none_or(young) => {
                RoundKind::Pve
            }
            _ => RoundKind::Unknown,
        }
    }
}

/// How long after a fight was last seen the board can be read again whatever stands on it: the
/// fallen are back sooner, unless units were sold during it or a drag passed for one.
const FIGHT_HOLD_MS: u64 = 10_000;

/// The last fight and the board that went into it. Its survivors can stand unhurt on their hexes
/// once it's over, but fields can't change during a fight, so the next round's board has at least
/// as many units as the last one.
#[derive(Default)]
pub struct Fight {
    /// How many units stood on the last board read.
    fielded: usize,
    /// When a fight that no board was read after was last seen, Unix ms.
    seen_ms: Option<u64>,
}

impl Fight {
    pub fn seen(&mut self, t_ms: u64) {
        self.seen_ms = Some(t_ms);
    }

    /// Whether a board with so many units on it may be what the fight left.
    pub fn may_have_left(&self, fielded: usize, t_ms: u64) -> bool {
        let lately = |seen| t_ms.saturating_sub(seen) < FIGHT_HOLD_MS;
        fielded < self.fielded && self.seen_ms.is_some_and(lately)
    }

    /// A board with so many units on it was read.
    pub fn board_read(&mut self, fielded: usize, covered: bool) {
        self.seen_ms = None;
        // Units under a panel are still there to come back after the fight, and so are units all
        // gone at once: they leave for a fight a moment before it shows.
        if fielded > self.fielded || (!covered && fielded > 0) {
            self.fielded = fielded;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_round_counts_only_while_fresh_and_stage_1_shows_none() {
        use RoundKind::*;
        let t = 100_000;
        let kind = |stage: Option<(u8, u8)>, t_ms: u64, past_stage_1: bool| {
            let stage = stage.map(|(stage, round)| Stage { stage, round });
            let rounds = Rounds {
                last: Some(RoundSeen { stage, t_ms }),
                past_stage_1,
                units_since: None,
            };
            rounds.kind_at(t)
        };
        assert_eq!(kind(Some((3, 2)), t - 1_000, true), Pvp);
        assert_eq!(kind(Some((3, 7)), t + 1_000, true), Pve);
        assert_eq!(kind(Some((1, 3)), t, true), Pve);
        let stale = t - ROUND_FRESH_MS - 1;
        assert_eq!(kind(Some((3, 7)), stale, false), Unknown);
        assert_eq!(Rounds::default().kind_at(t), Unknown);
        assert_eq!(kind(None, t, false), Pve);
        assert_eq!(kind(None, t, true), Unknown);
        assert_eq!(kind(None, stale, false), Unknown);
    }
}
