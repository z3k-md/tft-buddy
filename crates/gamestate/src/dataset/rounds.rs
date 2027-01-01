//! The kind of round on at a moment of a collected match, as far as its stage cuts tell: for a board cut
//! kept before they saved it, and for the time between two cuts when a match is replayed.

use std::iter::successors;
use std::path::Path;

use serde_json::Value;

use super::cuts::cut_id;
use super::spacing::gap_for;
use crate::pipelines::board::{ROUND_FRESH_MS, RoundKind};
use crate::state::{RoundSeen, Stage};

/// The round a stage cut shows, as labelled or else read, and when it was captured; `None` for a cut of
/// anything else.
pub fn stage_in(png: &Path) -> Option<RoundSeen> {
    let t_ms = cut_id(png).strip_prefix("stage/")?.parse().ok()?;
    let json = std::fs::read_to_string(png.with_extension("json")).ok()?;
    let json: Value = serde_json::from_str(&json).ok()?;
    let value = json.get("expect").unwrap_or(&json["values"]);
    let stage = serde_json::from_value(value["stage"].clone());
    Some(RoundSeen {
        stage: stage.ok().flatten(),
        t_ms,
    })
}

/// The kind of round on at `t_ms` in a match, by its stage cuts ([`stage_in`]). A round seen within
/// [`ROUND_FRESH_MS`] counts, as live. Between two seen further off it's their kind if every round
/// from one to the other is of that kind. It's the earlier one's if the later comes next after it
/// and the earlier [`was_on`]. Before the first round seen it's stage 1 when that round is 2-1 and at least
/// [`STAGE_1_BEFORE_MS`] after the cut. Anything else is unknown.
pub fn round_at(stages: &[RoundSeen], t_ms: u64) -> RoundKind {
    let read = |seen: &RoundSeen| Some((seen.t_ms, seen.stage?));
    let mut known: Vec<(u64, Stage)> = stages.iter().filter_map(read).collect();
    known.sort_by_key(|&(t, _)| t);
    if let Some(&(_, s)) = known
        .iter()
        .filter(|(t, _)| t.abs_diff(t_ms) <= ROUND_FRESH_MS)
        .min_by_key(|(t, _)| t.abs_diff(t_ms))
    {
        return RoundKind::of(s);
    }
    let before = known.iter().rev().find(|(t, _)| *t <= t_ms);
    let after = known.iter().find(|(t, _)| *t > t_ms);
    match (before, after) {
        (Some(&(from, a)), Some(&(_, b))) => match rounds_kind(a, b) {
            RoundKind::Unknown if b == a.next() && was_on(stages, from, t_ms) => RoundKind::of(a),
            kind => kind,
        },
        (None, Some(&(t, b))) if (b.stage, b.round) == (2, 1) && t - t_ms >= STAGE_1_BEFORE_MS => {
            RoundKind::Pve
        }
        _ => RoundKind::Unknown,
    }
}

/// How long before the first 2-1 seen a cut must be to count as stage 1's: longer than the
/// collector's least gap between two stage cuts and 2-1's planning together.
const STAGE_1_BEFORE_MS: u64 = 30_000;

/// Whether the round seen at `from` was still on at `t_ms`, before another was seen: no stage cut was
/// kept between, not even one that couldn't be read, nor for so long after `from` that the collector
/// would have kept one had the round changed sooner.
fn was_on(stages: &[RoundSeen], from: u64, t_ms: u64) -> bool {
    let mut times: Vec<u64> = stages.iter().map(|seen| seen.t_ms).collect();
    times.sort_unstable();
    let next = times.iter().find(|t| **t > from);
    next.is_some_and(|next| t_ms < *next && next - from > gap_for(&times) + READ_WITHIN_MS)
}

/// The longest the collector's gap may be over before the stage lane reads a new round.
const READ_WITHIN_MS: u64 = 2_500;

/// The kind of every round from `a` to `b`, when they share one.
fn rounds_kind(a: Stage, b: Stage) -> RoundKind {
    let kind = RoundKind::of(a);
    let mut alike = successors(Some(a), |round| Some(round.next()))
        .take_while(|round| RoundKind::of(*round) == kind);
    if alike.any(|round| round == b) {
        kind
    } else {
        RoundKind::Unknown
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_board_cut_takes_its_round_from_the_stage_cuts_around_it() {
        use RoundKind::*;
        let seen = |t_ms, stage, round| RoundSeen {
            stage: Some(Stage { stage, round }),
            t_ms,
        };
        let stages = [
            RoundSeen {
                stage: None,
                t_ms: 10_000,
            },
            seen(100_000, 2, 1),
            seen(200_000, 2, 2),
            seen(300_000, 2, 3),
            seen(400_000, 2, 6),
            seen(500_000, 3, 1),
        ];
        // Seen within a few seconds, either side.
        assert_eq!(round_at(&stages, 203_000), Pvp);
        assert_eq!(round_at(&stages, 397_000), Pvp);
        // Between 2-2 and 2-3, all PvP; between 2-6 and 3-1, 2-7 is PvE.
        assert_eq!(round_at(&stages, 250_000), Pvp);
        assert_eq!(round_at(&stages, 450_000), Unknown);
        // 2-7 is still on when 3-1 is kept long after it, but not if it may have begun unseen.
        let next = |t| [seen(100_000, 2, 7), seen(t, 3, 1)];
        assert_eq!(round_at(&next(150_000), 130_000), Pve);
        assert_eq!(round_at(&next(126_000), 115_000), Unknown);
        // A cut between them that couldn't be read may be of either round.
        let unread = RoundSeen {
            stage: None,
            t_ms: 130_000,
        };
        let between = [seen(100_000, 5, 6), unread, seen(170_000, 5, 7)];
        assert_eq!(round_at(&between, 120_000), Pvp);
        assert_eq!(round_at(&between, 150_000), Unknown);
        // Once thinned out, the cuts were kept further apart.
        let mut thinned: Vec<RoundSeen> = (0..40).map(|i| seen(i * 50_000, 2, 7)).collect();
        thinned.push(seen(40 * 50_000, 3, 1));
        assert_eq!(round_at(&thinned, 39 * 50_000 + 20_000), Unknown);
        // Well before the first 2-1: stage 1. Just before it, or after the last round seen,
        // unknown.
        assert_eq!(round_at(&stages, 40_000), Pve);
        assert_eq!(round_at(&stages, 80_000), Unknown);
        assert_eq!(round_at(&stages, 600_000), Unknown);
        assert_eq!(round_at(&[], 1), Unknown);
    }
}
