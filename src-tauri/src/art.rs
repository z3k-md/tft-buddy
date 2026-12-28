//! Game art: the set pack's unit, trait, emblem and completed item icons, kept on disk so every
//! screen and the overlay show them instantly and without the internet.
//!
//! The set pack names each icon by its Data Dragon URL. When a pack is put to use, the icons not
//! yet on disk are downloaded once, on background threads, into
//! `<app cache>/art/<version>/<kind>/<file>`, and folders for other Data Dragon versions are
//! removed. The frontend asks for [`ArtManifest`]: each unit's name, cost and icon and each
//! trait's, emblem's and completed item's icon, by id; an icon is a file path when the file is here
//! (shown through Tauri's asset protocol) and its URL until then. When a download round finishes,
//! [`ART_EVENT`] tells the windows to ask again.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use buddy_link::{ItemCategory, SetPack, SetPackItem, write_atomic};
use serde::Serialize;

use crate::latest::Latest;
use crate::locks::lock;
use crate::setpack::SetPacks;

/// Sent to every window when downloaded icons are ready to show.
pub const ART_EVENT: &str = "art";

const DDRAGON_CDN: &str = "https://ddragon.leagueoflegends.com/cdn/";
/// Data Dragon's icons are a few kilobytes; anything far bigger isn't an icon.
const MAX_ICON_BYTES: u64 = 1024 * 1024;
const DOWNLOAD_THREADS: usize = 6;
const PNG_MAGIC: &[u8] = b"\x89PNG\r\n\x1a\n";

/// Where an icon URL is kept under the cache folder: Data Dragon's
/// `.../cdn/<version>/img/<kind>/<file>.png` becomes `<version>/<kind>/<file>.png`. `None` for
/// any other URL, or one whose parts could step out of the folder.
pub fn relative_path(url: &str) -> Option<PathBuf> {
    let rest = url.strip_prefix(DDRAGON_CDN)?;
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

/// Every unit, trait, emblem, component and completed item icon URL in the pack, each once. Other
/// items' icons (radiants, artifacts) load on demand in Explorer.
fn icon_urls(pack: &SetPack) -> Vec<&str> {
    let mut urls: Vec<&str> = pack
        .units
        .iter()
        .filter_map(|u| u.icon.as_deref())
        .chain(pack.traits.iter().filter_map(|t| t.icon.as_deref()))
        .chain(items(pack, ItemCategory::Emblem).filter_map(|i| i.icon.as_deref()))
        .chain(items(pack, ItemCategory::Component).filter_map(|i| i.icon.as_deref()))
        .chain(items(pack, ItemCategory::Completed).filter_map(|i| i.icon.as_deref()))
        .collect();
    urls.sort_unstable();
    urls.dedup();
    urls
}

/// The pack's items of one category. The planner's Emblems tab shows the emblems' art, and its
/// item strip the completed items'.
fn items(pack: &SetPack, category: ItemCategory) -> impl Iterator<Item = &SetPackItem> {
    pack.items.iter().filter(move |i| i.category == category)
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ArtUnit {
    pub id: String,
    /// The champion's name, for a window without the catalog.
    pub name: String,
    pub cost: u8,
    pub icon: Option<String>,
}

/// A trait's, emblem's or completed item's icon, by its id.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ArtIcon {
    pub id: String,
    pub icon: Option<String>,
}

/// The icon to draw for each unit, trait, emblem and completed item of the set pack
/// (`art_manifest`), by id.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ArtManifest {
    pub units: Vec<ArtUnit>,
    pub traits: Vec<ArtIcon>,
    pub emblems: Vec<ArtIcon>,
    pub items: Vec<ArtIcon>,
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

    /// The cached file for an icon URL, when it's here.
    pub fn local(&self, url: &str) -> Option<PathBuf> {
        let path = self.root.join(relative_path(url)?);
        path.is_file().then_some(path)
    }

    /// What to draw for an icon: the cached file's path, else the URL itself.
    fn resolve(&self, url: Option<&str>) -> Option<String> {
        let url = url?;
        Some(
            self.local(url)
                .map(|p| p.to_string_lossy().into_owned())
                .unwrap_or_else(|| url.to_owned()),
        )
    }

    pub fn manifest(&self, pack: &SetPack) -> ArtManifest {
        let icon = |id: &str, url: Option<&str>| ArtIcon {
            id: id.to_owned(),
            icon: self.resolve(url),
        };
        let icons = |category| -> Vec<ArtIcon> {
            items(pack, category)
                .map(|i| icon(&i.id, i.icon.as_deref()))
                .collect()
        };
        ArtManifest {
            units: pack
                .units
                .iter()
                .map(|u| ArtUnit {
                    id: u.id.clone(),
                    name: u.name.clone(),
                    cost: u.cost,
                    icon: self.resolve(u.icon.as_deref()),
                })
                .collect(),
            traits: pack
                .traits
                .iter()
                .map(|t| icon(&t.id, t.icon.as_deref()))
                .collect(),
            emblems: icons(ItemCategory::Emblem),
            items: [ItemCategory::Component, ItemCategory::Completed]
                .into_iter()
                .flat_map(icons)
                .collect(),
        }
    }

    /// The pack's icon URLs that can be cached and aren't yet.
    pub fn missing(&self, pack: &SetPack) -> Vec<String> {
        icon_urls(pack)
            .into_iter()
            .filter(|u| relative_path(u).is_some() && self.local(u).is_none())
            .map(str::to_owned)
            .collect()
    }

    /// Downloads the pack's missing icons on background threads and clears out other
    /// versions' folders. A pack that arrives mid-round is fetched when the round ends.
    pub fn fetch_in_background(self: &Arc<Self>, pack: Arc<SetPack>) {
        let art = self.clone();
        let fetch = move |pack: Arc<SetPack>| art.fetch_round(&pack);
        self.fetching.run("buddy-art", pack, fetch);
    }

    fn fetch_round(&self, pack: &SetPack) {
        let missing = self.missing(pack);
        if !missing.is_empty() {
            log::info!(
                "art: downloading {} icons for Data Dragon {}",
                missing.len(),
                pack.version
            );
            let agent = crate::http::agent();
            let failed = Mutex::new(Vec::new());
            let chunk = missing.len().div_ceil(DOWNLOAD_THREADS);
            std::thread::scope(|scope| {
                for urls in missing.chunks(chunk.max(1)) {
                    let (agent, failed) = (&agent, &failed);
                    scope.spawn(move || {
                        for url in urls {
                            if let Err(e) = self.fetch(agent, url) {
                                lock(failed).push(format!("{url}: {e}"));
                            }
                        }
                    });
                }
            });
            let failed = failed.into_inner().unwrap_or_else(|e| e.into_inner());
            let fetched = missing.len() - failed.len();
            if failed.is_empty() {
                log::info!("art: {fetched} icons downloaded");
            } else {
                log::warn!(
                    "art: {fetched} icons downloaded, {} failed (they show from the network \
                     until the next try), first: {}",
                    failed.len(),
                    failed[0]
                );
            }
        }
        self.prune(pack);
        // Also after a round with nothing to fetch: the pack itself may be new to the windows.
        (self.on_ready)();
    }

    fn fetch(&self, agent: &ureq::Agent, url: &str) -> Result<(), String> {
        let relative = relative_path(url).ok_or("not a Data Dragon icon")?;
        let bytes = download(agent, url)?;
        // Whole or not at all, so a half-written icon is never shown.
        write_atomic(&self.root.join(relative), &bytes).map_err(|e| e.to_string())
    }

    /// Removes the folders the pack's icons don't use: other versions, and kinds of icon no
    /// longer kept (the other item icons earlier builds downloaded).
    fn prune(&self, pack: &SetPack) {
        // `<version>/<kind>` of every icon kept.
        let keep: Vec<PathBuf> = icon_urls(pack)
            .into_iter()
            .filter_map(relative_path)
            .filter_map(|p| p.parent().map(Path::to_path_buf))
            .collect();
        prune_dirs(&self.root, |version| {
            keep.iter().any(|k| k.starts_with(version))
        });
        let versions = fs::read_dir(&self.root).into_iter().flatten().flatten();
        for version in versions.map(|e| PathBuf::from(e.file_name())) {
            prune_dirs(&self.root.join(&version), |kind| {
                keep.contains(&version.join(kind))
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

/// Each unit of the set pack in use with its name, cost and icon, and each trait with its icon (a
/// cached file or its URL). Asked again after each `art` event.
#[tauri::command]
pub fn art_manifest(setpacks: tauri::State<'_, Arc<SetPacks>>) -> ArtManifest {
    setpacks.art().manifest(&setpacks.pack())
}

/// An icon at `url`; without TLS (off Windows) every one fails, and the icons stay on their URLs.
fn download(agent: &ureq::Agent, url: &str) -> Result<Vec<u8>, String> {
    let response = agent.get(url).call().map_err(|e| e.to_string())?;
    let bytes = crate::http::read_capped(response, MAX_ICON_BYTES, "an icon")?;
    if !bytes.starts_with(PNG_MAGIC) {
        return Err("not a PNG".into());
    }
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use buddy_link::{SetPackTrait, SetPackUnit};

    const ASHE: &str =
        "https://ddragon.leagueoflegends.com/cdn/16.23.1/img/tft-champion/DA_Ashe19.png";
    const BOW: &str =
        "https://ddragon.leagueoflegends.com/cdn/16.23.1/img/tft-item/DA_Component_RecurveBow.png";

    fn temp_root(name: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!("buddy-art-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        root
    }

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
                category: ItemCategory::Component,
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
        let root = temp_root("manifest");
        let art = ArtCache::new(&root, || ());
        let pack = pack();
        assert_eq!(art.missing(&pack), vec![ASHE.to_owned(), BOW.to_owned()]);
        assert_eq!(art.manifest(&pack).units[0].icon.as_deref(), Some(ASHE));

        write_atomic(&root.join(relative_path(ASHE).unwrap()), PNG_MAGIC).unwrap();
        let m = art.manifest(&pack);
        let ashe = m.units[0].icon.as_deref().unwrap();
        assert!(Path::new(ashe).is_file(), "{ashe}");
        assert_eq!(m.traits[0].icon, None);
        assert_eq!(art.missing(&pack), vec![BOW.to_owned()]);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn emblem_icons_are_kept_and_in_the_manifest() {
        const EMBLEM: &str =
            "https://ddragon.leagueoflegends.com/cdn/16.23.1/img/tft-item/DA_KDA19_Emblem.png";
        let root = temp_root("emblems");
        let art = ArtCache::new(&root, || ());
        let mut pack = pack();
        pack.items.push(SetPackItem {
            id: "DA_KDA19_Emblem".into(),
            name: "K/DA Emblem".into(),
            category: ItemCategory::Emblem,
            components: None,
            r#trait: Some("DA_KDA19".into()),
            icon: Some(EMBLEM.into()),
        });
        assert!(art.missing(&pack).contains(&EMBLEM.to_owned()));
        let m = art.manifest(&pack);
        assert_eq!(m.emblems.len(), 1);
        assert_eq!(m.emblems[0].id, "DA_KDA19_Emblem");
        assert_eq!(m.emblems[0].icon.as_deref(), Some(EMBLEM));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn component_and_completed_item_icons_are_kept_and_in_the_manifest() {
        const BLADE: &str = "https://ddragon.leagueoflegends.com/cdn/16.23.1/img/tft-item/DA_Item_GuinsoosRageblade.png";
        let root = temp_root("items");
        let art = ArtCache::new(&root, || ());
        let mut pack = pack();
        pack.items.push(SetPackItem {
            id: "DA_Item_GuinsoosRageblade".into(),
            name: "Guinsoo's Rageblade".into(),
            category: ItemCategory::Completed,
            components: None,
            r#trait: None,
            icon: Some(BLADE.into()),
        });
        let urls = [ASHE, BOW, BLADE].map(str::to_owned);
        assert_eq!(art.missing(&pack), urls);
        let m = art.manifest(&pack);
        assert!(m.emblems.is_empty());
        let shown: Vec<_> = m.items.iter().map(|i| i.icon.as_deref()).collect();
        assert_eq!(shown, [Some(BOW), Some(BLADE)]);
        // The item folder stays while a completed item's icon is kept.
        write_atomic(&root.join(relative_path(BLADE).unwrap()), PNG_MAGIC).unwrap();
        art.prune(&pack);
        assert!(root.join("16.23.1/tft-item").exists());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn old_versions_and_item_icons_are_pruned() {
        let root = temp_root("prune");
        let art = ArtCache::new(&root, || ());
        write_atomic(&root.join("16.22.1/tft-item/x.png"), PNG_MAGIC).unwrap();
        write_atomic(&root.join("16.23.1/tft-item/x.png"), PNG_MAGIC).unwrap();
        write_atomic(&root.join(relative_path(ASHE).unwrap()), PNG_MAGIC).unwrap();
        // Nothing in this pack has an item icon.
        let mut pack = pack();
        pack.items.clear();
        art.prune(&pack);
        assert!(!root.join("16.22.1").exists());
        assert!(root.join("16.23.1/tft-champion").exists());
        assert!(!root.join("16.23.1/tft-item").exists());
        let _ = fs::remove_dir_all(&root);
    }
}
