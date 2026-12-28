//! The game's tooltip text for the planner (trait effects, roles, unlocks), kept current with
//! the live patch.
//!
//! At start it is the cached copy when there is one for the catalog's set, else the bundled
//! `data/gamedata.json`, so tooltips work offline from the first frame. A background thread then
//! downloads the current export ([`buddy_link::gamedata::metatft_url`]) at start and every few
//! hours, with `If-None-Match` so an unchanged file costs a 304. A new one is trimmed, cached and
//! put in use, and [`GAMEDATA_EVENT`] tells the windows to ask again. Nothing waits on it: a failed
//! download keeps what is in use.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};
use std::time::Duration;

use buddy_link::gamedata::{GameData, metatft_url};
use buddy_link::read_json;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter};

use crate::locks::{read, write};
use crate::status::now_ms;
use crate::threads;

/// Sent to every window when newer game text is in use.
pub const GAMEDATA_EVENT: &str = "gamedata";
pub const BUNDLED_FILE: &str = "gamedata.json";
/// How often the export is checked while the app runs.
const REFRESH_EVERY: Duration = Duration::from_secs(6 * 60 * 60);
/// The export is about 1.3 MB; anything far bigger isn't it.
const MAX_BYTES: u64 = 32 * 1024 * 1024;

/// The trimmed form's version. A cache in an older one is ignored, and its ETag with it, so the
/// next download fills the fields it lacks instead of being answered 304.
const CACHE_FORMAT: u32 = 2;

/// What the cache file holds.
#[derive(Serialize, Deserialize)]
struct Cached {
    #[serde(default)]
    format: u32,
    etag: Option<String>,
    data: GameData,
}

pub struct GameDataStore {
    set: u32,
    cache_path: PathBuf,
    current: RwLock<Option<Arc<GameData>>>,
    etag: RwLock<Option<String>>,
}

impl GameDataStore {
    /// The cached text for `set`, else the bundled file's, else none (tooltips then show names only).
    pub fn load(set: u32, cache_dir: &Path, bundled: Option<&Path>) -> Arc<Self> {
        let cache_path = cache_dir.join(format!("gamedata-set{set}.json"));
        let cached = read_json::<Cached>(&cache_path, "game text")
            .filter(|c| c.data.set == set && c.format == CACHE_FORMAT);
        let (data, etag) = match cached {
            Some(c) => (Some(c.data), c.etag),
            None => (
                bundled
                    .and_then(|p| read_json::<GameData>(p, "game text"))
                    .filter(|d| d.set == set),
                None,
            ),
        };
        match &data {
            Some(d) => log::info!(
                "game text: set {} {} from {}",
                d.set,
                d.release.as_deref().unwrap_or("?"),
                if etag.is_some() {
                    "the cache"
                } else {
                    "the bundle"
                }
            ),
            None => log::warn!("game text: none for set {set}; tooltips show names only"),
        }
        Arc::new(Self {
            set,
            cache_path,
            current: RwLock::new(data.map(Arc::new)),
            etag: RwLock::new(etag),
        })
    }

    pub fn current(&self) -> Option<Arc<GameData>> {
        read(&self.current).clone()
    }

    /// Checks for newer text now and then every few hours, on its own thread.
    pub fn refresh_in_background(self: &Arc<Self>, app: AppHandle) {
        let store = self.clone();
        threads::spawn("buddy-gamedata", "the game text refresh", move || {
            let agent = crate::http::agent();
            loop {
                match store.refresh(&agent) {
                    Ok(true) => {
                        let _ = app.emit(GAMEDATA_EVENT, ());
                    }
                    Ok(false) => {}
                    Err(e) => log::warn!("game text: couldn't refresh: {e}"),
                }
                std::thread::sleep(REFRESH_EVERY);
            }
        });
    }

    /// Whether newer text was put in use.
    fn refresh(&self, agent: &ureq::Agent) -> Result<bool, String> {
        let url = metatft_url(self.set);
        let etag = read(&self.etag).clone();
        let mut request = agent.get(&url);
        if let Some(tag) = &etag {
            request = request.header("If-None-Match", tag);
        }
        let response = request
            .config()
            .http_status_as_error(false)
            .build()
            .call()
            .map_err(|e| e.to_string())?;
        match response.status().as_u16() {
            304 => return Ok(false),
            200 => {}
            s => return Err(format!("{url} answered {s}")),
        }
        let new_etag = response
            .headers()
            .get("etag")
            .and_then(|v| v.to_str().ok())
            .map(str::to_owned);
        let body = crate::http::read_capped(response, MAX_BYTES, "game data")?;
        let body =
            String::from_utf8(body).map_err(|_| "stream did not contain valid UTF-8".to_owned())?;
        let data = GameData::from_metatft(&body, self.set, now_ms())?;
        *write(&self.etag) = new_etag.clone();
        let changed = self.current().is_none_or(|cur| !same_text(&cur, &data));
        let cached = Cached {
            format: CACHE_FORMAT,
            etag: new_etag,
            data,
        };
        if let Err(e) = store(&self.cache_path, &cached) {
            log::warn!("game text: couldn't cache: {e}");
        }
        if changed {
            log::info!(
                "game text: now {}",
                cached.data.release.as_deref().unwrap_or("?")
            );
            *write(&self.current) = Some(Arc::new(cached.data));
        }
        Ok(changed)
    }
}

/// The same text, whenever it was downloaded.
fn same_text(a: &GameData, b: &GameData) -> bool {
    a.release == b.release && a.roles == b.roles && a.traits == b.traits && a.units == b.units
}

#[tauri::command]
pub fn planner_gamedata(store: tauri::State<'_, Arc<GameDataStore>>) -> Option<Arc<GameData>> {
    store.current()
}

/// Writes the file whole or not at all.
fn store(path: &Path, cached: &Cached) -> io::Result<()> {
    buddy_link::write_atomic(path, &serde_json::to_vec(cached).map_err(io::Error::other)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn data(set: u32, release: &str) -> GameData {
        GameData {
            set,
            release: Some(release.into()),
            source: "metatft".into(),
            fetched_ms: 1,
            roles: Default::default(),
            traits: vec![],
            units: vec![],
        }
    }

    fn temp_dir(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("buddy-gamedata-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn the_cache_wins_over_the_bundle_for_the_same_set() {
        let dir = temp_dir("cache");
        let bundled = dir.join(BUNDLED_FILE);
        fs::write(&bundled, serde_json::to_vec(&data(19, "bundled")).unwrap()).unwrap();
        let s = GameDataStore::load(19, &dir, Some(&bundled));
        assert_eq!(s.current().unwrap().release.as_deref(), Some("bundled"));

        let cached = Cached {
            format: CACHE_FORMAT,
            etag: Some("x".into()),
            data: data(19, "cached"),
        };
        store(&dir.join("gamedata-set19.json"), &cached).unwrap();
        let s = GameDataStore::load(19, &dir, Some(&bundled));
        assert_eq!(s.current().unwrap().release.as_deref(), Some("cached"));

        // An older cache format is ignored, ETag and all.
        let old = Cached {
            format: CACHE_FORMAT - 1,
            ..cached
        };
        store(&dir.join("gamedata-set19.json"), &old).unwrap();
        let s = GameDataStore::load(19, &dir, Some(&bundled));
        assert_eq!(s.current().unwrap().release.as_deref(), Some("bundled"));
        assert!(s.etag.read().unwrap().is_none());
    }

    #[test]
    fn another_sets_text_is_not_used() {
        let dir = temp_dir("set");
        let bundled = dir.join(BUNDLED_FILE);
        fs::write(&bundled, serde_json::to_vec(&data(18, "old")).unwrap()).unwrap();
        assert!(
            GameDataStore::load(19, &dir, Some(&bundled))
                .current()
                .is_none()
        );
    }

    #[test]
    fn a_new_download_time_alone_is_no_change() {
        let mut b = data(19, "r");
        b.fetched_ms = 99;
        assert!(same_text(&data(19, "r"), &b));
        assert!(!same_text(&data(19, "r"), &data(19, "s")));
    }
}
