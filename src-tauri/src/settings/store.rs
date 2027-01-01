//! The settings in use, and the file they're saved in.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, RwLock};

use crate::locks::{lock, read, write};
use crate::settings::Settings;

pub struct SettingsStore {
    path: PathBuf,
    in_use: RwLock<Settings>,
    /// The file is there but couldn't be read, and nothing has been written over it yet. Held by
    /// whoever changes or saves the settings, so changes take turns: none loses another's field, and
    /// two saves never write the file at once.
    damaged: Mutex<bool>,
}

impl SettingsStore {
    /// The settings in `path`, or the defaults when it's missing, as for a new install, or damaged.
    pub fn open(path: PathBuf) -> Self {
        let (settings, damaged) = match read_file(&path) {
            Ok(settings) => (settings, false),
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                let new = Settings {
                    welcomed: false,
                    ..Settings::default()
                };
                (new, false)
            }
            Err(e) => {
                log::warn!("settings {}: {e}; using defaults", path.display());
                (Settings::default(), true)
            }
        };
        Self {
            path,
            in_use: RwLock::new(settings.sanitized()),
            damaged: Mutex::new(damaged),
        }
    }

    /// The defaults are in use because the file couldn't be read. Until the next save.
    pub fn is_damaged(&self) -> bool {
        *lock(&self.damaged)
    }

    pub fn get(&self) -> Settings {
        read(&self.in_use).clone()
    }

    /// Makes `change` to the settings in use, saves them, and returns them before and after. A
    /// failed save changes nothing.
    pub fn update(&self, change: impl FnOnce(&mut Settings)) -> io::Result<(Settings, Settings)> {
        let mut damaged = lock(&self.damaged);
        let old = self.get();
        let mut new = old.clone();
        change(&mut new);
        self.write_file(&new, &mut damaged)?;
        *write(&self.in_use) = new.clone();
        Ok((old, new))
    }

    /// Makes `change` to the settings in use without saving them ([`SettingsStore::save`] does,
    /// later).
    pub fn update_unsaved(&self, change: impl FnOnce(&mut Settings)) {
        let _turn = lock(&self.damaged);
        let mut new = self.get();
        change(&mut new);
        *write(&self.in_use) = new;
    }

    /// Saves the settings in use.
    pub fn save(&self) -> io::Result<()> {
        let mut damaged = lock(&self.damaged);
        self.write_file(&self.get(), &mut damaged)
    }

    /// Writes whole or not at all, so a crash mid-write never leaves half a file. A damaged file is
    /// kept beside it first, or nothing is written.
    fn write_file(&self, settings: &Settings, damaged: &mut bool) -> io::Result<()> {
        if *damaged {
            let mut kept = self.path.clone().into_os_string();
            kept.push(".damaged");
            fs::copy(&self.path, kept)?;
        }
        buddy_system::write_atomic(&self.path, &serde_json::to_vec_pretty(settings)?)?;
        *damaged = false;
        Ok(())
    }
}

fn read_file(path: &Path) -> io::Result<Settings> {
    Ok(serde_json::from_slice(&fs::read(path)?)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::testing::TempDir;
    use crate::settings::SETTINGS_FILE;

    #[test]
    fn a_change_is_saved_and_a_failed_save_changes_nothing() {
        let dir = TempDir::new("settings-update");
        let path = dir.join(SETTINGS_FILE);
        let store = SettingsStore::open(path.clone());
        store.update_unsaved(|s| s.shop_fps = 20.0);
        let (old, new) = store.update(|s| s.hotkey = "Alt+P".into()).unwrap();
        assert_eq!((old.shop_fps, &*old.hotkey), (20.0, "Ctrl+H"));
        assert_eq!((new.shop_fps, &*new.hotkey), (20.0, "Alt+P"));
        assert_eq!(store.get(), new);
        assert_eq!(SettingsStore::open(path).get(), new);

        fs::write(dir.join("file"), b"").unwrap();
        let stuck = SettingsStore::open(dir.join("file").join(SETTINGS_FILE));
        let before = stuck.get();
        assert!(stuck.update(|s| s.shop_marks = false).is_err());
        assert_eq!(stuck.get(), before);
    }

    #[test]
    fn only_a_missing_file_is_a_new_install() {
        let dir = TempDir::new("settings-new");
        let path = dir.join(SETTINGS_FILE);
        let found = || {
            let store = SettingsStore::open(path.clone());
            (store.get().welcomed, store.is_damaged())
        };
        assert_eq!(found(), (false, false));
        // From before the welcome.
        fs::write(&path, "{}").unwrap();
        assert_eq!(found(), (true, false));
        fs::write(&path, r#"{"shop_fps": "#).unwrap();
        assert_eq!(found(), (true, true));
    }

    #[test]
    fn a_damaged_file_is_kept_before_anything_is_written_over_it() {
        let dir = TempDir::new("settings-damaged");
        let (path, kept) = (dir.join(SETTINGS_FILE), dir.join("settings.json.damaged"));
        let damaged = r#"{"start_with_windows": false, "#;
        fs::write(&path, damaged).unwrap();
        let store = SettingsStore::open(path.clone());
        let text = |path| fs::read_to_string(path).unwrap();
        assert_eq!(text(&path), damaged, "nothing to save yet");

        // Where it would be kept, there's no room for it.
        fs::create_dir(&kept).unwrap();
        assert!(store.save().is_err());
        assert_eq!(text(&path), damaged);

        fs::remove_dir(&kept).unwrap();
        store.save().unwrap();
        store.save().unwrap();
        assert_eq!(text(&kept), damaged);
        assert!(!store.is_damaged());
        assert!(!SettingsStore::open(path).is_damaged());
    }
}
