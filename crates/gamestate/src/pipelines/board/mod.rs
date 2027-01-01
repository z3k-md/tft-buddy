//! The player's own units on the board and bench: where each is, whether it's fielded or on the
//! bench, its star level, and which champion its picture says it is ([`crate::sight`]). That one
//! look is all a reading's `unit_id` says; the game state follows units from board to board and
//! names them by the shop too ([`crate::units`]).
//!
//! Only the planning board is read ([`Phase`]). Anything else reads as `None`, so the last planning
//! board stands.
//!
//! A tooltip over a planning board hides the units under it. The board is still read, and marked
//! ([`crate::state::BoardRead::covered`]): the game state doesn't take units missing from one for gone.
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
use crate::state::{BoardUnit, GameState, Place, Reading};
use bars::FillFinder;
use bench::Bench;
use observe::observe;
use phase::{Fight, Rounds};
use plate::LastBoard;

pub use phase::{NotPlanning, Phase, ROUND_FRESH_MS, RoundKind, Shown};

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
    /// One for recordings made before a patch moved the bench: its first slot was at `x` in most
    /// arenas, in reference units from the window's centre.
    pub fn with_bench(x: f32) -> Self {
        Self {
            bench: Bench::usually_at(x),
            ..Self::default()
        }
    }

    /// What a cut shows: as [`inspect`], but holding back what a fight leaves behind too. Only a
    /// planning board changes what's remembered of the units.
    pub fn read_in(&mut self, cut: &Cut, round: RoundKind) -> Shown {
        let t_ms = cut.meta.t_ms;
        let mut observed = observe(cut, &mut self.finder, &self.bench);
        if !observed.units().is_empty() {
            self.rounds.units_in_sight(t_ms);
        }
        if let Some(instead) = observed.instead(round) {
            if instead.phase().is_fight() {
                self.fight.seen(t_ms);
            }
            return instead;
        }
        if self.bench.seen(std::mem::take(&mut observed.benched), t_ms) {
            // The last board's slots were told by the bench's old place.
            self.last = LastBoard::default();
            observed = observe(cut, &mut self.finder, &self.bench);
        }
        let hidden = self.last.hidden(cut, observed.units());
        let there = [observed.units(), &hidden].concat();
        let fielded = there
            .iter()
            .filter(|u| u.spot.place() == Place::Board)
            .count();
        if self.fight.may_have_left(fielded, t_ms) {
            return Shown::Held;
        }
        self.fight.board_read(fielded, observed.is_covered());
        self.last = LastBoard::new(cut, there);
        Shown::Planning(observed.read(cut, hidden, &mut self.glances))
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
        self.read_in(cut, round).reading(round)
    }

    fn reset(&mut self) {
        *self = Self {
            bench: self.bench.of_another_arena(),
            ..Self::default()
        };
    }
}

/// What a cut shows in a round of this kind: one cut alone, nothing remembered from the cuts before
/// it.
pub fn inspect(cut: &Cut, round: RoundKind) -> Shown {
    let observed = observe(cut, &mut FillFinder::default(), &Bench::default());
    match observed.instead(round) {
        Some(instead) => instead,
        None => Shown::Planning(observed.read(cut, Vec::new(), &mut Glances::default())),
    }
}

/// The player's units in a cut, whatever else it shows: for taking pictures of units, where the reader
/// itself would leave the board alone.
pub fn units_in(cut: &Cut) -> Vec<BoardUnit> {
    let observed = observe(cut, &mut FillFinder::default(), &Bench::default());
    let board = observed.read(cut, Vec::new(), &mut Glances::default());
    board.units
}
