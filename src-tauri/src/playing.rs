//! Whether the player may be in a game, for what has to wait until they aren't (`updates.rs`).
//!
//! TFT keeps its window between games, so an open window says nothing. The planner knows of a game
//! from its first shop until the shop has been gone a while (`buddy_planner::this_match`); the
//! screen reader sees one from its loading screen on. In doubt there may be one: the reader has to
//! have looked at the lobby for [`SETTLED`] first, and a window out of its sight, minimized, may have
//! a game loading.

use std::time::{Duration, Instant};

/// Longer than the dark moments between the loading screen and the first round.
const SETTLED: Duration = Duration::from_secs(20);

/// What the screen reader last saw of a game.
#[derive(Debug, Default)]
pub struct Playing {
    /// The TFT process without a game on its screen, and since when.
    lobby: Option<(u32, Instant)>,
}

impl Playing {
    /// The reader looked at the window of the TFT process `pid`: whether a game is on it, or loading.
    pub fn saw(&mut self, pid: u32, game: bool, now: Instant) {
        if game {
            self.lobby = None;
        } else if self.lobby.is_none_or(|(of, _)| of != pid) {
            self.lobby = Some((pid, now));
        }
    }

    /// The reader has no window in sight, or starts over on another.
    pub fn lost_sight(&mut self) {
        self.lobby = None;
    }

    /// Whether the player may be in a game. `tft` is the TFT process open now, and `match_on`
    /// whether the planner knows of a match under way. A still lobby sends no frames, so while its
    /// window is in sight what was last seen stands.
    pub fn may_be_on(&self, tft: Option<u32>, match_on: bool, now: Instant) -> bool {
        let in_lobby = |pid| {
            self.lobby.is_some_and(|(of, since)| {
                of == pid && now.saturating_duration_since(since) >= SETTLED
            })
        };
        match_on || tft.is_some_and(|pid| !in_lobby(pid))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TFT: Option<u32> = Some(7);

    #[test]
    fn without_tft_only_a_match_just_left_counts() {
        let now = Instant::now();
        assert!(!Playing::default().may_be_on(None, false, now));
        assert!(Playing::default().may_be_on(None, true, now), "a reconnect");
    }

    #[test]
    fn the_lobby_counts_once_it_was_watched_for_a_while() {
        let start = Instant::now();
        let mut playing = Playing::default();
        assert!(playing.may_be_on(TFT, false, start + SETTLED), "never seen");
        for s in 0..=SETTLED.as_secs() {
            let now = start + Duration::from_secs(s);
            playing.saw(7, false, now);
            assert_eq!(playing.may_be_on(TFT, false, now), now < start + SETTLED);
        }
        let later = start + SETTLED * 10;
        assert!(!playing.may_be_on(TFT, false, later), "a still lobby");
        assert!(playing.may_be_on(TFT, true, later), "the planner's match");
        assert!(playing.may_be_on(Some(8), false, later), "TFT restarted");
    }

    #[test]
    fn a_game_or_a_new_look_at_the_window_starts_the_wait_over() {
        let start = Instant::now();
        let settled = start + SETTLED;
        let mut playing = Playing::default();
        playing.saw(7, false, start);
        playing.saw(7, true, settled);
        assert!(playing.may_be_on(TFT, false, settled));
        playing.saw(7, false, settled);
        assert!(playing.may_be_on(TFT, false, settled + SETTLED / 2));
        assert!(!playing.may_be_on(TFT, false, settled + SETTLED));
        playing.lost_sight();
        assert!(playing.may_be_on(TFT, false, settled + SETTLED));
    }
}
