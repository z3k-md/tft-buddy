//! Elsewhere (Linux, for development) the game is never found.

use crate::outlet::Outlet;
use crate::{CaptureError, GameWindow};

pub enum Session {}

impl Session {
    pub fn is_finished(&self) -> bool {
        match *self {}
    }
}

pub fn find_game_window() -> Option<GameWindow> {
    None
}

pub fn refresh_game_window(_: &GameWindow) -> Option<GameWindow> {
    None
}

pub fn find_game_window_again(_: &GameWindow) -> Option<GameWindow> {
    None
}

pub fn start(_: &GameWindow, _: Outlet) -> Result<Session, CaptureError> {
    Err(CaptureError::Unsupported)
}
