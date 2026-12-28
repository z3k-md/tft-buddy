//! A pipeline answers one region's questions from that region's crop.

use crate::cut::{Cut, Region};
use crate::state::{GameState, Reading};

pub trait Pipeline: Send {
    /// The region whose cuts it reads.
    fn region(&self) -> Region;

    /// Sees the game state as it stands just before each read, for what one region's reading
    /// needs from another's (the board needs the round). Most need nothing.
    fn see(&mut self, _state: &GameState) {}

    /// Reads one cut of its region. A pipeline keeps whatever it needs across cuts itself.
    fn read(&mut self, cut: &Cut) -> Reading;

    /// The cuts that follow aren't from the same run of frames (the capture restarted).
    fn reset(&mut self) {}

    /// The cuts that follow are from a new match in the same run ([`crate::matches::Cause`]):
    /// forget whatever belongs to the old match. Forgets everything, as [`Pipeline::reset`],
    /// unless a pipeline keeps what holds across matches (the window's geometry, say).
    fn new_match(&mut self) {
        self.reset();
    }
}
