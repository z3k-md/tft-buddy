//! The set pack in use: every unit, trait and item with its Riot id, name and icon.
//!
//! At startup the pack comes from the newer of the cache (the last pack the server sent, if any)
//! and the bundled `data/setpack.json`, compiled into the app
//! ([`SetPack::bundled`]). The server is then asked for a newer one, and when it can't be reached
//! the app keeps what it has. Each pack put to use has its icons fetched into the [`ArtCache`].

use std::path::Path;
use std::sync::{Arc, Mutex};

use buddy_link::{Cache, Cached, Client, LinkError};
use buddy_set::SetPack;

use crate::data::art::{ArtCache, ArtManifest};
use crate::latest::Latest;
use crate::locks::lock;
use crate::settings::ServerSettings;

pub struct SetPacks {
    cache: Cache<SetPack>,
    art: Arc<ArtCache>,
    current: Mutex<Arc<SetPack>>,
    /// The background refresh, by the server it asks.
    refreshing: Arc<Latest<Client>>,
}

impl SetPacks {
    /// Puts the best pack to use: the cached one in `cache_dir` or the `bundled` one, whichever is
    /// newer.
    pub fn load(cache_dir: &Path, bundled: SetPack, art: Arc<ArtCache>) -> Arc<Self> {
        let cache = Cache::new(cache_dir);
        let best = pick(cache.load(), bundled);
        log::info!(
            "set pack {} ({}), {} units, from {}",
            best.pack.set,
            best.pack.version,
            best.pack.units.len(),
            best.origin
        );
        let pack = Arc::new(best.pack);
        art.fetch_in_background(pack.clone());
        Arc::new(Self {
            cache,
            art,
            current: Mutex::new(pack),
            refreshing: Arc::default(),
        })
    }

    pub fn pack(&self) -> Arc<SetPack> {
        lock(&self.current).clone()
    }

    /// Asks the server for a newer pack than the cached one and puts it to use when it is
    /// newer than the pack in use. Blocks on the network.
    fn refresh(&self, client: &Client) -> Result<(), LinkError> {
        let (cached, updated) = self.cache.refresh(client)?;
        let current = self.pack();
        if cached.pack.newer_than(&current) {
            log::info!(
                "set pack {} ({}), {} units, from the server",
                cached.pack.set,
                cached.pack.version,
                cached.pack.units.len()
            );
            let pack = Arc::new(cached.pack);
            self.art.fetch_in_background(pack.clone());
            *lock(&self.current) = pack;
        } else if updated {
            log::info!("the server's set pack is no newer than the one in use; keeping it");
        }
        Ok(())
    }

    /// Asks the server in `settings` for a newer pack, on a thread of its own; one named while another
    /// is asked is asked after it. With the server off, or not to be reached, the pack in use stays.
    pub fn refresh_from(self: &Arc<Self>, settings: &ServerSettings) {
        let Some(url) = settings.url() else {
            log::info!("set pack: the server is off; using the bundled catalog");
            return;
        };
        let client = match Client::new(url) {
            Ok(client) => client,
            Err(e) => {
                log::warn!("set pack: no server to ask: {e}");
                return;
            }
        };
        let packs = self.clone();
        let refresh = move |client| match packs.refresh(&client) {
            Ok(()) => {}
            Err(e) if e.is_unreachable() => {
                log::info!("set pack: the server isn't reachable ({e}); keeping ours");
            }
            Err(e) => log::warn!("set pack: {e}"),
        };
        self.refreshing.run("buddy-setpack", client, refresh);
    }

    /// Settings were saved: a new server is asked for its pack.
    pub fn settings_changed(self: &Arc<Self>, old: &ServerSettings, new: &ServerSettings) {
        if old.server_url != new.server_url {
            self.refresh_from(new);
        }
    }
}

/// Each unit of the set pack in use with its name, cost and icon, and each trait with its icon (a
/// cached file or its URL). Asked again after each `art` event.
#[tauri::command]
pub fn art_manifest(packs: tauri::State<'_, Arc<SetPacks>>) -> ArtManifest {
    packs.art.manifest(&packs.pack())
}

/// A pack to put to use, and where it came from.
struct Picked {
    pack: SetPack,
    origin: &'static str,
}

/// The cached pack only when it is newer than the bundled one.
fn pick(cached: Option<Cached<SetPack>>, bundled: SetPack) -> Picked {
    match cached {
        Some(c) if c.pack.newer_than(&bundled) => Picked {
            pack: c.pack,
            origin: "the cache",
        },
        _ => Picked {
            pack: bundled,
            origin: "the bundled catalog",
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::testing::{TempDir, answer, serve};

    fn fixture(generated_ms: u64) -> SetPack {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../crates/link/tests/fixtures/setpack.json"
        );
        let mut pack: SetPack =
            serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        pack.generated_ms = generated_ms;
        pack
    }

    /// Without icons, so the art cache has nothing to download.
    fn bare(generated_ms: u64) -> SetPack {
        let mut pack = fixture(generated_ms);
        pack.units.iter_mut().for_each(|u| u.icon = None);
        pack.traits.iter_mut().for_each(|t| t.icon = None);
        pack.items.iter_mut().for_each(|i| i.icon = None);
        pack
    }

    /// A server with this pack.
    fn sending(pack: &SetPack) -> Client {
        let body = serde_json::to_vec(pack).unwrap();
        Client::new(&serve(move |_| answer("200 OK", "", &body))).unwrap()
    }

    fn cached(pack: SetPack) -> Cached<SetPack> {
        Cached {
            server: None,
            route: None,
            etag: None,
            fetched_ms: 5,
            pack,
        }
    }

    #[test]
    fn the_cache_overrides_the_bundle_only_when_newer() {
        let best = pick(Some(cached(fixture(20))), fixture(10));
        assert_eq!((best.origin, best.pack.generated_ms), ("the cache", 20));
        let best = pick(Some(cached(fixture(10))), fixture(10));
        assert_eq!(best.origin, "the bundled catalog");
        let best = pick(Some(cached(fixture(5))), fixture(10));
        assert_eq!(best.origin, "the bundled catalog");
        assert_eq!(pick(None, fixture(1)).origin, "the bundled catalog");
    }

    #[test]
    fn a_pack_for_an_earlier_set_never_replaces_a_later_one() {
        let set = |set, generated_ms| SetPack {
            set,
            ..fixture(generated_ms)
        };
        // A cache from the last set, rebuilt after this build's pack for the next set.
        let best = pick(Some(cached(set(19, 20))), set(20, 10));
        assert_eq!((best.origin, best.pack.set), ("the bundled catalog", 20));
        // A pack for the next set replaces this one's, even if built earlier.
        assert!(set(21, 5).newer_than(&set(20, 10)));
        assert!(!set(19, 30).newer_than(&set(20, 10)));
        assert!(set(20, 11).newer_than(&set(20, 10)));
    }

    #[test]
    fn a_server_with_an_older_pack_doesnt_take_the_newer_one_from_the_next_start() {
        let dir = TempDir::new("setpacks-older");
        let start = || {
            let art = Arc::new(ArtCache::new(dir.join("art"), || ()));
            SetPacks::load(&dir, bare(10), art)
        };
        Cache::new(&dir).store(&cached(bare(20))).unwrap();
        let packs = start();
        packs.refresh(&sending(&bare(5))).unwrap();
        assert_eq!(packs.pack().generated_ms, 20);
        assert_eq!(start().pack().generated_ms, 20);
    }

    #[test]
    fn the_servers_pack_is_put_to_use_when_newer_than_the_bundled_one() {
        for (sent, used) in [(6, 7), (8, 8)] {
            let dir = TempDir::new("setpacks");
            let art = Arc::new(ArtCache::new(dir.join("art"), || ()));
            let packs = SetPacks::load(&dir, bare(7), art);
            assert_eq!(packs.pack().generated_ms, 7);
            packs.refresh(&sending(&bare(sent))).unwrap();
            assert_eq!(packs.pack().generated_ms, used);
        }
    }
}
