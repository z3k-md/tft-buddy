//! The set pack in use: every unit, trait and item with its Riot id, name and icon.
//!
//! It is picked at startup and stays until the app closes, as the catalog is built from it: the newer
//! of the cache (the newest pack a server sent, if any) and the bundled `data/setpack.json`, compiled
//! into the app ([`SetPack::bundled`]). The server is then asked for a newer one until it answers, and
//! that is for the next start, with its icons in the [`ArtCache`] by then.

use std::path::Path;
use std::sync::{Arc, Mutex};

use buddy_link::{Cache, Cached, Client};
use buddy_set::SetPack;

use crate::data::art::{ArtCache, ArtManifest};
use crate::data::refresh::{Pace, Refresher};
use crate::locks::lock;
use crate::settings::ServerSettings;

pub struct SetPacks {
    cache: Cache<SetPack>,
    art: Arc<ArtCache>,
    in_use: Arc<SetPack>,
    /// Who is asked for a newer one; `None` when the server is off, or its URL can't be one.
    server: Mutex<Option<Client>>,
    refresher: Refresher,
}

impl SetPacks {
    /// Puts the best pack to use: the cached one in `cache_dir` or the `bundled` one, whichever is
    /// newer. No server is asked before [`Self::ask`].
    pub fn load(cache_dir: &Path, bundled: SetPack, art: Arc<ArtCache>) -> Arc<Self> {
        Self::load_at(Pace::ONCE, cache_dir, bundled, art)
    }

    fn load_at(pace: Pace, cache_dir: &Path, bundled: SetPack, art: Arc<ArtCache>) -> Arc<Self> {
        let cache = Cache::new(cache_dir);
        let best = pick(cache.load(), bundled);
        log::info!(
            "set pack {} ({}), {} units, from {}",
            best.pack.set,
            best.pack.version,
            best.pack.units.len(),
            best.origin
        );
        let in_use = Arc::new(best.pack);
        art.keep(vec![in_use.clone()]);
        let packs = Arc::new(Self {
            cache,
            art,
            in_use,
            server: Mutex::default(),
            refresher: Refresher::default(),
        });
        let worker = packs.clone();
        let refresh = move || worker.refresh();
        let refresher = &packs.refresher;
        refresher.start("buddy-setpack", "the set pack refresh", pace, refresh);
        packs
    }

    /// The one in use.
    pub fn pack(&self) -> &SetPack {
        &self.in_use
    }

    /// Asks the server for a newer pack than the cached one. Blocks on the network; runs on the
    /// refresh thread. False when it couldn't say.
    fn refresh(&self) -> bool {
        let Some(server) = lock(&self.server).clone() else {
            return true;
        };
        match self.cache.refresh(&server) {
            Ok((Cached { pack, .. }, _)) => {
                if pack.newer_than(&self.in_use) {
                    let (set, version, units) = (pack.set, &pack.version, pack.units.len());
                    log::info!("set pack {set} ({version}), {units} units, for the next start");
                    self.art.keep(vec![self.in_use.clone(), Arc::new(pack)]);
                }
                true
            }
            Err(e) => {
                if e.is_unreachable() {
                    log::info!("set pack: the server isn't reachable ({e}); keeping ours");
                } else {
                    log::warn!("set pack: {e}");
                }
                false
            }
        }
    }

    /// Asks the server in `settings` for a newer pack, in the background, and no other from here on.
    pub fn ask(&self, settings: &ServerSettings) {
        let server = settings.url().map(Client::new).transpose();
        *lock(&self.server) = server.unwrap_or_else(|e| {
            log::warn!("set pack: no server to ask: {e}");
            None
        });
        self.refresher.wake();
    }

    /// Settings were saved: a new server is asked for its pack.
    pub fn settings_changed(&self, old: &ServerSettings, new: &ServerSettings) {
        if old.server_url != new.server_url {
            self.ask(new);
        }
    }
}

/// The icon of each unit, trait and item of the set pack in use (a cached file or its URL). Asked again after each `art` event.
#[tauri::command]
pub fn art_manifest(packs: tauri::State<'_, Arc<SetPacks>>) -> ArtManifest {
    packs.art.manifest(packs.pack())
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
    use std::cell::Cell;
    use std::path::PathBuf;
    use std::sync::mpsc::{self, Receiver};
    use std::time::Duration;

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

    /// The catalog server at `url`.
    fn at(url: String) -> ServerSettings {
        ServerSettings {
            server_url: url,
            ..ServerSettings::default()
        }
    }

    /// A server with this pack, or that's down, and a word each time it's asked.
    fn server(pack: Option<&SetPack>) -> (ServerSettings, Receiver<()>) {
        let (asked, asks) = mpsc::channel();
        let body = pack.map(|pack| serde_json::to_vec(pack).unwrap());
        let url = serve(move |_| {
            let _ = asked.send(());
            match &body {
                Some(body) => answer("200 OK", "", body),
                None => answer("503 Service Unavailable", "", b""),
            }
        });
        (at(url), asks)
    }

    fn next(signals: &Receiver<()>) {
        signals.recv_timeout(Duration::from_secs(10)).unwrap();
    }

    /// Without a wait after a failure.
    fn soon() -> Pace {
        Pace::ONCE.retrying_after(Duration::ZERO)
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
        let start = || SetPacks::load(&dir, bare(10), ArtCache::new(dir.join("art"), || ()));
        Cache::new(&dir).store(&cached(bare(20))).unwrap();
        let packs = start();
        let (older, older_asks) = server(Some(&bare(5)));
        packs.ask(&older);
        next(&older_asks);
        // The next is asked only once the last one's answer is dealt with.
        let (other, other_asks) = server(None);
        packs.ask(&other);
        next(&other_asks);
        assert_eq!(packs.pack().generated_ms, 20);
        assert_eq!(start().pack().generated_ms, 20);
    }

    #[test]
    fn a_newer_pack_is_for_the_next_start_and_the_one_in_use_keeps_its_icons() {
        let dir = TempDir::new("setpacks-newer");
        let root = dir.join("art");
        let icon = |set: u32| {
            let cdn = "https://ddragon.leagueoflegends.com/cdn";
            format!("{cdn}/{set}.1/img/tft-champion/{set}.png")
        };
        let with_icon = |set| {
            let mut pack = SetPack { set, ..bare(1) };
            pack.units.truncate(1);
            pack.units[0].icon = Some(icon(set));
            pack
        };
        let (icon_came, icons) = mpsc::channel();
        let cdn = serve(|_| answer("200 OK", "", b"\x89PNG\r\n\x1a\n"));
        let on_ready = move || icon_came.send(()).unwrap();
        let art = ArtCache::start(Client::new(&cdn).unwrap(), soon(), &root, on_ready);
        let packs = SetPacks::load_at(soon(), &dir, with_icon(19), art);
        next(&icons);
        // The server fails twice, then has the next set.
        let body = serde_json::to_vec(&with_icon(20)).unwrap();
        let asks = Cell::new(0);
        packs.ask(&at(serve(move |_| match asks.replace(asks.get() + 1) {
            0 | 1 => answer("503 Service Unavailable", "", b""),
            _ => answer("200 OK", "", &body),
        })));
        next(&icons);

        let shown = |packs: &SetPacks| {
            let manifest = packs.art.manifest(packs.pack());
            PathBuf::from(manifest.units[0].icon.clone().unwrap())
        };
        assert_eq!(packs.pack().set, 19);
        assert_eq!(shown(&packs), root.join("19.1/tft-champion/19.png"));
        assert!(shown(&packs).is_file());
        // The next start needs no network for it.
        let (_, nobody) = (drop(packs), Client::new("http://127.0.0.1:1").unwrap());
        let art = ArtCache::start(nobody, Pace::ONCE, &root, || ());
        let packs = SetPacks::load(&dir, with_icon(19), art);
        assert_eq!(packs.pack().set, 20);
        assert_eq!(shown(&packs), root.join("20.1/tft-champion/20.png"));
    }

    #[test]
    fn another_server_is_asked_at_once_and_one_turned_off_no_more() {
        let dir = TempDir::new("setpacks-server");
        let art = ArtCache::new(dir.join("art"), || ());
        // At its usual pace, so none is asked twice within the test unless it's told to.
        let packs = SetPacks::load(&dir, bare(7), art);
        let (first, first_asks) = server(None);
        let (second, second_asks) = server(None);
        let off = at(ServerSettings::OFF.into());
        packs.ask(&first);
        next(&first_asks);
        packs.settings_changed(&first, &second);
        next(&second_asks);
        packs.settings_changed(&second, &off);
        assert!(packs.refresh(), "nobody is asked, so nothing failed");
        packs.settings_changed(&off, &first);
        next(&first_asks);
        assert!(second_asks.try_recv().is_err());
    }
}
