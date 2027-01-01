//! The game's tooltip text for the planner (trait and item effects, roles, unlocks), kept current with
//! the live patch.
//!
//! At start it is the cached copy for the catalog's set or the bundled `data/gamedata.json`, whichever
//! was downloaded later, so tooltips work offline from the first frame. A background thread then
//! downloads [`METATFT`]'s current export at start and every few hours, with `If-None-Match` so an
//! unchanged file costs a 304. A new one is trimmed, cached and put in use, and the windows are told to
//! ask again. Nothing waits on it: a failed download keeps what is in use.

use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};
use std::time::Duration;

use buddy_link::gamedata::{GameData, METATFT, metatft_path};
use buddy_link::{Client, Fetched, Limits};
use buddy_system::{now_ms, read_json, write_json};
use serde::{Deserialize, Serialize};

use crate::data::refresh::{Pace, Refresher};
use crate::locks::{read, write};

pub const BUNDLED_FILE: &str = "gamedata.json";
/// How often the export is checked while the app runs.
const PACE: Pace = Pace::every(Duration::from_secs(6 * 60 * 60));
/// For a download: the export is about 1.3 MB.
const LIMITS: Limits = Limits::within(Duration::from_secs(60));

/// The trimmed form's version. A cache in an older one is ignored, and its ETag with it, so the
/// next download fills the fields it lacks instead of being answered 304.
const CACHE_FORMAT: u32 = 3;

/// What the cache file holds.
#[derive(Serialize, Deserialize)]
struct Cached {
    #[serde(default)]
    format: u32,
    etag: Option<String>,
    data: GameData,
}

impl Cached {
    /// The copy at `path`, when it is for `set`.
    fn load(path: &Path, set: u32) -> Option<Self> {
        read_json::<Self>(path, "game text")
            .filter(|c| c.data.set == set && c.format == CACHE_FORMAT)
    }
}

/// The text in use.
struct InUse {
    text: Arc<GameData>,
    /// What to ask for a newer one by; `None` for the bundle's.
    etag: Option<String>,
}

pub struct GameDataStore {
    set: u32,
    cache_path: PathBuf,
    current: RwLock<Option<InUse>>,
}

impl GameDataStore {
    /// The cached or the bundled text for `set`, whichever is newer: an update can bring newer text
    /// than the last download. Without either, tooltips show names only.
    pub fn load(set: u32, cache_dir: &Path, bundled: Option<&Path>) -> Arc<Self> {
        let cache_path = cache_dir.join(format!("gamedata-set{set}.json"));
        let cached = Cached::load(&cache_path, set).map(|c| ("the cache", c.data, c.etag));
        let bundled = bundled
            .and_then(|path| read_json::<GameData>(path, "game text"))
            .filter(|text| text.set == set)
            .map(|text| ("the bundle", text, None));
        // The last of equals: the cached one has an ETag.
        let newest = bundled
            .into_iter()
            .chain(cached)
            .max_by_key(|(_, text, _)| text.fetched_ms);
        match &newest {
            Some((origin, text, _)) => {
                log::info!("game text: set {set} {} from {origin}", release(text));
            }
            None => log::warn!("game text: none for set {set}; tooltips show names only"),
        }
        let in_use = newest.map(|(_, text, etag)| InUse {
            text: Arc::new(text),
            etag,
        });
        Arc::new(Self {
            set,
            cache_path,
            current: RwLock::new(in_use),
        })
    }

    pub fn current(&self) -> Option<Arc<GameData>> {
        Some(read(&self.current).as_ref()?.text.clone())
    }

    /// Checks for newer text now and then every few hours, on its own thread. `on_change` runs when
    /// some was put in use.
    pub fn refresh_in_background(self: &Arc<Self>, on_change: impl Fn() + Send + 'static) {
        let client = Client::new(METATFT).expect("METATFT is a server's URL");
        self.keep_current(client, PACE, on_change);
    }

    fn keep_current(
        self: &Arc<Self>,
        client: Client,
        pace: Pace,
        on_change: impl Fn() + Send + 'static,
    ) {
        let store = self.clone();
        let refresh = move || {
            let asked = store.refresh(&client);
            match &asked {
                Ok(true) => on_change(),
                Ok(false) => {}
                Err(e) => log::warn!("game text: couldn't refresh: {e}"),
            }
            asked.is_ok()
        };
        let refresher = Refresher::default();
        refresher.start("buddy-gamedata", "the game text refresh", pace, refresh);
        refresher.wake();
    }

    /// Asks `client`'s host for newer text than the one in use. Whether any was put in use.
    fn refresh(&self, client: &Client) -> Result<bool, String> {
        let etag = read(&self.current).as_ref().and_then(|c| c.etag.clone());
        let answer = client
            .newer_file(&metatft_path(self.set), etag.as_deref(), LIMITS)
            .map_err(|e| e.to_string())?;
        let Fetched::New { value, etag } = answer else {
            return Ok(false);
        };
        let cached = Cached {
            format: CACHE_FORMAT,
            etag,
            data: GameData::from_metatft(&value, self.set, now_ms())?,
        };
        if let Err(e) = write_json(&self.cache_path, &cached) {
            log::warn!("game text: couldn't cache: {e}");
        }
        let before = self.current();
        let is_news = !before.is_some_and(|before| same_text(&before, &cached.data));
        if is_news {
            log::info!("game text: now {}", release(&cached.data));
        }
        *write(&self.current) = Some(InUse {
            text: Arc::new(cached.data),
            etag: cached.etag,
        });
        Ok(is_news)
    }
}

/// The game build it describes, for the log.
fn release(text: &GameData) -> &str {
    text.release.as_deref().unwrap_or("?")
}

/// The same text, whenever it was downloaded.
fn same_text(a: &GameData, b: &GameData) -> bool {
    let fetched_ms = a.fetched_ms;
    *a == GameData {
        fetched_ms,
        ..b.clone()
    }
}

#[tauri::command]
pub fn planner_gamedata(store: tauri::State<'_, Arc<GameDataStore>>) -> Option<Arc<GameData>> {
    store.current()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::testing::{TempDir, answer, serve};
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
            items: vec![],
        }
    }

    #[test]
    fn the_cache_wins_over_the_bundle_for_the_same_set() {
        let dir = TempDir::new("gamedata-cache");
        let bundled = dir.join(BUNDLED_FILE);
        fs::write(&bundled, serde_json::to_vec(&data(19, "bundled")).unwrap()).unwrap();
        let s = GameDataStore::load(19, &dir, Some(&bundled));
        assert_eq!(s.current().unwrap().release.as_deref(), Some("bundled"));

        let cached = Cached {
            format: CACHE_FORMAT,
            etag: Some("x".into()),
            data: data(19, "cached"),
        };
        write_json(&dir.join("gamedata-set19.json"), &cached).unwrap();
        let s = GameDataStore::load(19, &dir, Some(&bundled));
        assert_eq!(s.current().unwrap().release.as_deref(), Some("cached"));

        // An older cache format is ignored, ETag and all.
        let old = Cached {
            format: CACHE_FORMAT - 1,
            ..cached
        };
        write_json(&dir.join("gamedata-set19.json"), &old).unwrap();
        let s = GameDataStore::load(19, &dir, Some(&bundled));
        assert_eq!(s.current().unwrap().release.as_deref(), Some("bundled"));
        assert_eq!(s.refresh(&host("new", "x")), Ok(true));
    }

    #[test]
    fn a_bundle_newer_than_the_cache_is_used_and_the_caches_etag_isnt() {
        let dir = TempDir::new("gamedata-newer-bundle");
        let store = GameDataStore::load(19, &dir, None);
        store.refresh(&host("cached", r#""1""#)).unwrap();
        let mut update = data(19, "update");
        update.fetched_ms = now_ms() + 1;
        let bundled = dir.join(BUNDLED_FILE);
        write_json(&bundled, &update).unwrap();
        let store = GameDataStore::load(19, &dir, Some(&bundled));
        let release = |s: &GameDataStore| s.current().and_then(|d| d.release.clone());
        assert_eq!(release(&store).as_deref(), Some("update"));
        // The live text, though the cache holds it already.
        assert_eq!(store.refresh(&host("cached", r#""1""#)), Ok(true));
        assert_eq!(release(&store).as_deref(), Some("cached"));
    }

    #[test]
    fn a_host_not_reached_at_start_is_asked_again_soon() {
        let dir = TempDir::new("gamedata-retry");
        let store = GameDataStore::load(19, &dir, None);
        let asks = std::cell::Cell::new(0);
        let url = serve(move |_| match asks.replace(asks.get() + 1) {
            0 => answer("500 Internal Server Error", "", b""),
            _ => answer("200 OK", "", export("live").as_bytes()),
        });
        let soon = PACE.retrying_after(Duration::ZERO);
        let (changed, changes) = std::sync::mpsc::channel();
        let client = Client::new(&url).unwrap();
        store.keep_current(client, soon, move || changed.send(()).unwrap());
        assert!(changes.recv_timeout(Duration::from_secs(10)).is_ok());
    }

    #[test]
    fn another_sets_text_is_not_used() {
        let dir = TempDir::new("gamedata-set");
        let bundled = dir.join(BUNDLED_FILE);
        fs::write(&bundled, serde_json::to_vec(&data(18, "old")).unwrap()).unwrap();
        assert!(
            GameDataStore::load(19, &dir, Some(&bundled))
                .current()
                .is_none()
        );
    }

    fn export(release: &str) -> String {
        format!(
            r#"{{ "_metadata": {{ "set": "TFTSet19", "release": "{release}" }},
                 "traits": [{{ "apiName": "T" }}], "units": [{{ "apiName": "U" }}] }}"#
        )
    }

    /// A host with an export of this release, which answers 304 to whoever has its ETag.
    fn host(release: &str, etag: &'static str) -> Client {
        let export = export(release);
        let url = serve(move |request| {
            let known = format!("if-none-match: {etag}");
            let (status, body) = if request.iter().any(|h| h.eq_ignore_ascii_case(&known)) {
                ("304 Not Modified", "")
            } else {
                ("200 OK", &*export)
            };
            answer(status, &format!("etag: {etag}\r\n"), body.as_bytes())
        });
        Client::new(&url).unwrap()
    }

    #[test]
    fn a_newer_export_is_put_in_use_and_kept_with_its_etag() {
        let dir = TempDir::new("gamedata-refresh");
        let store = GameDataStore::load(19, &dir, None);
        let release = |s: &GameDataStore| s.current().and_then(|d| d.release.clone());
        assert_eq!(store.refresh(&host("first", r#""1""#)), Ok(true));
        assert_eq!(release(&store).as_deref(), Some("first"));
        // The next start has it, and its ETag.
        let store = GameDataStore::load(19, &dir, None);
        assert_eq!(release(&store).as_deref(), Some("first"));
        assert_eq!(store.refresh(&host("unchanged", r#""1""#)), Ok(false));
        assert_eq!(release(&store).as_deref(), Some("first"));
        // The same text under another ETag is no news.
        assert_eq!(store.refresh(&host("first", r#""2""#)), Ok(false));
        assert_eq!(store.refresh(&host("second", r#""3""#)), Ok(true));
        assert_eq!(release(&store).as_deref(), Some("second"));
    }
}
