//! Lists the apps with a window on screen, by the name the capture knows an app by on a Mac
//! (`GAME_NAMES` in `src/macos/window.rs`), and whether the game is among them:
//! `cargo run -p buddy-capture --example apps`.
fn main() {
    #[cfg(target_os = "macos")]
    {
        for (name, width, height) in buddy_capture::apps_on_screen() {
            println!("{name:?} {width}x{height}");
        }
        println!("the game: {:#?}", buddy_capture::find_game_window());
    }
}
