//! The follow loop: every [`EVERY`] it sees where the game is, puts the windows over it, closes the
//! panel when the player clicks the game or goes to another app, and arms the chords only while TFT
//! or the panel is in front (a registered chord takes its keys from every app).

use std::sync::Arc;
use std::time::Duration;

use buddy_capture::GameWindow;
use tauri::{AppHandle, Manager};

use crate::planner::Planner;
use crate::status::Shared;
use crate::windows::hotkey::{self, Hotkey, Opens};
use crate::windows::native_window::{self, Rect};
use crate::windows::panel::{self, Surface};
use crate::windows::{button, client_area, collab_badge, debug_panel, overlay, spot, strip, ticks};

const EVERY: Duration = Duration::from_millis(50);

/// What a tick sees of the game and the panel at once.
#[derive(Debug, Clone, Copy)]
struct Seen {
    /// The game's client area while it's open and not minimized.
    game: Option<Rect>,
    /// The game is in front, in that area.
    game_front: bool,
    /// `None` while it's closed.
    panel: Option<SeenPanel>,
}

#[derive(Debug, Clone, Copy)]
struct SeenPanel {
    on: Surface,
    /// It has the keyboard, or the strip, which gives it back.
    front: bool,
    just_opened: bool,
}

/// Where the windows over the game go (`None`: hidden), and whether the chords are armed.
#[derive(Debug, PartialEq)]
struct Shown {
    /// The overlay and the plan strip.
    marks: Option<Rect>,
    /// The button, the tick boxes and the Collab badge.
    controls: Option<Rect>,
    chords: bool,
}

impl Seen {
    fn now(window: Option<&GameWindow>) -> Self {
        let game = window.and_then(client_area);
        Self {
            game,
            game_front: game.is_some() && window.is_some_and(|g| g.foreground),
            panel: panel::opened().map(|open| SeenPanel {
                on: open.on,
                front: panel::has_keyboard() || strip::has_keyboard(),
                just_opened: open.just_opened(),
            }),
        }
    }

    /// A click on the game, a switch to another app, or the game closing or minimizing closes
    /// the panel. On the desk, only the player closes it.
    fn closes_panel(&self) -> bool {
        self.panel.is_some_and(|panel| {
            let left = !panel.just_opened && !panel.front;
            panel.on == Surface::Game && (left || self.game.is_none())
        })
    }

    fn shown(&self) -> Shown {
        let panel_over_game = self.panel.is_some_and(|p| p.on == Surface::Game);
        let panel_front = self.panel.is_some_and(|p| p.front);
        Shown {
            marks: self.game.filter(|_| self.game_front || panel_over_game),
            // With the panel open they would only sit over it.
            controls: self
                .game
                .filter(|_| self.game_front && self.panel.is_none()),
            // Over the game, an open panel without the keyboard is still taking it.
            chords: self.game_front || panel_over_game || panel_front,
        }
    }
}

/// Follows the game for the life of the app.
pub fn start(app: AppHandle, shared: Arc<Shared>) -> std::io::Result<()> {
    std::thread::Builder::new()
        .name("buddy-follow".into())
        .spawn(move || {
            let mut chords = [Hotkey::new(Opens::Plan), Hotkey::new(Opens::Board)];
            loop {
                {
                    let _span = buddy_perf::span("follow");
                    tick(&app, &shared, &mut chords);
                }
                std::thread::sleep(EVERY);
            }
        })?;
    Ok(())
}

fn tick(app: &AppHandle, shared: &Shared, [plan, board]: &mut [Hotkey; 2]) {
    let window = {
        let _span = buddy_perf::span("follow.window");
        shared.refresh_window(buddy_capture::refresh_game_window)
    };
    let mut seen = Seen::now(window.as_ref());
    native_window::set_drag_area(seen.game);
    if let (Some(window), Some(_)) = (&window, seen.game) {
        native_window::set_scale(window.scale.into());
    }
    if seen.closes_panel() {
        panel::close(app);
        // At once, so the button is back on this tick.
        seen.panel = None;
    }
    if strip::has_keyboard()
        && !strip::dragging()
        && let Some(panel) = panel::open_handle()
    {
        native_window::give_keyboard(panel);
    }

    // In this order, so each that overlaps another shows above those before it.
    let shown = seen.shown();
    overlay::follow(app, shown.marks);
    button::follow(app, shown.controls);
    ticks::follow(app, shown.controls);
    strip::follow(app, shown.marks);
    collab_badge::follow(app, shown.controls);
    debug_panel::follow_pointer(app);
    spot::save_settled(shared);

    // A new game process is a new match, read or no read.
    if let Some(planner) = app.try_state::<Arc<Planner>>() {
        planner.note_game(window.map(|g| g.pid));
    }

    if seen.panel.is_none() {
        hotkey::stop_recording();
    }
    let settings = shared.settings.get();
    plan.update(app, &settings.hotkey, shown.chords);
    board.update(app, &settings.board_hotkey, shown.chords);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::windows::native_window::rect_at;

    const RECT: Rect = rect_at(100, 50, 3440, 1440);

    /// The game in front, the panel closed.
    const PLAYING: Seen = Seen {
        game: Some(RECT),
        game_front: true,
        panel: None,
    };
    /// The panel over the game, with the keyboard.
    const PANEL: SeenPanel = SeenPanel {
        on: Surface::Game,
        front: true,
        just_opened: false,
    };
    const PLANNING: Seen = Seen {
        game_front: false,
        panel: Some(PANEL),
        ..PLAYING
    };
    /// Another window has taken the front from it.
    const LEFT: Option<SeenPanel> = Some(SeenPanel {
        front: false,
        ..PANEL
    });
    /// Nothing over the game, and the chords left to other apps.
    const NOTHING: Shown = Shown {
        marks: None,
        controls: None,
        chords: false,
    };
    const MARKS_ALONE: Shown = Shown {
        marks: Some(RECT),
        chords: true,
        ..NOTHING
    };

    /// One tick: whether the panel closes, and what shows once it has.
    fn tick(mut seen: Seen) -> (bool, Shown) {
        let closes = seen.closes_panel();
        seen.panel = seen.panel.filter(|_| !closes);
        (closes, seen.shown())
    }

    #[test]
    fn everything_shows_over_the_game_in_front() {
        let all = Shown {
            controls: Some(RECT),
            ..MARKS_ALONE
        };
        assert_eq!(tick(PLAYING), (false, all));
    }

    #[test]
    fn the_panel_over_the_game_keeps_the_marks_and_hides_the_controls() {
        assert_eq!(tick(PLANNING), (false, MARKS_ALONE));
    }

    #[test]
    fn a_click_on_the_game_closes_the_panel_and_the_button_is_back_at_once() {
        let clicked = Seen {
            game_front: true,
            panel: LEFT,
            ..PLANNING
        };
        assert_eq!(tick(clicked), (true, tick(PLAYING).1));
        // Just opened, the focus may not have landed on the panel yet.
        let opening = Seen {
            panel: LEFT.map(|panel| SeenPanel {
                just_opened: true,
                ..panel
            }),
            ..clicked
        };
        assert_eq!(tick(opening), (false, MARKS_ALONE));
    }

    #[test]
    fn another_app_in_front_closes_the_panel_and_hides_everything() {
        let away = Seen {
            panel: LEFT,
            ..PLANNING
        };
        assert_eq!(tick(away), (true, NOTHING));
        let game_away = Seen {
            game_front: false,
            ..PLAYING
        };
        assert_eq!(tick(game_away), (false, NOTHING));
    }

    #[test]
    fn the_game_closing_or_minimizing_closes_the_panel_even_just_opened() {
        for just_opened in [false, true] {
            let gone = Seen {
                game: None,
                game_front: false,
                panel: Some(SeenPanel {
                    just_opened,
                    ..PANEL
                }),
            };
            assert_eq!(tick(gone), (true, NOTHING));
        }
    }

    #[test]
    fn on_the_desk_only_the_player_closes_the_panel() {
        let desk = |game, game_front, front| {
            let panel = SeenPanel {
                on: Surface::Desk,
                front,
                ..PANEL
            };
            tick(Seen {
                game,
                game_front,
                panel: Some(panel),
            })
        };
        let chords_alone = Shown {
            chords: true,
            ..NOTHING
        };
        assert_eq!(desk(None, false, true), (false, chords_alone));
        // Another app in front, or a game open behind it: the chords are that app's.
        for game in [None, Some(RECT)] {
            assert_eq!(desk(game, false, false), (false, NOTHING));
        }
        // The game in front has its marks, the panel still open.
        assert_eq!(desk(Some(RECT), true, false), (false, MARKS_ALONE));
    }
}
