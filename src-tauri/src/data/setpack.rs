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

pub struct SetPacks {
    cache: Cache<SetPack>,
    art: Arc<ArtCache>,
    current: Mutex<Arc<SetPack>>,
    /// The background refresh, by the server it asks.
    refreshing: Arc<Latest<Client>>,
}

impl SetPacks {
    /// Puts the best pack to use: the cached one in `cache_dir` or the `bundled` one, whichever is
    /// [`newer`].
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

    fn install(&self, pack: SetPack) {
        let pack = Arc::new(pack);
        self.art.fetch_in_background(pack.clone());
        *lock(&self.current) = pack;
    }

    /// Asks the server for a newer pack than the cached one and puts it to use when it is
    /// [`newer`] than the pack in use. Blocks on the network.
    pub fn refresh(&self, client: &Client) -> Result<(), LinkError> {
        let (cached, updated) = self.cache.refresh(client, self.cache.load())?;
        let current = self.pack();
        if newer(&cached.pack, &current) {
            log::info!(
                "set pack {} ({}), {} units, from the server",
                cached.pack.set,
                cached.pack.version,
                cached.pack.units.len()
            );
            self.install(cached.pack);
        } else if updated {
            log::info!("the server's set pack is no newer than the one in use; keeping it");
        }
        Ok(())
    }

    /// [`SetPacks::refresh`] on its own thread; a server named while another is asked is asked
    /// after it. An unreachable server is only logged: the pack in use stays.
    pub fn refresh_in_background(self: &Arc<Self>, client: Client) {
        let packs = self.clone();
        self.refreshing.run("buddy-setpack", client, move |client| {
            match packs.refresh(&client) {
                Ok(()) => {}
                Err(e) if e.is_unreachable() => {
                    log::info!("set pack: the server isn't reachable ({e}); keeping ours");
                }
                Err(e) => log::warn!("set pack: {e}"),
            }
        });
    }
}

/// Asks the server in `settings` for a newer pack, in the background. With the server off the
/// bundled catalog is all there is. A URL that can't be a server is only logged.
pub fn refresh_from(packs: &Arc<SetPacks>, settings: &crate::settings::ServerSettings) {
    let Some(url) = settings.url() else {
        log::info!("set pack: the server is off; using the bundled catalog");
        return;
    };
    match Client::new(url) {
        Ok(client) => packs.refresh_in_background(client),
        Err(e) => log::warn!("set pack: no server to ask: {e}"),
    }
}

/// Settings were saved: a new server is asked for its pack.
pub fn settings_changed(
    packs: &Arc<SetPacks>,
    old: &crate::settings::ServerSettings,
    new: &crate::settings::ServerSettings,
) {
    if old.server_url != new.server_url {
        refresh_from(packs, new);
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

/// Whether `pack` should replace `than`: it is for a later set, or for the same set and built
/// later. A pack for an earlier set never replaces one for a later set, however recently it was
/// built, so a server still on the last set can't undo an update that brought the next one.
fn newer(pack: &SetPack, than: &SetPack) -> bool {
    (pack.set, pack.generated_ms) > (than.set, than.generated_ms)
}

/// The cached pack only when it is [`newer`] than the bundled one.
fn pick(cached: Option<Cached<SetPack>>, bundled: SetPack) -> Picked {
    match cached {
        Some(c) if newer(&c.pack, &bundled) => Picked {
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

    fn cached(generated_ms: u64) -> Cached<SetPack> {
        Cached {
            server: None,
            route: None,
            etag: None,
            fetched_ms: 5,
            pack: fixture(generated_ms),
        }
    }

    #[test]
    fn the_cache_overrides_the_bundle_only_when_newer() {
        let best = pick(Some(cached(20)), fixture(10));
        assert_eq!((best.origin, best.pack.generated_ms), ("the cache", 20));
        let best = pick(Some(cached(10)), fixture(10));
        assert_eq!(best.origin, "the bundled catalog");
        let best = pick(Some(cached(5)), fixture(10));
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
        let best = pick(
            Some(Cached {
                pack: set(19, 20),
                ..cached(0)
            }),
            set(20, 10),
        );
        assert_eq!((best.origin, best.pack.set), ("the bundled catalog", 20));
        // A pack for the next set replaces this one's, even if built earlier.
        assert!(newer(&set(21, 5), &set(20, 10)));
        assert!(!newer(&set(19, 30), &set(20, 10)));
        assert!(newer(&set(20, 11), &set(20, 10)));
    }

    #[test]
    fn with_no_cache_loading_puts_the_bundled_pack_to_use() {
        let dir = std::env::temp_dir().join(format!("buddy-setpacks-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        // No icons, so the art cache has nothing to download.
        let mut pack = fixture(7);
        pack.units.iter_mut().for_each(|u| u.icon = None);
        pack.traits.iter_mut().for_each(|t| t.icon = None);
        pack.items.iter_mut().for_each(|i| i.icon = None);
        let art = Arc::new(ArtCache::new(dir.join("art"), || ()));
        let packs = SetPacks::load(&dir, pack, art);
        assert_eq!(packs.pack().generated_ms, 7);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
