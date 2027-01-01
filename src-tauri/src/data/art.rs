//! Game art: the set pack's unit, trait, emblem, component and completed item icons, kept on disk so
//! every screen and the overlay show them instantly and without the internet.
//!
//! The set pack names each icon by its Data Dragon URL. Those of the packs kept that aren't on disk
//! are downloaded on background threads into `<app cache>/art/<version>/<kind>/<file>`, again until
//! all are here, and then the folders with none of them are removed. The windows draw the file when it
//! is here (through Tauri's asset protocol), the one of another version until then, and the URL
//! without either; [`crate::events::ART`] tells them to ask again once some have come.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use buddy_link::{Client, Limits};
use buddy_set::{ItemKind, SetPack};
use buddy_system::write_atomic;
use serde::Serialize;
use ts_rs::TS;

use crate::data::refresh::{Pace, Refresher};
use crate::locks::lock;

const DDRAGON_CDN: &str = "https://ddragon.leagueoflegends.com/cdn";
/// Data Dragon's icons are a few kilobytes; anything far bigger isn't an icon.
const LIMITS: Limits = Limits {
    timeout: Duration::from_secs(20),
    bytes: 1024 * 1024,
};
const DOWNLOAD_THREADS: usize = 6;
const PNG_MAGIC: &[u8] = b"\x89PNG\r\n\x1a\n";

/// A unit's, trait's, emblem's or completed item's icon, by its id.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
pub struct ArtIcon {
    pub id: String,
    pub icon: Option<String>,
}

/// The icon to draw for each unit, trait, emblem and completed item of the set pack
/// (`art_manifest`), by id.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
pub struct ArtManifest {
    pub units: Vec<ArtIcon>,
    pub traits: Vec<ArtIcon>,
    pub emblems: Vec<ArtIcon>,
    pub items: Vec<ArtIcon>,
}

/// The icons kept of a pack, by their path on [`DDRAGON_CDN`], and where each goes under the cache
/// folder. The other items' (radiants, artifacts) load when a search shows them.
fn icons(pack: &SetPack) -> BTreeMap<&str, PathBuf> {
    use ItemKind::{Completed, Component, Emblem};
    let units = pack.units.iter().map(|u| &u.icon);
    let traits = pack.traits.iter().map(|t| &t.icon);
    let items = pack.items.iter();
    let items = items
        .filter(|i| matches!(i.category, Emblem | Component | Completed))
        .map(|i| &i.icon);
    let urls = units.chain(traits).chain(items).flatten();
    urls.filter_map(|url| Some((url.strip_prefix(DDRAGON_CDN)?, relative_path(url)?)))
        .collect()
}

/// Where an icon URL is kept under the cache folder: Data Dragon's
/// `.../cdn/<version>/img/<kind>/<file>.png` becomes `<version>/<kind>/<file>.png`. `None` for
/// any other URL, or one whose parts could step out of the folder.
fn relative_path(url: &str) -> Option<PathBuf> {
    let rest = url.strip_prefix(DDRAGON_CDN)?.strip_prefix('/')?;
    match rest.split('/').collect::<Vec<_>>().as_slice() {
        [version, "img", kind, file]
            if safe_part(version)
                && safe_part(kind)
                && safe_part(file)
                && file.ends_with(".png") =>
        {
            Some(Path::new(version).join(kind).join(file))
        }
        _ => None,
    }
}

fn safe_part(part: &str) -> bool {
    !part.is_empty()
        && !part.starts_with('.')
        && part
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
}

type OnReady = Box<dyn Fn() + Send + Sync>;

pub struct ArtCache {
    root: PathBuf,
    /// [`DDRAGON_CDN`].
    server: Client,
    /// Whose icons are kept.
    packs: Mutex<Vec<Arc<SetPack>>>,
    refresher: Refresher,
    on_ready: OnReady,
}

impl ArtCache {
    /// Icons go under `root`; `on_ready` runs after each round of downloads that brought any.
    pub fn new(root: impl Into<PathBuf>, on_ready: impl Fn() + Send + Sync + 'static) -> Arc<Self> {
        let server = Client::new(DDRAGON_CDN).expect("DDRAGON_CDN is a server's URL");
        Self::start(server, Pace::ONCE, root, on_ready)
    }

    pub(super) fn start(
        server: Client,
        pace: Pace,
        root: impl Into<PathBuf>,
        on_ready: impl Fn() + Send + Sync + 'static,
    ) -> Arc<Self> {
        let art = Arc::new(Self {
            root: root.into(),
            server,
            packs: Mutex::default(),
            refresher: Refresher::default(),
            on_ready: Box::new(on_ready),
        });
        let worker = art.clone();
        let fetch = move || worker.fetch_missing();
        art.refresher
            .start("buddy-art", "the icon downloads", pace, fetch);
        art
    }

    /// Keeps the icons of these packs and no others, downloading the missing ones in the background.
    pub fn keep(&self, packs: Vec<Arc<SetPack>>) {
        *lock(&self.packs) = packs;
        self.refresher.wake();
    }

    pub fn manifest(&self, pack: &SetPack) -> ArtManifest {
        let versions = self.versions();
        let icon = |id: &str, url: &Option<String>| ArtIcon {
            id: id.to_owned(),
            icon: url.as_ref().map(|url| self.resolve(url, &versions)),
        };
        let items = |kind| {
            let items = pack.items.iter().filter(move |i| i.category == kind);
            items.map(|i| icon(&i.id, &i.icon))
        };
        ArtManifest {
            units: pack.units.iter().map(|u| icon(&u.id, &u.icon)).collect(),
            traits: pack.traits.iter().map(|t| icon(&t.id, &t.icon)).collect(),
            emblems: items(ItemKind::Emblem).collect(),
            items: items(ItemKind::Component)
                .chain(items(ItemKind::Completed))
                .collect(),
        }
    }

    /// What to draw for an icon: the path of the cached file, or of the same one in another of the
    /// `versions` here, else the URL itself.
    fn resolve(&self, url: &str, versions: &[PathBuf]) -> String {
        let here = relative_path(url).and_then(|path| {
            let file: PathBuf = path.iter().skip(1).collect();
            let others = versions.iter().map(|version| version.join(&file));
            let paths = [path].into_iter().chain(others);
            paths.map(|p| self.root.join(p)).find(|p| p.is_file())
        });
        here.map_or_else(|| url.to_owned(), |p| p.to_string_lossy().into_owned())
    }

    /// The names of the versions' folders.
    fn versions(&self) -> Vec<PathBuf> {
        let entries = fs::read_dir(&self.root).into_iter().flatten().flatten();
        entries.map(|e| e.file_name().into()).collect()
    }

    /// Downloads the icons kept that aren't here, and with all of them here clears out the rest. Blocks
    /// on the network; runs on the refresh thread. False when some are still missing.
    fn fetch_missing(&self) -> bool {
        let packs = lock(&self.packs).clone();
        let icons: BTreeMap<&str, PathBuf> = packs.iter().flat_map(|pack| icons(pack)).collect();
        let missing: Vec<(&str, &Path)> = icons
            .iter()
            .map(|(&from, path)| (from, path.as_path()))
            .filter(|(_, path)| !self.root.join(path).is_file())
            .collect();
        if missing.is_empty() {
            self.prune(&icons);
            return true;
        }
        log::info!("art: downloading {} icons", missing.len());
        let failed = self.fetch_all(&missing);
        let fetched = missing.len() - failed.len();
        match failed.first() {
            None => {
                log::info!("art: {fetched} icons downloaded");
                self.prune(&icons);
            }
            // Nothing is cleared out yet: another version has those that aren't here.
            Some(first) => log::warn!(
                "art: {fetched} icons downloaded, {} failed (another version's or the network's \
                 show until they're here), first: {first}",
                failed.len()
            ),
        }
        if fetched > 0 {
            (self.on_ready)();
        }
        failed.is_empty()
    }

    /// Why each that failed did. Without TLS (on Linux) every one does, and the icons stay on their
    /// URLs.
    fn fetch_all(&self, icons: &[(&str, &Path)]) -> Vec<String> {
        let fetch = |&(from, path): &(&str, &Path)| {
            let problem = self.fetch(from, path).err()?;
            Some(format!("{from}: {problem}"))
        };
        let share = icons.len().div_ceil(DOWNLOAD_THREADS);
        std::thread::scope(|scope| {
            let threads: Vec<_> = icons
                .chunks(share)
                .map(|some| scope.spawn(move || some.iter().filter_map(fetch).collect::<Vec<_>>()))
                .collect();
            let failed = threads.into_iter().flat_map(|t| t.join().unwrap());
            failed.collect()
        })
    }

    fn fetch(&self, from: &str, path: &Path) -> Result<(), String> {
        let bytes = self.server.file(from, LIMITS).map_err(|e| e.to_string())?;
        if !bytes.starts_with(PNG_MAGIC) {
            return Err("not a PNG".into());
        }
        // Whole or not at all, so a half-written icon is never shown.
        write_atomic(&self.root.join(path), &bytes).map_err(|e| e.to_string())
    }

    /// Removes the folders none of `icons` is in: other versions, and kinds of icon no
    /// longer kept (the other item icons earlier builds downloaded).
    fn prune(&self, icons: &BTreeMap<&str, PathBuf>) {
        // `<version>/<kind>` of every icon kept.
        let keep: Vec<&Path> = icons.values().filter_map(|path| path.parent()).collect();
        prune_dirs(&self.root, |version| {
            keep.iter().any(|k| k.starts_with(version))
        });
        for version in self.versions() {
            prune_dirs(&self.root.join(&version), |kind| {
                keep.contains(&version.join(kind).as_path())
            });
        }
    }
}

/// Removes each folder in `dir` whose name `keep` refuses.
fn prune_dirs(dir: &Path, keep: impl Fn(&Path) -> bool) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        if entry.path().is_dir() && !keep(Path::new(&entry.file_name())) {
            match fs::remove_dir_all(entry.path()) {
                Ok(()) => log::info!("art: removed old icons {}", entry.path().display()),
                Err(e) => log::warn!("art: couldn't remove {}: {e}", entry.path().display()),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::sync::mpsc::{self, Receiver};

    use super::*;
    use crate::data::testing::{TempDir, answer, serve};
    use buddy_set::{SetPackItem, SetPackTrait, SetPackUnit};

    const ASHE: &str =
        "https://ddragon.leagueoflegends.com/cdn/16.23.1/img/tft-champion/DA_Ashe19.png";
    const BOW: &str =
        "https://ddragon.leagueoflegends.com/cdn/16.23.1/img/tft-item/DA_Component_RecurveBow.png";

    fn pack() -> SetPack {
        SetPack {
            schema: 1,
            set: 19,
            version: "16.23.1".into(),
            generated_ms: 0,
            units: vec![SetPackUnit {
                id: "DA_Ashe19".into(),
                name: "Ashe".into(),
                base_name: "Ashe".into(),
                cost: 2,
                traits: vec!["DA_OceanSong19".into()],
                icon: Some(ASHE.into()),
                range: Some(4),
                footprint: 1,
                role: None,
                planner_id: None,
            }],
            traits: vec![SetPackTrait {
                id: "DA_OceanSong19".into(),
                name: "Beach Pop".into(),
                breakpoints: vec![3, 4, 6],
                icon: None,
            }],
            items: vec![SetPackItem {
                id: "DA_Component_RecurveBow".into(),
                name: "Recurve Bow".into(),
                category: ItemKind::Component,
                components: None,
                r#trait: None,
                icon: Some(BOW.into()),
            }],
        }
    }

    #[test]
    fn data_dragon_urls_map_into_the_cache() {
        assert_eq!(
            relative_path(ASHE),
            Some(
                Path::new("16.23.1")
                    .join("tft-champion")
                    .join("DA_Ashe19.png")
            )
        );
    }

    #[test]
    fn other_urls_and_escapes_are_refused() {
        for url in [
            "https://example.com/cdn/16.23.1/img/tft-item/x.png",
            "http://ddragon.leagueoflegends.com/cdn/16.23.1/img/tft-item/x.png",
            "https://ddragon.leagueoflegends.com/cdn/../img/tft-item/x.png",
            "https://ddragon.leagueoflegends.com/cdn/16.23.1/img/../x.png",
            "https://ddragon.leagueoflegends.com/cdn/16.23.1/img/tft-item/x.jpg",
            "https://ddragon.leagueoflegends.com/cdn/16.23.1/img/tft-item/a/b.png",
            "https://ddragon.leagueoflegends.com/cdn/16.23.1/img/tft-item/a b.png",
        ] {
            assert_eq!(relative_path(url), None, "{url}");
        }
    }

    #[test]
    fn the_manifest_points_at_cached_files_and_falls_back_to_urls() {
        let root = TempDir::new("art-manifest");
        let art = ArtCache::new(&*root, || ());
        let pack = pack();
        assert_eq!(art.manifest(&pack).units[0].icon.as_deref(), Some(ASHE));

        write_atomic(&root.join(relative_path(ASHE).unwrap()), PNG_MAGIC).unwrap();
        let m = art.manifest(&pack);
        let ashe = m.units[0].icon.as_deref().unwrap();
        assert!(Path::new(ashe).is_file(), "{ashe}");
        assert_eq!(m.traits[0].icon, None);
    }

    #[test]
    fn emblems_components_and_completed_items_are_kept_and_no_other_item() {
        let mut pack = pack();
        let mut add = |id: &str, category| {
            pack.items.push(SetPackItem {
                id: id.into(),
                name: id.into(),
                category,
                components: None,
                r#trait: None,
                icon: Some(BOW.replace("DA_Component_RecurveBow", id)),
            });
        };
        add("Emblem", ItemKind::Emblem);
        add("Completed", ItemKind::Completed);
        add("Radiant", ItemKind::Radiant);
        add("Artifact", ItemKind::Artifact);

        let kept = icons(&pack).into_values();
        let kept: Vec<_> = kept.map(|p| p.file_stem().unwrap().to_owned()).collect();
        let items = ["Completed", "DA_Component_RecurveBow", "Emblem"];
        assert_eq!(kept, [&["DA_Ashe19"][..], &items].concat());
        let root = TempDir::new("art-items");
        let m = ArtCache::new(&*root, || ()).manifest(&pack);
        let ids = |icons: &[ArtIcon]| icons.iter().map(|i| i.id.clone()).collect::<Vec<_>>();
        assert_eq!(ids(&m.emblems), ["Emblem"]);
        assert_eq!(ids(&m.items), ["DA_Component_RecurveBow", "Completed"]);
    }

    #[test]
    fn only_a_png_of_an_icons_size_is_kept() {
        let url = serve(|request| match request[0].split(' ').nth(1) {
            Some("/icon") => answer("200 OK", "", PNG_MAGIC),
            Some("/huge") => answer("200 OK", "", &[PNG_MAGIC, &[0; 1 << 20]].concat()),
            _ => answer("200 OK", "", b"<html>"),
        });
        let root = TempDir::new("art-fetch");
        let server = Client::new(&url).unwrap();
        let art = ArtCache::start(server, Pace::ONCE, &*root, || ());
        let icons = [
            ("/icon", Path::new("1/unit/icon.png")),
            ("/page", Path::new("1/unit/page.png")),
            ("/huge", Path::new("1/unit/huge.png")),
        ];
        let failed = art.fetch_all(&icons);
        let problems = [
            "/page: not a PNG",
            "/huge: the server sent something unexpected: the answer is larger than 1048576 bytes",
        ];
        assert_eq!(failed, problems);
        assert_eq!(fs::read(root.join(icons[0].1)).unwrap(), PNG_MAGIC);
        assert!(!root.join(icons[1].1).exists() && !root.join(icons[2].1).exists());
    }

    /// An icon cache whose server is at `url`, and a word for each round that brought some.
    fn start(root: &Path, url: &str) -> (Arc<ArtCache>, Receiver<()>) {
        let (ready, rounds) = mpsc::channel();
        let soon = Pace::ONCE.retrying_after(Duration::ZERO);
        let on_ready = move || ready.send(()).unwrap();
        let art = ArtCache::start(Client::new(url).unwrap(), soon, root, on_ready);
        (art, rounds)
    }

    fn next(signals: &Receiver<()>) {
        signals.recv_timeout(Duration::from_secs(10)).unwrap();
    }

    #[test]
    fn icons_that_failed_are_tried_again_and_the_last_versions_show_until_then() {
        let (asked, asks) = mpsc::channel();
        let (go, goes) = mpsc::channel::<()>();
        // The new version's item icon comes at once; its champion's fails, then waits to be told.
        let failures = Cell::new(1);
        let url = serve(move |request| {
            if request[0].contains("tft-item") {
                return answer("200 OK", "", PNG_MAGIC);
            }
            if failures.replace(0) > 0 {
                return answer("503 Service Unavailable", "", b"");
            }
            asked.send(()).unwrap();
            let _ = goes.recv();
            answer("200 OK", "", PNG_MAGIC)
        });
        let root = TempDir::new("art-failed-round");
        let old = root.join("16.22.1/tft-champion/DA_Ashe19.png");
        write_atomic(&old, PNG_MAGIC).unwrap();
        let (art, rounds) = start(&root, &url);
        let shown = || PathBuf::from(art.manifest(&pack()).units[0].icon.clone().unwrap());

        art.keep(vec![Arc::new(pack())]);
        next(&rounds);
        next(&asks);
        assert_eq!(shown(), old);
        assert!(root.join(relative_path(BOW).unwrap()).is_file());
        go.send(()).unwrap();
        next(&rounds);
        assert_eq!(shown(), root.join(relative_path(ASHE).unwrap()));
        assert!(!root.join("16.22.1").exists());
        assert!(asks.try_recv().is_err() && rounds.try_recv().is_err());
    }

    #[test]
    fn versions_and_kinds_of_icon_not_kept_are_removed() {
        let root = TempDir::new("art-round");
        write_atomic(&root.join("16.22.1/tft-item/x.png"), PNG_MAGIC).unwrap();
        write_atomic(&root.join("16.23.1/tft-item/x.png"), PNG_MAGIC).unwrap();
        // Nothing in this pack has an item icon.
        let mut pack = pack();
        pack.items.clear();
        let (art, rounds) = start(&root, &serve(|_| answer("200 OK", "", PNG_MAGIC)));
        art.keep(vec![Arc::new(pack)]);
        next(&rounds);
        assert!(!root.join("16.22.1").exists());
        assert!(root.join("16.23.1/tft-champion").exists());
        assert!(!root.join("16.23.1/tft-item").exists());
    }
}
