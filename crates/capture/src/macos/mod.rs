//! The game's window, and captures of it through ScreenCaptureKit.

mod stream;
mod window;

pub use stream::{Session, start};
pub use window::{
    apps_on_screen, find_game_window, find_game_window_again, front_pid, put_over_game,
    refresh_game_window,
};
