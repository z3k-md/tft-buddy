//! Game art: the set pack's unit, trait, emblem, component and completed item icons, kept on disk so
//! every screen and the overlay show them instantly and without the internet.
//!
//! The set pack names each icon by its Data Dragon URL. When a pack is put to use, the icons not
//! yet on disk are downloaded on background threads into `<app cache>/art/<version>/<kind>/<file>`,
//! and once all are here the folders it keeps none in are removed. The windows draw the file when it
//! is here (through Tauri's asset protocol), the one of the version before until then, and the URL
//! without either; [`crate::events::ART`] tells them to ask again after each round.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use buddy_link::{Client, Limits};
use buddy_set::{ItemKind, SetPack};
use buddy_system::write_atomic;
use serde::Serialize;
use ts_rs::TS;

use crate::latest::Latest;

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
    /// The download rounds, by the pack each fetches.
    fetching: Arc<Latest<Arc<SetPack>>>,
    on_ready: OnReady,
}

impl ArtCache {
    /// Icons go under `root`; `on_ready` runs after each round (each pack put to use), once its
    /// downloads are done.
    pub fn new(root: impl Into<PathBuf>, on_ready: impl Fn() + Send + Sync + 'static) -> Self {
        Self {
            root: root.into(),
            fetching: Arc::default(),
            on_ready: Box::new(on_ready),
        }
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

    /// Downloads the pack's missing icons on background threads and clears out other
    /// versions' folders. A pack that arrives mid-round is fetched when the round ends.
    pub fn fetch_in_background(self: &Arc<Self>, pack: Arc<SetPack>) {
        let art = self.clone();
        let fetch = move |pack: Arc<SetPack>| {
            let server = Client::new(DDRAGON_CDN).expect("DDRAGON_CDN is a server's URL");
            art.fetch_round(&server, &pack);
        };
        self.fetching.run("buddy-art", pack, fetch);
    }

    fn fetch_round(&self, server: &Client, pack: &SetPack) {
        let icons = icons(pack);
        let missing: Vec<(&str, &Path)> = icons
            .iter()
            .map(|(&from, path)| (from, path.as_path()))
            .filter(|(_, path)| !self.root.join(path).is_file())
            .collect();
        let failed = if missing.is_empty() {
            Vec::new()
        } else {
            let (n, version) = (missing.len(), &pack.version);
            log::info!("art: downloading {n} icons for Data Dragon {version}");
            let failed = self.fetch_all(server, &missing);
            let fetched = n - failed.len();
            match failed.first() {
                None => log::info!("art: {fetched} icons downloaded"),
                Some(first) => log::warn!(
                    "art: {fetched} icons downloaded, {} failed (the version before's or the \
                     network's show until the next try), first: {first}",
                    failed.len()
                ),
            }
            failed
        };
        // Until all are here, the version before has those that aren't.
        if failed.is_empty() {
            self.prune(&icons);
        }
        // Also after a round with nothing to fetch: the pack itself may be new to the windows.
        (self.on_ready)();
    }

    /// Why each that failed did. Without TLS (on Linux) every one does, and the icons stay on their
    /// URLs.
    fn fetch_all(&self, server: &Client, icons: &[(&str, &Path)]) -> Vec<String> {
        let fetch = |&(from, path): &(&str, &Path)| {
            let problem = self.fetch(server, from, path).err()?;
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

    fn fetch(&self, server: &Client, from: &str, path: &Path) -> Result<(), String> {
        let bytes = server.file(from, LIMITS).map_err(|e| e.to_string())?;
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
    use std::sync::atomic::{AtomicBool, Ordering};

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
        let art = ArtCache::new(&*root, || ());
        let icons = [
            ("/icon", Path::new("1/unit/icon.png")),
            ("/page", Path::new("1/unit/page.png")),
            ("/huge", Path::new("1/unit/huge.png")),
        ];
        let failed = art.fetch_all(&Client::new(&url).unwrap(), &icons);
        let problems = [
            "/page: not a PNG",
            "/huge: the server sent something unexpected: the answer is larger than 1048576 bytes",
        ];
        assert_eq!(failed, problems);
        assert_eq!(fs::read(root.join(icons[0].1)).unwrap(), PNG_MAGIC);
        assert!(!root.join(icons[1].1).exists() && !root.join(icons[2].1).exists());
    }

    #[test]
    fn the_last_versions_icons_show_until_all_the_new_ones_are_here() {
        let up = Arc::new(AtomicBool::new(false));
        let is_up = up.clone();
        // The new version's item icon comes at once; its champion's only once the server is up.
        let url = serve(move |request| {
            if request[0].contains("tft-item") || is_up.load(Ordering::SeqCst) {
                answer("200 OK", "", PNG_MAGIC)
            } else {
                answer("503 Service Unavailable", "", b"")
            }
        });
        let server = Client::new(&url).unwrap();
        let root = TempDir::new("art-failed-round");
        let art = ArtCache::new(&*root, || ());
        let old = root.join("16.22.1/tft-champion/DA_Ashe19.png");
        write_atomic(&old, PNG_MAGIC).unwrap();
        let shown = || PathBuf::from(art.manifest(&pack()).units[0].icon.clone().unwrap());

        art.fetch_round(&server, &pack());
        assert_eq!(shown(), old);
        assert!(root.join(relative_path(BOW).unwrap()).is_file());
        up.store(true, Ordering::SeqCst);
        art.fetch_round(&server, &pack());
        assert_eq!(shown(), root.join(relative_path(ASHE).unwrap()));
        assert!(!root.join("16.22.1").exists());
    }

    #[test]
    fn a_round_removes_other_versions_and_item_icons_and_tells_the_windows() {
        let root = TempDir::new("art-round");
        let (ready, rounds) = std::sync::mpsc::channel();
        let art = ArtCache::new(&*root, move || ready.send(()).unwrap());
        write_atomic(&root.join("16.22.1/tft-item/x.png"), PNG_MAGIC).unwrap();
        write_atomic(&root.join("16.23.1/tft-item/x.png"), PNG_MAGIC).unwrap();
        write_atomic(&root.join(relative_path(ASHE).unwrap()), PNG_MAGIC).unwrap();
        // Nothing in this pack has an item icon, and the rest are here.
        let mut pack = pack();
        pack.items.clear();
        art.fetch_round(&Client::new(DDRAGON_CDN).unwrap(), &pack);
        assert!(!root.join("16.22.1").exists());
        assert!(root.join("16.23.1/tft-champion").exists());
        assert!(!root.join("16.23.1/tft-item").exists());
        assert_eq!(rounds.try_iter().count(), 1);
    }
}
