//! User settings, stored as JSON in the app's config directory. Fields an older file holds that
//! these don't are ignored, and a field it lacks takes its default.

use std::fs;
use std::io;
use std::path::Path;

use buddy_link::{DEFAULT_SERVER_URL, Sample};
use serde::{Deserialize, Serialize};
use tauri_plugin_global_shortcut::Shortcut;
use ts_rs::TS;

pub const SETTINGS_FILE: &str = "settings.json";

/// The default chord that opens the planner over the game.
pub const DEFAULT_HOTKEY: &str = "Ctrl+H";
/// The default chord that opens it on the player's own board.
pub const DEFAULT_BOARD_HOTKEY: &str = "Ctrl+S";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(default)]
pub struct Settings {
    /// Frame the shop cards of the followed plan.
    pub shop_marks: bool,
    /// Shop reads per second.
    pub shop_fps: f64,
    /// Show the game-state reader's stats window in dev builds.
    pub show_stats_window: bool,
    /// Show the plan strip over the game.
    pub plan_strip: bool,
    /// Show the Collab badge over the game.
    pub collab_badge: bool,
    /// Read what nothing shows yet too: the timer, gold, XP, streak and augments
    /// (`buddy_gamestate::Region::EXTRAS`).
    pub read_extras: bool,
    /// Log how long everything takes while the game is open, in dev builds (`perf.rs`).
    pub log_performance: bool,
    /// Where the button sits, as fractions of the game's client area (its centre). `None`
    /// puts it at the default spot.
    pub button_pos: Option<Spot>,
    /// Where the planner panel sits, as fractions of the game's client area (its centre), once
    /// the player has dragged it. `None` puts it over the board.
    pub panel_pos: Option<Spot>,
    /// Where dev builds' stats window sits, once the player has dragged it: its top-right corner,
    /// not its centre, so its header stays put as it collapses. `None` puts it in the game's
    /// bottom-right corner.
    pub stats_pos: Option<Spot>,
    /// The stats window is down to its header.
    pub stats_collapsed: bool,
    /// Where the plan strip sits, once the player has dragged it, as shares of the room it has to
    /// move in, not its centre (`strip.rs`). `None` puts it in the game's bottom-left corner.
    pub strip_pos: Option<Spot>,
    /// The plan strip's size, set by its grip: 1 is 106 pixels tall on a 1440-tall game.
    pub strip_scale: f64,
    /// Where the Collab badge sits, as fractions of the game's client area (its centre), once the
    /// player has dragged it. `None` puts it over the shop's lock.
    pub collab_pos: Option<Spot>,
    /// The chord that toggles the planner panel over the game; empty turns it off.
    pub hotkey: String,
    /// The chord that opens it on a snapshot of the player's own board; empty turns it off.
    pub board_hotkey: String,
    /// The catalog server, for a newer set pack and the ranked stats.
    pub server: ServerSettings,
    /// Start with Windows. `None` until an installed build has turned it on (`startup.rs`).
    pub start_with_windows: Option<bool>,
    /// The welcome has been read. False only for a new install, which has no settings file.
    pub welcomed: bool,
}

/// A window's place as fractions of the game's client area, so it keeps it at any window size: its
/// centre, unless the setting says otherwise.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, TS)]
pub struct Spot {
    pub x: f32,
    pub y: f32,
}

impl Spot {
    /// Right of the shop's reroll column, above the trait list's bottom: out of the way of
    /// everything you click during a round.
    pub const BUTTON: Spot = Spot { x: 0.035, y: 0.62 };

    fn sanitized(self) -> Option<Self> {
        (self.x.is_finite() && self.y.is_finite()).then(|| Spot {
            x: self.x.clamp(0.0, 1.0),
            y: self.y.clamp(0.0, 1.0),
        })
    }
}

/// How the app reaches the catalog server. Older files may also hold a `token`, which is ignored.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(default)]
pub struct ServerSettings {
    /// Empty means [`DEFAULT_SERVER_URL`], which is never written to the file, so an update can
    /// move it; [`ServerSettings::OFF`] means none.
    pub server_url: String,
    /// Whose games the ranked stats count.
    pub sample: Sample,
}

impl ServerSettings {
    /// Typed in place of an address: ask no server.
    pub const OFF: &str = "off";

    /// The server to ask, if any.
    pub fn url(&self) -> Option<&str> {
        match self.server_url.as_str() {
            "" => Some(DEFAULT_SERVER_URL),
            Self::OFF => None,
            url => Some(url),
        }
    }

    fn sanitized(self) -> Self {
        let url = self.server_url.trim().trim_end_matches('/');
        Self {
            server_url: if url == DEFAULT_SERVER_URL {
                String::new()
            } else if url.eq_ignore_ascii_case(Self::OFF) {
                Self::OFF.to_owned()
            } else {
                url.to_owned()
            },
            sample: self.sample.sanitized(),
        }
    }
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            shop_marks: true,
            shop_fps: Self::MAX_FPS,
            show_stats_window: true,
            plan_strip: true,
            collab_badge: true,
            read_extras: false,
            log_performance: false,
            button_pos: None,
            panel_pos: None,
            stats_pos: None,
            stats_collapsed: false,
            strip_pos: None,
            strip_scale: Self::STRIP_SCALE,
            collab_pos: None,
            hotkey: DEFAULT_HOTKEY.to_owned(),
            board_hotkey: DEFAULT_BOARD_HOTKEY.to_owned(),
            server: ServerSettings::default(),
            start_with_windows: None,
            welcomed: true,
        }
    }
}

impl Settings {
    /// Below this a shop mark, drawn for `MARK_TTL_MS` after its read, goes out before the next
    /// read lands, and the marks flash.
    pub const MIN_FPS: f64 = 8.0;
    pub const MAX_FPS: f64 = 60.0;

    /// The plan strip's scale to start with, and as far as its grip takes it.
    pub const STRIP_SCALE: f64 = 0.7;
    pub const STRIP_SCALE_MIN: f64 = 0.3;
    pub const STRIP_SCALE_MAX: f64 = 2.0;

    /// This plan strip scale brought into range.
    pub fn strip_scale_in_range(scale: f64) -> f64 {
        if scale.is_finite() {
            scale.clamp(Self::STRIP_SCALE_MIN, Self::STRIP_SCALE_MAX)
        } else {
            Self::STRIP_SCALE
        }
    }

    /// Why a settings page's change can't be saved: a chord that isn't one, or one set twice.
    /// (`sanitized` mends it quietly; the page says why instead.)
    pub fn problem(&self) -> Option<String> {
        for keys in [self.hotkey.trim(), self.board_hotkey.trim()] {
            if !keys.is_empty() && chord(keys).is_none() {
                return Some(format!("“{keys}” isn’t a chord: try Ctrl+H or Alt+Shift+P"));
            }
        }
        let keys = self.hotkey.trim();
        self.one_chord_twice()
            .then(|| format!("{keys} is the other shortcut: try another"))
    }

    fn one_chord_twice(&self) -> bool {
        let keys = chord(self.hotkey.trim());
        keys.is_some() && keys == chord(self.board_hotkey.trim())
    }

    /// What a settings page's save makes of `current`: the page's values, sanitized, except the
    /// windows' spots and the strip's size, which are the drags' to set, the stats window's collapse, its header's, and
    /// the marks switch, `set_shop_marks`'s. A page holding an old copy keeps them.
    pub fn saved_over(self, current: &Settings) -> Settings {
        Settings {
            button_pos: current.button_pos,
            panel_pos: current.panel_pos,
            stats_pos: current.stats_pos,
            stats_collapsed: current.stats_collapsed,
            strip_pos: current.strip_pos,
            strip_scale: current.strip_scale,
            collab_pos: current.collab_pos,
            shop_marks: current.shop_marks,
            welcomed: self.welcomed || current.welcomed,
            ..self
        }
        .sanitized()
    }

    /// Brings every value into its valid range.
    pub fn sanitized(mut self) -> Self {
        self.shop_fps = if self.shop_fps.is_finite() {
            self.shop_fps.clamp(Self::MIN_FPS, Self::MAX_FPS)
        } else {
            Self::default().shop_fps
        };
        self.button_pos = self.button_pos.and_then(Spot::sanitized);
        self.panel_pos = self.panel_pos.and_then(Spot::sanitized);
        self.stats_pos = self.stats_pos.and_then(Spot::sanitized);
        self.strip_pos = self.strip_pos.and_then(Spot::sanitized);
        self.strip_scale = Self::strip_scale_in_range(self.strip_scale);
        self.collab_pos = self.collab_pos.and_then(Spot::sanitized);
        let mend = |keys: &str, default: &str| {
            let keys = keys.trim();
            let good = keys.is_empty() || chord(keys).is_some();
            if good { keys } else { default }.to_owned()
        };
        self.hotkey = mend(&self.hotkey, DEFAULT_HOTKEY);
        self.board_hotkey = mend(&self.board_hotkey, DEFAULT_BOARD_HOTKEY);
        if self.one_chord_twice() {
            self.board_hotkey.clear();
        }
        self.server = self.server.sanitized();
        self
    }

    /// Reads the settings file, falling back to defaults for a missing or unreadable one and for
    /// any field it lacks.
    pub fn load(path: &Path) -> Self {
        let settings = match fs::read(path) {
            Ok(bytes) => serde_json::from_slice::<Settings>(&bytes).unwrap_or_else(|e| {
                log::warn!("settings {}: {e}; using defaults", path.display());
                Settings::default()
            }),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Settings {
                welcomed: false,
                ..Settings::default()
            },
            Err(e) => {
                log::warn!("settings {}: {e}; using defaults", path.display());
                Settings::default()
            }
        };
        settings.sanitized()
    }

    /// Writes whole or not at all, so a crash mid-write never leaves half a file.
    pub fn save(&self, path: &Path) -> io::Result<()> {
        buddy_link::write_atomic(path, &serde_json::to_vec_pretty(self)?)
    }

    /// The interval between shop reads.
    pub fn frame_interval(&self) -> std::time::Duration {
        std::time::Duration::from_secs_f64(1.0 / self.shop_fps.clamp(Self::MIN_FPS, Self::MAX_FPS))
    }

    /// The button's spot, or the default one.
    pub fn button(&self) -> Spot {
        self.button_pos.unwrap_or(Spot::BUTTON)
    }
}

/// `keys` as a global shortcut ("Ctrl+H"), when they are one.
fn chord(keys: &str) -> Option<Shortcut> {
    keys.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The settings file the UI's Settings type (src/api.ts) also checks, in api.test.ts.
    const FIXTURE: &str = include_str!("../tests/fixtures/settings.json");

    #[test]
    fn the_settings_fixture_round_trips_field_for_field() {
        let settings: Settings = serde_json::from_str(FIXTURE).unwrap();
        assert_ne!(
            settings,
            Settings::default(),
            "the fixture should set every field"
        );
        let written: serde_json::Value =
            serde_json::from_str(&serde_json::to_string(&settings).unwrap()).unwrap();
        let fixture: serde_json::Value = serde_json::from_str(FIXTURE).unwrap();
        assert_eq!(written, fixture);
    }

    #[test]
    fn stats_window_starts_shown_and_keeps_the_saved_choice() {
        let old: Settings = serde_json::from_str(WRITTEN_BEFORE).unwrap();
        assert!(old.show_stats_window);
        let page: Settings = serde_json::from_str(FIXTURE).unwrap();
        assert!(!page.saved_over(&old).show_stats_window);
    }

    #[test]
    fn a_chord_can_be_off_but_not_garbled() {
        let off = Settings {
            hotkey: " ".into(),
            ..Settings::default()
        };
        assert_eq!(off.problem(), None);
        assert_eq!(off.sanitized().hotkey, "");
        let garbled = Settings {
            hotkey: "Ctrl+Nope".into(),
            ..Settings::default()
        };
        assert!(garbled.problem().is_some());
        assert_eq!(garbled.sanitized().hotkey, DEFAULT_HOTKEY);
    }

    #[test]
    fn one_chord_cannot_open_both_boards() {
        let twice = Settings {
            hotkey: "ctrl+s".into(),
            ..Settings::default()
        };
        assert!(twice.problem().is_some());
        // As in a file from before the board had one: the planner's own stands.
        let mended = twice.sanitized();
        assert_eq!((&*mended.hotkey, &*mended.board_hotkey), ("ctrl+s", ""));
        let off = Settings {
            hotkey: String::new(),
            board_hotkey: String::new(),
            ..Settings::default()
        };
        assert_eq!(off.problem(), None);
    }

    /// A settings file as the app wrote it before the token, the capture switch, the button's
    /// switch and the unlocks pill went.
    const WRITTEN_BEFORE: &str = r#"{
  "capture_enabled": false,
  "shop_marks": false,
  "shop_fps": 12.0,
  "button_enabled": false,
  "unlocks_pill": false,
  "button_pos": { "x": 0.5, "y": 0.25 },
  "hotkey": "Ctrl+J",
  "server": { "server_url": "http://catalog.local:3000", "token": "t" }
}"#;

    /// Older settings files load: fields that went are dropped, and missing ones take their defaults.
    #[test]
    fn older_settings_files_load_and_drop_what_went() {
        let s = serde_json::from_str::<Settings>(WRITTEN_BEFORE)
            .unwrap()
            .sanitized();
        assert_eq!(
            s,
            Settings {
                shop_marks: false,
                shop_fps: 12.0,
                button_pos: Some(Spot { x: 0.5, y: 0.25 }),
                hotkey: "Ctrl+J".into(),
                server: ServerSettings {
                    server_url: "http://catalog.local:3000".into(),
                    ..ServerSettings::default()
                },
                ..Settings::default()
            }
        );
        let written = serde_json::to_string(&s).unwrap();
        for gone in ["token", "capture_enabled", "button_enabled", "unlocks_pill"] {
            assert!(!written.contains(gone), "{written}");
        }

        // Another app's settings hold nothing of ours: every field is the default.
        let other = r#"{"capture_enabled":true,"fps":2.0,"record_matches":false,
            "coach":{"server_url":"http://catalog.local:3000/","token":"t","lines":3}}"#;
        let s = serde_json::from_str::<Settings>(other).unwrap().sanitized();
        assert_eq!(s, Settings::default());
    }

    #[test]
    fn the_server_is_ours_unless_another_or_none_is_named() {
        let server = |typed: &str| {
            ServerSettings {
                server_url: typed.into(),
                ..ServerSettings::default()
            }
            .sanitized()
        };
        assert_eq!(Settings::default().server.url(), Some(DEFAULT_SERVER_URL));
        assert_eq!(server(" ").url(), Some(DEFAULT_SERVER_URL));
        assert_eq!(server(" Off ").url(), None);
        assert_eq!(
            server("http://catalog.local:3000/").url(),
            Some("http://catalog.local:3000")
        );
        // Ours typed in full isn't written down, so an update can still move it.
        assert_eq!(server(&format!("{DEFAULT_SERVER_URL}/")).server_url, "");
    }

    #[test]
    fn only_a_new_install_is_welcomed() {
        let dir = std::env::temp_dir().join(format!("tft-buddy-settings-{}", std::process::id()));
        let path = dir.join(SETTINGS_FILE);
        let new = Settings::load(&path);
        assert!(!new.welcomed);
        // Once read, a page holding an older copy can't bring it back.
        let read = Settings::default();
        assert!(new.clone().saved_over(&read).welcomed);
        // A file from before the welcome is an old install.
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(&path, WRITTEN_BEFORE).unwrap();
        assert!(Settings::load(&path).welcomed);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// The chords Settings records (src/chord.ts), one for each key a browser names with Ctrl, Alt,
    /// Shift and Win held, or `null` for a key it refuses; chord.test.ts checks the same file.
    #[test]
    fn every_chord_settings_records_is_a_shortcut_of_the_key_pressed() {
        use tauri_plugin_global_shortcut::{Modifiers, Shortcut};
        let chords: std::collections::BTreeMap<String, Option<String>> =
            serde_json::from_str(include_str!("../tests/fixtures/chords.json")).unwrap();
        let held = Modifiers::CONTROL | Modifiers::ALT | Modifiers::SHIFT | Modifiers::SUPER;
        for (code, chord) in chords {
            let Some(chord) = chord else { continue };
            let read: Shortcut = chord.parse().unwrap_or_else(|e| panic!("{chord}: {e}"));
            assert_eq!((read.mods, read.key.to_string()), (held, code), "{chord}");
        }
    }

    /// A new install reads the shop at 60 fps, as the README says.
    #[test]
    fn a_new_install_reads_the_shop_60_times_a_second() {
        let new = Settings::load(Path::new("no such settings file"));
        assert_eq!(new.shop_fps, 60.0);
        assert_eq!(new.frame_interval().as_micros(), 16_666);
        let slower = Settings {
            shop_fps: 20.0,
            ..new
        };
        assert_eq!(slower.frame_interval().as_millis(), 50);
    }

    #[test]
    fn values_are_brought_into_range() {
        let s = Settings {
            shop_fps: 1000.0,
            button_pos: Some(Spot { x: 2.0, y: -1.0 }),
            ..Settings::default()
        }
        .sanitized();
        assert_eq!(s.shop_fps, Settings::MAX_FPS);
        assert_eq!(s.button_pos, Some(Spot { x: 1.0, y: 0.0 }));
        let nan = Settings {
            button_pos: Some(Spot {
                x: f32::NAN,
                y: 0.5,
            }),
            ..Settings::default()
        }
        .sanitized();
        assert_eq!(nan.button_pos, None);
        let panel = Settings {
            panel_pos: Some(Spot { x: -0.5, y: 1.5 }),
            ..Settings::default()
        }
        .sanitized();
        assert_eq!(panel.panel_pos, Some(Spot { x: 0.0, y: 1.0 }));
        for (scale, kept) in [(0.0, 0.3), (9.0, 2.0), (f64::NAN, 0.7), (1.1, 1.1)] {
            let strip = Settings {
                strip_scale: scale,
                ..Settings::default()
            };
            assert_eq!(strip.sanitized().strip_scale, kept);
        }
    }
}
