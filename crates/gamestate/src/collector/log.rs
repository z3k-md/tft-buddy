//! What a region has kept of the current match, and which of its cuts are new enough to keep.

use std::collections::BTreeSet;
use std::path::Path;

use super::folders::{kept_cuts, protected, remove_cut};
use crate::bench::cut_id;
use crate::cut::difference;
use crate::state::Reading;

/// The least time between two kept cuts of a region at the start of a game.
pub const MIN_GAP_MS: u64 = 25_000;
/// The most cuts a region keeps from one game; reaching it thins them out.
pub const PER_GAME: usize = 80;
/// A cut no cell of which is this far from one already kept is the same picture.
pub const DUPLICATE_BELOW: u8 = 12;

/// The most board cuts not read as a planning board kept from one game for each reason, and in
/// all.
pub const REJECTED_PER_REASON: usize = 2;
pub const REJECTED_PER_GAME: usize = 8;
/// The least time between two kept board cuts not read as a planning board.
pub const REJECTED_GAP_MS: u64 = 60_000;

/// Which sample a cut would go in, by what its pipeline read: a board cut not read as a planning
/// board goes in the sample of those, under the reason; every other cut in its region's.
pub(super) fn rejected_reason(reading: &Reading) -> Option<&'static str> {
    match reading {
        Reading::Board {
            board: None, phase, ..
        } => Some(phase.name()),
        _ => None,
    }
}

/// The reason a kept cut's JSON says its board wasn't read, if it's in that sample.
pub(super) fn rejected_reason_in(json: &serde_json::Value) -> Option<String> {
    let reading = &json["reading"];
    if reading["region"] != "board" || !reading["board"].is_null() {
        return None;
    }
    let phase = &reading["phase"];
    let name = phase.as_str().or_else(|| phase["not"].as_str())?;
    Some(name.to_string())
}

/// What one region has kept of the current match.
pub(super) struct RegionLog {
    /// The kept cuts' times and fingerprints, oldest first.
    pub kept: Vec<(u64, Vec<u8>)>,
    /// The kept board cuts not read as a planning board, and why, oldest first: apart from
    /// `kept`, never thinned.
    pub rejected: Vec<(u64, Vec<u8>, String)>,
    /// The least time between kept cuts now: [`MIN_GAP_MS`], doubled at each thinning.
    gap: u64,
}

impl Default for RegionLog {
    fn default() -> Self {
        Self {
            kept: Vec::new(),
            rejected: Vec::new(),
            gap: MIN_GAP_MS,
        }
    }
}

impl RegionLog {
    /// What a region's folder already holds.
    pub fn load(dir: &Path) -> Self {
        let (mut kept, mut rejected) = (Vec::new(), Vec::new());
        for (t, print, why) in kept_cuts(dir) {
            match why {
                Some(why) => rejected.push((t, print, why)),
                None => kept.push((t, print)),
            }
        }
        let gap = gap_for(&kept);
        Self {
            kept,
            rejected,
            gap,
        }
    }

    /// Whether a board cut at `t` that looks like `print`, not read as a planning board for
    /// `why`, is wanted in the sample of those: its reason and the sample have room, it isn't
    /// too soon after the last, and it looks like no cut kept.
    pub fn wants_rejected(&self, t: u64, print: &[u8], why: &str) -> bool {
        let of_reason = self.rejected.iter().filter(|(_, _, w)| w == why).count();
        let too_soon = self
            .rejected
            .last()
            .is_some_and(|(last, _, _)| t < last + REJECTED_GAP_MS);
        let seen = self
            .kept
            .iter()
            .map(|(_, p)| p)
            .chain(self.rejected.iter().map(|(_, p, _)| p))
            .any(|p| looks_like(p, print));
        of_reason < REJECTED_PER_REASON
            && self.rejected.len() < REJECTED_PER_GAME
            && !too_soon
            && !seen
    }

    /// Whether a cut at `t` that looks like `print` is new enough to keep.
    pub fn wants(&self, t: u64, print: &[u8]) -> bool {
        let too_soon = self
            .kept
            .last()
            .is_some_and(|(last, _)| t < last + self.gap);
        let seen = self.kept.iter().any(|(_, p)| looks_like(p, print));
        !too_soon && !seen
    }

    /// Drops every other kept cut, from its folder too, and doubles the gap. A cut with a label
    /// or a vote is never dropped, nor one out to be labelled (`asked`, [`being_labelled`]) or
    /// whose JSON can't be read: a game can be labelled while it's still being collected.
    pub fn thin(&mut self, dir: &Path, asked: &BTreeSet<String>) {
        let mut i = 0;
        self.kept.retain(|(t, _)| {
            i += 1;
            let json = dir.join(format!("{t}.json"));
            i % 2 == 1 || asked.contains(&cut_id(&json)) || protected(&json) || !remove_cut(dir, *t)
        });
        self.gap *= 2;
    }
}

/// Whether two cuts' fingerprints are of the same picture ([`DUPLICATE_BELOW`]).
fn looks_like(a: &[u8], b: &[u8]) -> bool {
    difference(a, b).is_some_and(|d| d < DUPLICATE_BELOW)
}

/// The gap a region's kept cuts were taken at: [`MIN_GAP_MS`] doubled as often as their mean
/// spacing allows, so a restart mid-game carries on as before. Only a thinned region's gap was
/// ever doubled, and thinning leaves half of [`PER_GAME`]: fewer cuts than that are far apart
/// because the screen was still, or some came over from the match before.
fn gap_for(kept: &[(u64, Vec<u8>)]) -> u64 {
    let mut gap = MIN_GAP_MS;
    if kept.len() < PER_GAME / 2 {
        return gap;
    }
    if let [(first, _), .., (last, _)] = kept {
        let mean = (last - first) / (kept.len() as u64 - 1);
        while gap * 2 <= mean {
            gap *= 2;
        }
    }
    gap
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_thinned_region_carries_on_at_a_wider_gap() {
        let kept = |n: u64, gap: u64| -> Vec<(u64, Vec<u8>)> {
            (0..n).map(|i| (i * gap, Vec::new())).collect()
        };
        let thinned = PER_GAME as u64 / 2;
        assert_eq!(gap_for(&kept(thinned, MIN_GAP_MS * 2)), MIN_GAP_MS * 2);
        assert_eq!(gap_for(&kept(thinned, MIN_GAP_MS)), MIN_GAP_MS);
        // A cut from the end of the match before, and the new match's first.
        assert_eq!(gap_for(&kept(2, 900_000)), MIN_GAP_MS);
    }
}
