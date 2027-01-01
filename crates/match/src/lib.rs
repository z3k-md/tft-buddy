//! The match being played, and where knowledge of it comes from.
//!
//! [`MatchState`] is all a feature may know of the live match. A [`MatchSource`] keeps it: today
//! the screen reader (`buddy_gamestate`), the only one the app has. Features take a `MatchState` and
//! nothing of the source behind it, so another source (an official API, say) is one more
//! `MatchSource` and changes no feature.
//!
//! [`StarWatch`] works out from the shop and the star counts which champion a buy starred up: the
//! same for a source, which names units by it, and for a feature.
//!
//! What a source has to get right is in [`MatchSource`]'s and [`MatchState`]'s docs, and
//! [`Checker`] holds any source to it.
//!
//! Champions and traits go by their set pack ids, and augments by Riot's, whatever a source calls
//! them. Portable, and knows nothing of pixels or windows.

mod check;
mod star_up;
mod state;

pub use check::Checker;
pub use star_up::{Buy, StarUp, StarWatch, Stars};
pub use state::{
    Augment, CollabSign, Latest, MatchState, Place, Player, SHOP_SLOTS, ShopSlot, Spot, Stage,
    TraitCount, Unit, Xp,
};

/// What a source says of the match now.
#[derive(Debug, Clone, Copy)]
pub enum MatchUpdate<'a> {
    /// No match to follow: none is on, or the game is gone.
    Nothing,
    /// The loading screen of a match about to start.
    Loading,
    /// A match is on.
    Match(&'a MatchState),
}

/// Follows the live game and says what it knows of the match.
pub trait MatchSource {
    /// Follows the game for the life of the app, on the caller's thread. It calls `update`:
    ///
    /// - with the whole state, several times a second for as long as a match is on, changed or not:
    ///   a feature may count on it to see time pass;
    /// - with [`MatchUpdate::Loading`] while a match loads, if it can tell;
    /// - with [`MatchUpdate::Nothing`] when there is no match to follow. Once is enough, but again does no
    ///   harm.
    fn follow(&mut self, update: &mut dyn FnMut(MatchUpdate<'_>));
}
