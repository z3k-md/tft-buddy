//! The stats pack: comps, item builds and emblem deltas from the catalog server, and the ranked
//! boards a search and a board's breakdown run on, shown only for what the player picks by hand or
//! has on the planner's board, but for the match's Collab group (`windows/collab_badge.rs`,
//! docs/compliance.md).
//!
//! Unless the server is off in Settings, the cached pack is used at once
//! and a background thread asks the server for a newer one at start, every hour and whenever the
//! URL changes; nothing waits on it. A pack for another set than the catalog's is never shown. The
//! boards the pack names are kept on disk beside it, and every question about them is answered here.
//!
//! The player can have only some of the games counted, by rank and region ([`Sample`]): the server
//! has a pack for each choice, and the boards of the others are left out as they load.

pub mod commands;
mod shown;
#[cfg(test)]
mod tests;

use std::path::Path;
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use buddy_link::{
    BoardStore, Boards, Builds, Cache, Cached, Client, ExplorerFiles, Finish, Late, LinkError,
    Sample, StatsOverview, StatsPack, StatsStatus,
};
use buddy_set::Catalog;

use crate::data::pace::Pace;
use crate::locks::lock;
use crate::settings::ServerSettings;
use crate::threads;
use shown::{Loaded, Pack, Shown};

/// How often the server is asked for a newer pack while one is set.
const PACE: Pace = Pace::every(Duration::from_secs(60 * 60));

/// Who is asked, and for whose games.
struct Source {
    client: Client,
    sample: Sample,
}

struct Inner {
    /// `None` when the server is off, or its URL can't be one.
    source: Option<Arc<Source>>,
    status: StatsStatus,
    /// The last the source sent, when it is for the catalog's set.
    shown: Option<Shown>,
}

pub struct Stats {
    /// Runs whenever [`StatsOverview`] changes.
    on_change: Box<dyn Fn() + Send + Sync>,
    cache: Cache<StatsPack>,
    store: BoardStore,
    catalog_set: u32,
    inner: Mutex<Inner>,
    /// Wakes the refresh thread early (a new server).
    wake: Sender<()>,
}

impl Stats {
    /// Loads the cache (when a server is set) and starts the refresh thread. `on_change` runs
    /// whenever [`StatsOverview`] changes.
    pub fn start(
        on_change: impl Fn() + Send + Sync + 'static,
        cache_dir: &Path,
        catalog: Arc<Catalog>,
        settings: &ServerSettings,
    ) -> Arc<Self> {
        Self::start_at(PACE, on_change, cache_dir, catalog, settings)
    }

    fn start_at(
        mut pace: Pace,
        on_change: impl Fn() + Send + Sync + 'static,
        cache_dir: &Path,
        catalog: Arc<Catalog>,
        settings: &ServerSettings,
    ) -> Arc<Self> {
        let (wake, woken) = mpsc::channel();
        let stats = Arc::new(Self {
            on_change: Box::new(on_change),
            cache: Cache::new(cache_dir),
            catalog_set: catalog.set,
            store: BoardStore::new(cache_dir.join(BoardStore::DIR), catalog),
            inner: Mutex::new(Inner {
                source: None,
                status: StatsStatus::Off,
                shown: None,
            }),
            wake,
        });
        stats.set_server(settings);
        let worker = stats.clone();
        threads::spawn("buddy-stats", "the stats refresh", move || {
            loop {
                let wait = pace.next(worker.refresh());
                match woken.recv_timeout(wait) {
                    Ok(()) => pace.start_over(),
                    Err(RecvTimeoutError::Timeout) => {}
                    Err(RecvTimeoutError::Disconnected) => return,
                }
            }
        });
        stats
    }

    /// Settings were saved: a new server, or for other players' games, is asked as soon as the one
    /// before has answered.
    pub fn settings_changed(&self, old: &ServerSettings, new: &ServerSettings) {
        if old == new {
            return;
        }
        self.set_server(new);
        let _ = self.wake.send(());
    }

    /// Points the stats at the server and sample in `settings`: no server clears them, and new ones
    /// show their own cached pack until the refresh thread has asked it.
    fn set_server(&self, settings: &ServerSettings) {
        let (source, status) = match settings.url().map(Client::new) {
            None => (None, StatsStatus::Off),
            Some(Ok(client)) => {
                let sample = settings.sample.clone();
                (Some(Source { client, sample }), StatsStatus::Loading)
            }
            Some(Err(e)) => {
                log::warn!("stats: no server to ask: {e}");
                let message = e.to_string();
                (None, StatsStatus::Error { message })
            }
        };
        // Read before the lock (a disk read, no network).
        let kept = source
            .as_ref()
            .and_then(|s| {
                self.cache
                    .load_from(&s.client, &StatsPack::route(&s.sample))
            })
            .filter(|kept| self.fits(kept));
        let inner = Inner {
            source: source.map(Arc::new),
            status,
            shown: kept.map(|kept| Shown::new(Pack::new(kept))),
        };
        *lock(&self.inner) = inner;
        (self.on_change)();
    }

    /// Whether a pack is for the catalog's set.
    fn fits(&self, cached: &Cached<StatsPack>) -> bool {
        cached.pack.set == self.catalog_set
    }

    /// Asks the server for a newer pack and its boards. Blocks on the network; runs on the refresh
    /// thread. The cached pack's boards come first, so comps open before any answer, or offline.
    /// Returns whether it has all the server names.
    fn refresh(&self) -> bool {
        self.refresh_boards(|_, files, sample| {
            let _span = buddy_perf::span("stats.load_boards");
            Ok(self.store.load(files, sample))
        });
        let has_pack = self.refresh_pack();
        let has_boards = self.refresh_boards(|client, files, sample| {
            self.store.sync(client, files, sample).map(Some)
        });
        has_pack && has_boards
    }

    /// Swaps in the boards `get` finds for the pack shown, unless they are already in memory. False
    /// when it failed to.
    fn refresh_boards(
        &self,
        get: impl Fn(&Client, &ExplorerFiles, &Sample) -> Result<Option<Boards>, LinkError>,
    ) -> bool {
        let (source, files) = {
            let inner = lock(&self.inner);
            let files = inner.shown.as_ref().and_then(Shown::files_wanted);
            let (Some(source), Some(files)) = (&inner.source, files) else {
                return true;
            };
            (source.clone(), files.clone())
        };
        let found = match get(&source.client, &files, &source.sample) {
            Ok(None) => return true,
            Ok(Some(boards)) => {
                log::info!("ranked boards: {} loaded", boards.len());
                Ok(Loaded::new(files, source.sample.clone(), boards))
            }
            Err(e) => {
                log::warn!("ranked boards: {e}");
                Err(e.to_string())
            }
        };
        let has_them = found.is_ok();
        self.answered(&source, |inner| {
            let Some(shown) = &mut inner.shown else {
                return;
            };
            match found {
                Ok(loaded) => {
                    shown.boards = Some(Arc::new(loaded));
                    shown.boards_error = None;
                }
                // The boards already in memory stay in use, and the next refresh tries again.
                Err(e) => shown.boards_error = Some(e),
            }
        });
        has_them
    }

    /// False when the server couldn't say.
    fn refresh_pack(&self) -> bool {
        let Some(source) = lock(&self.inner).source.clone() else {
            return true;
        };
        let route = StatsPack::route(&source.sample);
        match self.cache.refresh_at(&source.client, &route) {
            Ok((cached, new)) if self.fits(&cached) => {
                if new {
                    let pack = &cached.pack;
                    log::info!(
                        "stats pack: patch {}, {} boards, {} comps, {} units with builds",
                        pack.patch,
                        pack.sampled_boards,
                        pack.comps.len(),
                        pack.builds.len()
                    );
                }
                let pack = Pack::new(cached);
                self.answered(&source, |inner| {
                    inner.status = StatsStatus::Ready;
                    match &mut inner.shown {
                        // The boards of the pack before stay until its own are here.
                        Some(shown) => shown.pack = Arc::new(pack),
                        None => inner.shown = Some(Shown::new(pack)),
                    }
                });
            }
            Ok((cached, _)) => {
                let (set, ours) = (cached.pack.set, self.catalog_set);
                log::info!("stats pack: for set {set}, not the catalog's {ours}; not shown");
                self.answered(&source, |inner| {
                    inner.status = StatsStatus::OtherSet { set };
                    inner.shown = None;
                });
            }
            Err(e) => {
                if e.is_unreachable() {
                    log::info!("stats pack: the server isn't reachable ({e})");
                } else {
                    log::warn!("stats pack: {e}");
                }
                // A new patch's first Challenger games take a while to come in.
                let none = matches!(e, LinkError::Http { status: 404, .. });
                let message = if none && !source.sample.is_whole() {
                    "no games for this rank and region yet".into()
                } else {
                    e.to_string()
                };
                self.answered(&source, |inner| {
                    inner.status = StatsStatus::Error { message };
                });
                return false;
            }
        }
        true
    }

    /// Takes in an answer from `source`, unless another has been picked while it was asked.
    fn answered(&self, source: &Arc<Source>, take_in: impl FnOnce(&mut Inner)) {
        {
            let mut inner = lock(&self.inner);
            let asked = inner.source.as_ref();
            if !asked.is_some_and(|asked| Arc::ptr_eq(asked, source)) {
                return;
            }
            take_in(&mut inner);
        }
        (self.on_change)();
    }

    fn shown(&self) -> Option<Shown> {
        lock(&self.inner).shown.clone()
    }

    pub fn overview(&self) -> StatsOverview {
        let (status, shown) = {
            let inner = lock(&self.inner);
            (inner.status.clone(), inner.shown.clone())
        };
        StatsOverview {
            status,
            fetched_ms: shown.as_ref().map(|s| s.pack.cached.fetched_ms),
            pack: shown.map(|s| s.overview()),
        }
    }

    /// The ranked boards, or why there are none.
    fn boards(&self) -> Result<Arc<Loaded>, String> {
        let Some(shown) = self.shown() else {
            return Err("This needs a catalog server with stats for this set.".into());
        };
        shown
            .boards
            .clone()
            .ok_or_else(|| match shown.boards_status() {
                StatsStatus::Error { message } => message,
                _ => "The ranked boards are still downloading.".into(),
            })
    }

    pub fn builds(&self, unit_id: &str, holding: &[String]) -> Option<Builds> {
        let shown = self.shown()?;
        Some(Builds::of(&shown.pack.cached.pack, unit_id, holding))
    }

    /// Who of a team, given with its +1 traits, has a full build on the ranked boards; nobody while
    /// those aren't here.
    pub fn holders(&self, unit_ids: &[String], bonus_traits: &[String]) -> Vec<String> {
        let Ok(loaded) = self.boards() else {
            return Vec::new();
        };
        let _span = buddy_perf::span("stats.holders");
        loaded.boards.full_builds(unit_ids, bonus_traits)
    }

    /// How the boards that got late placed with this Collab group; `None` when the pack doesn't say.
    /// `group` is sorted, as the pack's are.
    pub fn late_collab(&self, group: &[String]) -> Option<Late> {
        self.shown()?.pack.cached.pack.late_collab(group)
    }

    /// The boards to end on with Sona, the best for this Collab group first.
    pub fn finishes(&self, group: &[String]) -> Vec<Finish> {
        let shown = self.shown();
        shown.map_or_else(Vec::new, |s| s.pack.cached.pack.finishes_for(group))
    }
}
