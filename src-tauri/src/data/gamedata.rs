//! The game's tooltip text for the planner (trait and item effects, roles, unlocks), kept current with
//! the live patch.
//!
//! At start it is the cached copy when there is one for the catalog's set, else the bundled
//! `data/gamedata.json`, so tooltips work offline from the first frame. A background thread then
//! downloads [`METATFT`]'s current export at start and every few hours, with `If-None-Match` so an
//! unchanged file costs a 304. A new one is trimmed, cached and put in use, and [`GAMEDATA_EVENT`]
//! tells the windows to ask again. Nothing waits on it: a failed download keeps what is in use.

use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};
use std::time::Duration;

use buddy_link::client::Fetched;
use buddy_link::gamedata::{GameData, METATFT, metatft_path};
use buddy_link::{Client, read_json, write_json};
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
/// For a download: the export is about 1.3 MB.
const TIMEOUT: Duration = Duration::from_secs(20);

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

pub struct GameDataStore {
    set: u32,
    cache_path: PathBuf,
    current: RwLock<Option<Arc<GameData>>>,
}

impl GameDataStore {
    /// The cached text for `set`, else the bundled file's, else none (tooltips then show names only).
    pub fn load(set: u32, cache_dir: &Path, bundled: Option<&Path>) -> Arc<Self> {
        let cache_path = cache_dir.join(format!("gamedata-set{set}.json"));
        let (data, origin) = match Cached::load(&cache_path, set) {
            Some(cached) => (Some(cached.data), "the cache"),
            None => {
                let bundled = bundled.and_then(|p| read_json::<GameData>(p, "game text"));
                (bundled.filter(|d| d.set == set), "the bundle")
            }
        };
        match &data {
            Some(d) => log::info!(
                "game text: set {} {} from {origin}",
                d.set,
                d.release.as_deref().unwrap_or("?"),
            ),
            None => log::warn!("game text: none for set {set}; tooltips show names only"),
        }
        Arc::new(Self {
            set,
            cache_path,
            current: RwLock::new(data.map(Arc::new)),
        })
    }

    pub fn current(&self) -> Option<Arc<GameData>> {
        read(&self.current).clone()
    }

    /// Checks for newer text now and then every few hours, on its own thread.
    pub fn refresh_in_background(self: &Arc<Self>, app: AppHandle) {
        let store = self.clone();
        threads::spawn("buddy-gamedata", "the game text refresh", move || {
            let client = Client::new(METATFT).expect("METATFT is a server's URL");
            loop {
                match store.refresh(&client) {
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

    /// Asks `client`'s host for newer text than the cached copy. Whether any was put in use.
    fn refresh(&self, client: &Client) -> Result<bool, String> {
        let etag = Cached::load(&self.cache_path, self.set).and_then(|c| c.etag);
        let answer = client
            .file(&metatft_path(self.set), etag.as_deref(), TIMEOUT)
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
        let data = cached.data;
        if self.current().is_some_and(|cur| same_text(&cur, &data)) {
            return Ok(false);
        }
        log::info!("game text: now {}", data.release.as_deref().unwrap_or("?"));
        *write(&self.current) = Some(Arc::new(data));
        Ok(true)
    }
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
    use std::fs;
    use std::io::{BufRead, BufReader, Write};
    use std::net::TcpListener;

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

    /// A host with an export of this release, which answers 304 to whoever has its ETag.
    fn host(release: &str, etag: &'static str) -> Client {
        let export = format!(
            r#"{{ "_metadata": {{ "set": "TFTSet19", "release": "{release}" }},
                 "traits": [{{ "apiName": "T" }}], "units": [{{ "apiName": "U" }}] }}"#
        );
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let client = Client::new(&listener.local_addr().unwrap().to_string()).unwrap();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                let request: Vec<String> = BufReader::new(stream.try_clone().unwrap())
                    .lines()
                    .map_while(Result::ok)
                    .take_while(|line| !line.is_empty())
                    .collect();
                let known = format!("if-none-match: {etag}");
                let (status, body) = if request.iter().any(|h| h.eq_ignore_ascii_case(&known)) {
                    ("304 Not Modified", "")
                } else {
                    ("200 OK", &*export)
                };
                let length = body.len();
                let _ = write!(
                    stream,
                    "HTTP/1.1 {status}\r\netag: {etag}\r\ncontent-length: {length}\r\nconnection: close\r\n\r\n{body}"
                );
            }
        });
        client
    }

    #[test]
    fn a_newer_export_is_put_in_use_and_kept_with_its_etag() {
        let dir = temp_dir("refresh");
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
