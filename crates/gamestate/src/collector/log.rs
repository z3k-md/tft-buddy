//! What a region has kept of the current match, and what else it wants of it.
//!
//! A cut is wanted when its *pixels* are new, whatever its pipeline read: a pipeline stuck on a wrong
//! answer still gets the cuts it fails on. A region keeps at most one every [`MIN_GAP_MS`], and never
//! one that looks like another it kept ([`DUPLICATE_BELOW`]), so a long stretch of the same screen
//! costs one cut. Once it has [`PER_GAME`] it drops every other one and doubles its gap, so they span
//! the whole game however long it runs. Those that can't be dropped, for labelling, stay beside it.
//!
//! A board cut is wanted only when it was read as a planning board: fights and scouting move too fast
//! to label and show other players' units, and the board is the largest cut. So that its misses still
//! get labelled, a few read as anything else go in a sample of their own, which is never thinned.

use std::fs;
use std::path::Path;

use crate::cut::{Cut, difference};
use crate::dataset::reading_in;
use crate::state::Reading;

/// The least time between two kept cuts of a region at the start of a game.
pub const MIN_GAP_MS: u64 = 25_000;
/// The most cuts a region keeps from one game; reaching it thins them out.
pub(super) const PER_GAME: usize = 80;
/// A cut no cell of which is this far from one already kept is the same picture.
const DUPLICATE_BELOW: u8 = 12;

/// The most board cuts not read as a planning board kept from one game for each reason
/// ([`crate::pipelines::board::Phase`]), and in all.
const REJECTED_PER_REASON: usize = 2;
const REJECTED_PER_GAME: usize = 8;
/// The least time between two of them.
const REJECTED_GAP_MS: u64 = 60_000;

/// Why a board cut wasn't read as a planning board; `None` for one that was, and for every other cut.
pub(super) fn rejected_reason(reading: &Reading) -> Option<&'static str> {
    match reading {
        Reading::Board {
            board: None, phase, ..
        } => Some(phase.name()),
        _ => None,
    }
}

/// What one region has kept of the current match.
pub(super) struct RegionLog {
    /// Oldest first.
    kept: Vec<Kept>,
    /// The least time between two cuts of its own sample now: [`MIN_GAP_MS`], doubled at each thinning
    /// that dropped any.
    gap: u64,
}

struct Kept {
    t_ms: u64,
    print: Vec<u8>,
    /// The [`rejected_reason`] of one in that sample.
    rejected: Option<&'static str>,
    /// Picked to be dropped: it's going, or it has to stay. Either way it has left the sample.
    thinned: bool,
}

impl Kept {
    fn looks_like(&self, print: &[u8]) -> bool {
        difference(&self.print, print).is_some_and(|d| d < DUPLICATE_BELOW)
    }
}

impl Default for RegionLog {
    fn default() -> Self {
        Self::of(Vec::new())
    }
}

impl RegionLog {
    fn of(mut kept: Vec<Kept>) -> Self {
        kept.sort_by_key(|k| k.t_ms);
        let own = kept.iter().filter(|k| k.rejected.is_none());
        let times: Vec<u64> = own.map(|k| k.t_ms).collect();
        Self {
            kept,
            gap: gap_for(&times),
        }
    }

    /// What a region's folder holds.
    pub fn load(dir: &Path) -> Self {
        let files = fs::read_dir(dir).into_iter().flatten().flatten();
        let kept = files
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|x| x == "png"))
            .filter_map(|p| Cut::load(&p).ok())
            .map(|(cut, json)| Kept {
                t_ms: cut.meta.t_ms,
                print: cut.fingerprint(),
                rejected: reading_in(&json).as_ref().and_then(rejected_reason),
                thinned: false,
            });
        Self::of(kept.collect())
    }

    /// Whether a cut captured at `t_ms`, with this print, is new enough to keep: in the region's own
    /// sample, or in that of the boards `rejected` for a reason, if that has room.
    pub fn wants(&self, t_ms: u64, print: &[u8], rejected: Option<&str>) -> bool {
        let Some(why) = rejected else {
            let mut own = self.kept.iter().filter(|k| k.rejected.is_none());
            return !own.any(|k| t_ms < k.t_ms + self.gap || k.looks_like(print));
        };
        let others = || self.kept.iter().filter_map(|k| Some((k.t_ms, k.rejected?)));
        others().count() < REJECTED_PER_GAME
            && others().filter(|(_, w)| *w == why).count() < REJECTED_PER_REASON
            && !others().any(|(last, _)| t_ms < last + REJECTED_GAP_MS)
            && !self.kept.iter().any(|k| k.looks_like(print))
    }

    pub fn add(&mut self, t_ms: u64, print: &[u8], rejected: Option<&'static str>) {
        self.kept.push(Kept {
            t_ms,
            print: print.to_vec(),
            rejected,
            thinned: false,
        });
    }

    /// If the region's own sample is full, gives the cuts to drop: every other one. What became of them
    /// is for [`Self::thinned`].
    pub fn thin(&mut self) -> Vec<u64> {
        let of_sample = |k: &&mut Kept| k.rejected.is_none() && !k.thinned;
        let sample: Vec<&mut Kept> = self.kept.iter_mut().filter(of_sample).collect();
        if sample.len() < PER_GAME {
            return Vec::new();
        }
        let every_other = sample.into_iter().skip(1).step_by(2);
        let pick = |k: &mut Kept| {
            k.thinned = true;
            k.t_ms
        };
        every_other.map(pick).collect()
    }

    /// The cuts captured at these times were `dropped` to thin out the sample.
    pub fn thinned(&mut self, dropped: &[u64]) {
        let before = self.kept.len();
        // A match that began meanwhile has a sample of its own.
        self.kept
            .retain(|k| !(k.thinned && dropped.contains(&k.t_ms)));
        if self.kept.len() < before {
            self.gap *= 2;
        }
    }

    /// Forgets the cut captured at `t_ms`: it couldn't be written.
    pub fn forget(&mut self, t_ms: u64) {
        self.kept.retain(|k| k.t_ms != t_ms);
    }

    /// Goes on with the next match, which has only what was captured after `since_ms`.
    pub fn turn_to_match(&mut self, since_ms: u64) {
        let mut kept = std::mem::take(&mut self.kept);
        kept.retain(|k| k.t_ms > since_ms);
        kept.iter_mut().for_each(|k| k.thinned = false);
        *self = Self::of(kept);
    }
}

/// The gap at which cuts captured at `times` were kept: [`MIN_GAP_MS`] doubled as often as their mean
/// spacing allows, so a restart mid-game carries on as before. Only a thinned region's gap was
/// ever doubled, and thinning leaves half of [`PER_GAME`]: fewer cuts than that are far apart
/// because the screen was still, or some came over from the match before.
pub fn gap_for(times: &[u64]) -> u64 {
    let mut gap = MIN_GAP_MS;
    if times.len() < PER_GAME / 2 {
        return gap;
    }
    if let [first, .., last] = times {
        let mean = (last - first) / (times.len() as u64 - 1);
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
        let kept = |n: u64, gap: u64| (0..n).map(|i| i * gap).collect::<Vec<_>>();
        let thinned = PER_GAME as u64 / 2;
        assert_eq!(gap_for(&kept(thinned, MIN_GAP_MS * 2)), MIN_GAP_MS * 2);
        assert_eq!(gap_for(&kept(thinned, MIN_GAP_MS)), MIN_GAP_MS);
        // A cut from the end of the match before, and the new match's first.
        assert_eq!(gap_for(&kept(2, 900_000)), MIN_GAP_MS);
    }
}
