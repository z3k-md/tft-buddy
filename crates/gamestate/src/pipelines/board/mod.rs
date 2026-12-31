//! The player's own units on the board and bench: where each is, whether it's fielded or on the
//! bench, its star level, and which champion its picture says it is ([`crate::sight`]). That one
//! look is all a reading's `unit_id` says; the game state follows units from board to board and
//! names them by the shop too ([`crate::units`]).
//!
//! Only the planning board is read ([`Phase`]). Anything else reads as `None`, so the last planning
//! board stands.
//!
//! A tooltip over a planning board hides the units under it. The board is still read, and marked
//! ([`BoardRead::covered`]): the game state doesn't take units missing from one for gone.
//!
//! The player's own nameplate, which their little legend carries about, hides a unit's bar now and
//! then ([`plate`]). The unit is read as still there, but isn't looked at: only its bar is known.

pub mod bars;
mod bench;
mod grid;
mod hexes;
pub mod instruments;
mod observe;
#[cfg(test)]
mod paint;
mod phase;
mod plate;
#[cfg(test)]
mod tests;

use crate::cut::{Cut, Region};
use crate::pipeline::Pipeline;
use crate::sight::Glances;
use crate::state::{BoardRead, BoardUnit, GameState, Place, Reading};
use bars::FillFinder;
use bench::Bench;
use observe::{in_order, observe};
use phase::{Fight, Rounds};
use plate::LastBoard;

pub use bench::use_bench;
pub use phase::{NotPlanning, Phase, ROUND_FRESH_MS, RoundKind};

#[derive(Default)]
pub struct BoardPipeline {
    rounds: Rounds,
    fight: Fight,
    last: LastBoard,
    bench: Bench,
    finder: FillFinder,
    glances: Glances,
}

impl BoardPipeline {
    /// The planning board in a cut, or `None`, and the phase it shows: as [`inspect`], but holding
    /// back what a fight leaves behind too. Only a planning board changes what's remembered of the
    /// units.
    pub fn read_in(&mut self, cut: &Cut, round: RoundKind) -> (Option<BoardRead>, Phase) {
        let t_ms = cut.meta.t_ms;
        let mut observed = observe(cut, &mut self.finder, &self.bench);
        if !observed.units().is_empty() {
            self.rounds.units_in_sight(t_ms);
        }
        let phase = observed.phase(round);
        if phase.is_fight() {
            self.fight.seen(t_ms);
        }
        if phase != Phase::Planning {
            return (None, phase);
        }
        if self.bench.seen(std::mem::take(&mut observed.benched), t_ms) {
            // The last board's slots were told by the bench's old place.
            self.last = LastBoard::default();
            observed = observe(cut, &mut self.finder, &self.bench);
        }
        let hidden = self.last.hidden(cut, observed.units());
        let there = [observed.units(), &hidden].concat();
        let fielded = there.iter().filter(|u| u.place == Place::Board).count();
        if self.fight.may_have_left(fielded, t_ms) {
            return (None, Phase::Held);
        }
        self.fight.board_read(fielded, observed.is_covered());
        self.last = LastBoard::new(cut, there);
        let mut board = observed.looked_at(cut, &mut self.glances);
        board.units.extend(hidden);
        in_order(&mut board.units);
        (Some(board), phase)
    }
}

impl Pipeline for BoardPipeline {
    fn region(&self) -> Region {
        Region::Board
    }

    fn see(&mut self, state: &GameState) {
        self.rounds.see(state.round_seen());
    }

    fn read(&mut self, cut: &Cut) -> Reading {
        let round = self.rounds.kind_at(cut.meta.t_ms);
        let (board, phase) = self.read_in(cut, round);
        Reading::Board {
            board,
            phase,
            round,
        }
    }

    fn reset(&mut self) {
        *self = Self::default();
    }
}

/// The planning board in a cut, or the phase it shows instead, in a round of this kind: one cut
/// alone, nothing remembered from the cuts before it.
pub fn inspect(cut: &Cut, round: RoundKind) -> Result<BoardRead, Phase> {
    let observed = observe(cut, &mut FillFinder::default(), &Bench::default());
    match observed.phase(round) {
        Phase::Planning => Ok(observed.looked_at(cut, &mut Glances::default())),
        phase => Err(phase),
    }
}

/// The player's units in a cut, whatever else it shows: for taking pictures of units, where the reader
/// itself would leave the board alone.
pub fn units_in(cut: &Cut) -> Vec<BoardUnit> {
    let observed = observe(cut, &mut FillFinder::default(), &Bench::default());
    observed.looked_at(cut, &mut Glances::default()).units
}
