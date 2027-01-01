//! What dev builds collect to label and score the pipelines by, as it lies on disk:
//! `<root>/<game>/<region>/<t_ms>.png` and `.json`, the cut's meta and what its pipeline read.
//!
//! A game is one match ([`games`]). Labelling adds votes (`label`) and the true answer (`expect`) to
//! each cut's JSON ([`crate::cut::CutNotes`]), and marks the game ([`labels`]). The moments that are
//! hardest to follow are kept frame by frame beside the rest ([`bursts`]).

mod bursts;
mod cuts;
mod games;
mod labels;
mod rounds;
mod spacing;

use std::path::PathBuf;

pub(crate) use self::bursts::{Burst, Why, bursts_in, move_bursts_after, prune_bursts};
pub use self::cuts::{cut_id, cuts_in, game_of, move_cut};
pub(crate) use self::cuts::{drop_cuts, move_cuts_after, save_cut};
pub(crate) use self::games::{first_match, last_hurt, later_match, newest_match, prune_games};
pub use self::labels::{HELD_OUT_MARK, being_labelled, is_held_out};
pub use self::rounds::{round_at, stage_in};
pub(crate) use self::spacing::{PER_GAME, gap_for};
#[cfg(test)]
pub(crate) use self::{
    bursts::MATCHES_KEPT,
    games::UNLABELLED_KEPT,
    labels::{KEEP_MARK, LABELLED_MARK},
    spacing::MIN_GAP_MS,
};

/// Where dev builds keep what they collect: nowhere, if the system doesn't say where caches go. It isn't
/// in the app's own folders, so nothing that clears those takes it along.
pub fn collected() -> Option<PathBuf> {
    let caches = if cfg!(target_os = "macos") {
        PathBuf::from(std::env::var_os("HOME")?).join("Library/Caches")
    } else {
        PathBuf::from(std::env::var_os("LOCALAPPDATA")?)
    };
    // One that's empty would be the folder the app was started in.
    caches.is_absolute().then(|| caches.join("tft-buddy-lab"))
}

/// Where dev builds collect their cuts.
pub fn root() -> Option<PathBuf> {
    Some(collected()?.join("dataset"))
}
