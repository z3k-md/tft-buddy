//! The button: a small round one over the game that opens the planner (src/button/). It goes while
//! the panel is open, which it would only sit over.

use tauri::AppHandle;

use crate::settings::Spot;
use crate::windows::native_window::Rect;
use crate::windows::popup::Popup;
use crate::windows::spot::{centre_of, centred_at};

pub const LABEL: &str = "button";

/// Its size as a share of the game's height: it keeps the hex level with the game's own buttons
/// beside it (the Team Planner's, the settings cog) at any resolution, 89 pixels on a 1440-tall
/// game.
const SHARE: f64 = 0.062;

static POPUP: Popup = Popup::control(LABEL, "TFT Buddy")
    .dragged(|settings, client, at| settings.windows.button_pos = Some(centre_of(client, at)));

pub fn create(app: &AppHandle) -> tauri::Result<()> {
    POPUP.create(app, (SHARE * 1440.0, SHARE * 1440.0))
}

/// Shows the button over this client area, or hides it (`None`).
pub fn follow(app: &AppHandle, client: Option<Rect>) {
    POPUP.follow(app, |settings| client.map(|c| rect(c, settings.button())));
}

fn rect(client: Rect, spot: Spot) -> Rect {
    let size = (SHARE * f64::from(client.height)).round() as u32;
    let (x, y) = centred_at(client, spot, size, size);
    Rect {
        x,
        y,
        width: size,
        height: size,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::windows::native_window::rect_at;

    #[test]
    fn the_button_sits_at_its_fractions_inside_the_client_area() {
        let client = rect_at(100, 50, 3440, 1440);
        let middle = rect(client, Spot { x: 0.5, y: 0.5 });
        assert_eq!(middle, rect_at(100 + 1720 - 44, 50 + 720 - 44, 89, 89));
        let corner = rect(client, Spot { x: 0.0, y: 1.0 });
        assert_eq!(corner, rect_at(100, 50 + 1440 - 89, 89, 89));
    }
}
