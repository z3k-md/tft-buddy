//! The stats pack: comps, item builds and emblem deltas from the catalog server, and the ranked
//! boards a search and a board's breakdown run on, shown only for what the player picks by hand or
//! has on the planner's board, but for the match's Collab group (`collab_badge.rs`,
//! docs/compliance.md).
//!
//! Unless the server is off in Settings, the cached pack is used at once
//! and a background thread asks the server for a newer one at start, every hour and whenever the
//! URL changes; nothing waits on it. A pack for another set than the catalog's is never shown. The
//! boards the pack names are kept on disk beside it, and every question about them is answered here.
//!
//! The player can have only some of the games counted, by rank and region ([`Sample`]): the server
//! has a pack for each choice, and the boards of the others are left out as they load.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use buddy_link::stats::{StatsComp, StatsEmblem};
use buddy_link::{
    BoardStore, Boards, Breakdown, Builds, Cache, Cached, CatalogRules, Champion, Client, Emblem,
    EmblemSplit, Explored, ExplorerFiles, Filter, Finish, Fit, Holders, Late, Levels, LinkError,
    Rank, RankedBy, Recipe, Sample, SampleAverage, StatsPack, Table, Term, Trait, holders,
};
use buddy_planner::Catalog;
use buddy_planner::catalog::{CatalogItem, CatalogTrait, CatalogUnit, ItemKind, Role};
use buddy_planner::snapshot::STAR_COUNTED;
use serde::Serialize;
use tauri::State;

use crate::locks::lock;
use crate::settings::ServerSettings;
use crate::threads;

/// Sent (with no payload) whenever [`StatsOverview`] changes; the windows ask again.
pub const STATS_EVENT: &str = "stats";
/// How often the server is asked for a newer pack while one is set.
const REFRESH_EVERY: Duration = Duration::from_secs(60 * 60);

/// The items of a full build. Thief's Gloves fill every slot as one, and go on whoever is left.
const FULL_BUILD: usize = 3;

/// Where the stats stand.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case", tag = "kind")]
pub enum StatsStatus {
    /// The server is off in Settings.
    Off,
    /// The server is being asked.
    Loading,
    /// The pack shown is the server's latest.
    Ready,
    /// The last refresh failed; a cached pack, if any, is still shown.
    Error { message: String },
    /// The server's pack is for another set than the catalog; nothing is shown.
    OtherSet { set: u32 },
}

/// What the panel shows of the stats: everything but the ranked builds, which it asks for one unit at
/// a time ([`stats_builds`]).
#[derive(Debug, Clone, Serialize)]
pub struct StatsOverview {
    pub status: StatsStatus,
    /// When the pack shown was last confirmed current, Unix ms.
    pub fetched_ms: Option<u64>,
    pub pack: Option<OverviewPack>,
}

#[derive(Debug, Clone, Serialize)]
pub struct OverviewPack {
    pub set: u32,
    pub patch: String,
    pub platform: String,
    pub lobby_floor_score: u32,
    /// The lowest rank counted, when the server says.
    pub rank: Option<Rank>,
    /// Whose rank that is.
    pub rank_by: RankedBy,
    /// How all of the pack's boards placed; `None` is an average player's.
    pub average: Option<SampleAverage>,
    pub sampled_boards: u32,
    pub comps: Vec<StatsComp>,
    /// The craftable completed items the builds count: the Items tab's.
    pub items: Vec<String>,
    /// The three items each champion does best with, by unit id: the tooltips'.
    pub preferred: BTreeMap<String, Vec<String>>,
    /// Who holds each item most, by item id: the tooltips' too. Artifacts and radiants, with whom
    /// they do most for, are in it once the ranked boards are here.
    pub held_by: Holders,
    pub emblems: Vec<StatsEmblem>,
    /// Which ranked boards a search and an opened comp have to work with, as a name that changes
    /// when they do; `None` until they are here.
    pub explorer_boards: Option<String>,
    /// Whether those are this pack's: while they download, or can't be, the ones before it stay.
    pub explorer_status: StatsStatus,
}

/// The boards in memory, and what they were read from.
struct Loaded {
    files: ExplorerFiles,
    sample: Sample,
    boards: Boards,
    /// [`Boards::special_holders`] of them.
    holders: Holders,
}

impl Loaded {
    fn new(files: ExplorerFiles, sample: Sample, boards: Boards) -> Self {
        let _span = buddy_perf::span("stats.special_holders");
        Self {
            holders: boards.special_holders(),
            files,
            sample,
            boards,
        }
    }

    /// A name that changes when the boards do.
    fn name(&self) -> String {
        if self.sample.is_whole() {
            self.files.comps.clone()
        } else {
            format!("{} {}", self.files.comps, self.sample.name())
        }
    }
}

struct Inner {
    status: StatsStatus,
    /// The server to ask, `None` when none is set (or the URL can't be one).
    client: Option<Client>,
    /// Whose games to ask it for.
    sample: Sample,
    /// Bumped on each change of either, so an answer from the last one is dropped.
    generation: u64,
    /// The last pack this server sent, whatever its set: its ETag makes the next ask a 304.
    last: Option<Arc<Cached<StatsPack>>>,
    /// The pack shown: `last` when it is for the catalog's set.
    current: Option<Arc<Cached<StatsPack>>>,
    /// [`Builds::preferred`] of `current`.
    preferred: BTreeMap<String, Vec<String>>,
    /// [`holders`] of `current`.
    held_by: Holders,
    /// The boards for `current`, or for the pack before it while the new ones download.
    boards: Option<Arc<Loaded>>,
    /// Why the last ones couldn't be fetched, until some are.
    boards_error: Option<String>,
}

impl Inner {
    /// Shows this pack, or none.
    fn show(&mut self, pack: Option<Arc<Cached<StatsPack>>>) {
        self.preferred = pack
            .as_ref()
            .map(|c| Builds::preferred(&c.pack))
            .unwrap_or_default();
        self.held_by = pack.as_ref().map(|c| holders(&c.pack)).unwrap_or_default();
        self.current = pack;
    }

    /// How far along the boards for `current` are.
    fn boards_status(&self) -> StatsStatus {
        let files = self.current.as_ref().and_then(|c| c.pack.explorer.as_ref());
        let Some(files) = files else {
            let message = "This catalog server has no ranked boards.".into();
            return StatsStatus::Error { message };
        };
        if self.boards.as_ref().is_some_and(|b| b.files == *files) {
            StatsStatus::Ready
        } else if let Some(e) = &self.boards_error {
            let message = format!("Couldn't download the ranked boards: {e}");
            StatsStatus::Error { message }
        } else {
            StatsStatus::Loading
        }
    }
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
        catalog: &Catalog,
        settings: &ServerSettings,
    ) -> Arc<Self> {
        let (wake, woken) = mpsc::channel();
        let stats = Arc::new(Self {
            on_change: Box::new(on_change),
            cache: Cache::new(cache_dir),
            store: BoardStore::new(cache_dir.join(BoardStore::DIR), catalog_rules(catalog)),
            catalog_set: catalog.set,
            inner: Mutex::new(Inner {
                status: StatsStatus::Off,
                client: None,
                sample: Sample::default(),
                generation: 0,
                last: None,
                current: None,
                preferred: BTreeMap::new(),
                held_by: Holders::new(),
                boards: None,
                boards_error: None,
            }),
            wake,
        });
        stats.set_server(settings);
        let worker = stats.clone();
        threads::spawn("buddy-stats", "the stats refresh", move || {
            loop {
                worker.refresh();
                match woken.recv_timeout(REFRESH_EVERY) {
                    Ok(()) | Err(RecvTimeoutError::Timeout) => {}
                    Err(RecvTimeoutError::Disconnected) => return,
                }
            }
        });
        stats
    }

    /// Points the stats at the server and sample in `settings`: no server clears them, and new ones
    /// show their own cached pack until the refresh thread has asked it.
    fn set_server(&self, settings: &ServerSettings) {
        let (client, status) = match settings.url() {
            None => (None, StatsStatus::Off),
            Some(url) => match Client::new(url) {
                Ok(c) => (Some(c), StatsStatus::Loading),
                Err(e) => {
                    log::warn!("stats: no server to ask: {e}");
                    let message = e.to_string();
                    (None, StatsStatus::Error { message })
                }
            },
        };
        // Only this server's own pack of this sample, read before the lock (a disk read, no network).
        let last = client.as_ref().and_then(|c| {
            self.cache
                .load()
                .filter(|cached| cached.is_from(c.base_url(), &settings.sample))
                .map(Arc::new)
        });
        {
            let mut inner = lock(&self.inner);
            inner.generation += 1;
            inner.client = client;
            inner.sample = settings.sample.clone();
            inner.show(last.clone().filter(|c| self.fits(c)));
            inner.last = last;
            inner.boards = None;
            inner.boards_error = None;
            inner.status = status;
        }
        (self.on_change)();
    }

    /// Settings were saved: a new server, or for other players' games, is asked at once.
    pub fn settings_changed(&self, old: &ServerSettings, new: &ServerSettings) {
        if old == new {
            return;
        }
        self.set_server(new);
        let _ = self.wake.send(());
    }

    /// Whether a pack is for the catalog's set.
    fn fits(&self, cached: &Cached<StatsPack>) -> bool {
        cached.pack.set == self.catalog_set
    }

    /// Asks the server for a newer pack and its boards. Blocks on the network; runs on the refresh
    /// thread. The cached pack's boards come first, so comps open before any answer, or offline.
    fn refresh(&self) {
        self.refresh_boards(|_, files, sample| {
            let _span = buddy_perf::span("stats.load_boards");
            Ok(self.store.load(files, sample))
        });
        self.refresh_pack();
        self.refresh_boards(|client, files, sample| {
            self.store.sync(client, files, sample).map(Some)
        });
    }

    /// Swaps in the boards `get` finds for the pack shown, unless they are already in memory.
    fn refresh_boards(
        &self,
        get: impl Fn(&Client, &ExplorerFiles, &Sample) -> Result<Option<Boards>, LinkError>,
    ) {
        let (client, generation, files, sample) = {
            let inner = lock(&self.inner);
            let files = inner
                .current
                .as_ref()
                .and_then(|c| c.pack.explorer.clone())
                .filter(|f| inner.boards.as_ref().is_none_or(|b| b.files != *f));
            let (Some(client), Some(files)) = (inner.client.clone(), files) else {
                return;
            };
            (client, inner.generation, files, inner.sample.clone())
        };
        match get(&client, &files, &sample) {
            Ok(Some(boards)) => {
                let loaded = Arc::new(Loaded::new(files, sample, boards));
                let mut inner = lock(&self.inner);
                if inner.generation != generation {
                    return;
                }
                log::info!("ranked boards: {} loaded", loaded.boards.len());
                inner.boards = Some(loaded);
                inner.boards_error = None;
            }
            Ok(None) => return,
            // The boards already in memory stay in use, and the next refresh tries again.
            Err(e) => {
                log::warn!("ranked boards: {e}");
                let mut inner = lock(&self.inner);
                if inner.generation != generation {
                    return;
                }
                inner.boards_error = Some(e.to_string());
            }
        }
        (self.on_change)();
    }

    fn refresh_pack(&self) {
        let (client, generation, last, sample) = {
            let inner = lock(&self.inner);
            let Some(client) = inner.client.clone() else {
                return;
            };
            let last = inner.last.as_deref().cloned();
            (client, inner.generation, last, inner.sample.clone())
        };
        let route = StatsPack::route(&sample);
        let result = self.cache.refresh_at(&route, &client, last);
        {
            let mut inner = lock(&self.inner);
            // The server changed while this one was asked: its answer no longer counts.
            if inner.generation != generation {
                return;
            }
            match result {
                Ok((cached, new)) => {
                    let cached = Arc::new(cached);
                    if !self.fits(&cached) {
                        log::info!(
                            "stats pack: for set {}, not the catalog's {}; not shown",
                            cached.pack.set,
                            self.catalog_set
                        );
                        inner.show(None);
                        inner.status = StatsStatus::OtherSet {
                            set: cached.pack.set,
                        };
                    } else {
                        if new {
                            log::info!(
                                "stats pack: patch {}, {} boards, {} comps, {} units with builds",
                                cached.pack.patch,
                                cached.pack.sampled_boards,
                                cached.pack.comps.len(),
                                cached.pack.builds.len()
                            );
                        }
                        inner.show(Some(cached.clone()));
                        inner.status = StatsStatus::Ready;
                    }
                    inner.last = Some(cached);
                }
                Err(e) => {
                    if e.is_unreachable() {
                        log::info!("stats pack: the server isn't reachable ({e})");
                    } else {
                        log::warn!("stats pack: {e}");
                    }
                    // A new patch's first Challenger games take a while to come in.
                    let none = matches!(e, LinkError::Http { status: 404, .. });
                    let message = if none && !sample.is_whole() {
                        "no games for this rank and region yet".into()
                    } else {
                        e.to_string()
                    };
                    inner.status = StatsStatus::Error { message };
                }
            }
        }
        (self.on_change)();
    }

    pub fn overview(&self) -> StatsOverview {
        let inner = lock(&self.inner);
        let mut held_by = inner.held_by.clone();
        if let Some(loaded) = &inner.boards {
            held_by.extend(loaded.holders.clone());
        }
        StatsOverview {
            status: inner.status.clone(),
            fetched_ms: inner.current.as_ref().map(|c| c.fetched_ms),
            pack: inner.current.as_ref().map(|c| {
                let p = &c.pack;
                OverviewPack {
                    set: p.set,
                    patch: p.patch.clone(),
                    platform: p.platform.clone(),
                    lobby_floor_score: p.lobby_floor_score,
                    rank: p.rank,
                    rank_by: p.rank_by,
                    average: p.average,
                    sampled_boards: p.sampled_boards,
                    comps: p.comps.clone(),
                    items: p.items.clone(),
                    preferred: inner.preferred.clone(),
                    held_by,
                    emblems: p.emblems.clone(),
                    explorer_boards: inner.boards.as_ref().map(|b| b.name()),
                    explorer_status: inner.boards_status(),
                }
            }),
        }
    }

    /// The ranked boards, or why there are none.
    fn boards(&self) -> Result<Arc<Loaded>, String> {
        let inner = lock(&self.inner);
        if let Some(loaded) = &inner.boards {
            return Ok(loaded.clone());
        }
        if inner.current.is_none() {
            return Err("This needs a catalog server with stats for this set.".into());
        }
        Err(match inner.boards_status() {
            StatsStatus::Error { message } => message,
            _ => "The ranked boards are still downloading.".into(),
        })
    }

    pub fn builds(&self, unit_id: &str, holding: &[String]) -> Option<Builds> {
        let current = lock(&self.inner).current.clone()?;
        Some(Builds::of(&current.pack, unit_id, holding))
    }

    /// Who of a team, given with its +1 traits, has a full build on the ranked boards; nobody while
    /// those aren't here, or when hardly anyone plays it.
    pub fn holders(&self, unit_ids: &[String], bonus_traits: &[String]) -> Vec<String> {
        let Ok(loaded) = self.boards() else {
            return Vec::new();
        };
        let _span = buddy_perf::span("stats.holders");
        let found = loaded.boards.breakdown(unit_ids, bonus_traits);
        let units = found.into_iter().flat_map(|b| b.units);
        units
            .filter(|u| u.item_ids.len() >= FULL_BUILD)
            .map(|u| u.unit_id)
            .collect()
    }

    /// How the boards that got late placed with this Collab group; `None` when the pack doesn't say.
    /// `group` is sorted, as the pack's are.
    pub fn late_collab(&self, group: &[String]) -> Option<Late> {
        let current = lock(&self.inner).current.clone()?;
        current.pack.late_collab(group)
    }

    /// The boards to end on with Sona, the best for this Collab group first.
    pub fn finishes(&self, group: &[String]) -> Vec<Finish> {
        let current = lock(&self.inner).current.clone();
        current.map_or_else(Vec::new, |c| c.pack.finishes_for(group))
    }
}

#[tauri::command(rename_all = "snake_case")]
pub fn stats_overview(stats: State<'_, Arc<Stats>>) -> StatsOverview {
    let _span = buddy_perf::span("stats.overview");
    stats.overview()
}

/// The builds for one unit, holding `holding` (completed item ids); `None` with no pack.
#[tauri::command(rename_all = "snake_case")]
pub fn stats_builds(
    stats: State<'_, Arc<Stats>>,
    unit_id: String,
    holding: Vec<String>,
) -> Option<Builds> {
    let _span = buddy_perf::span("stats.builds");
    stats.builds(&unit_id, &holding)
}

/// What the catalog knows of the items, champions and traits on the ranked boards.
fn catalog_rules(catalog: &Catalog) -> CatalogRules {
    let recipe = |i: &CatalogItem| {
        Some(Recipe {
            item: i.id.clone(),
            components: i.components.clone()?,
            completed: i.kind == ItemKind::Completed,
        })
    };
    let emblem = |i: &CatalogItem| {
        let trait_id = i.grants_trait.clone()?;
        let item = i.id.clone();
        (i.kind == ItemKind::Emblem).then_some(Emblem { item, trait_id })
    };
    let champion = |u: &CatalogUnit| Champion {
        id: u.id.clone(),
        cost: u.cost,
        tank: u.role == Role::Tank,
        trait_ids: u.traits.clone(),
    };
    let trait_ = |t: &CatalogTrait| Trait {
        id: t.id.clone(),
        name: t.name.clone(),
        breakpoints: t.breakpoints.clone(),
        unique: t.unique,
        counts_stars: t.id == STAR_COUNTED,
    };
    let of = |kind| {
        let its = catalog.items.iter().filter(move |i| i.kind == kind);
        its.map(|i| i.id.clone()).collect()
    };
    CatalogRules {
        recipes: catalog.items.iter().filter_map(recipe).collect(),
        emblems: catalog.items.iter().filter_map(emblem).collect(),
        artifacts: of(ItemKind::Artifact),
        radiants: of(ItemKind::Radiant),
        champions: catalog.units.iter().map(champion).collect(),
        traits: catalog.traits.iter().map(trait_).collect(),
    }
}

/// `ask` of the ranked boards. Tens of milliseconds over every board, and a few hundred the first
/// time some artifact is asked about: off the threads that keep the panel moving.
async fn on_boards<R: Send + 'static>(
    stats: &Stats,
    span: &'static str,
    ask: impl FnOnce(&Boards) -> R + Send + 'static,
) -> Result<R, String> {
    let loaded = stats.boards()?;
    tauri::async_runtime::spawn_blocking(move || {
        let _span = buddy_perf::span(span);
        ask(&loaded.boards)
    })
    .await
    .map_err(|e| e.to_string())
}

/// The boards to end on with Sona, the best for the match's Collab group first; `unit_ids` is empty
/// while it isn't known.
#[tauri::command(rename_all = "snake_case")]
pub fn stats_finishes(stats: State<'_, Arc<Stats>>, unit_ids: Vec<String>) -> Vec<Finish> {
    stats.finishes(&unit_ids)
}

/// Everything about the past ranked boards with all the player typed, at the final levels picked. Runs on the boards in memory;
/// nothing is sent.
#[tauri::command(rename_all = "snake_case")]
pub async fn stats_explore(
    stats: State<'_, Arc<Stats>>,
    terms: Vec<Term>,
    levels: Option<Levels>,
) -> Result<Explored, String> {
    on_boards(&stats, "stats.explore", move |boards| {
        boards.explore(&terms, levels.unwrap_or_default())
    })
    .await?
    .map_err(|e| e.to_string())
}

/// Everything on the past ranked boards the player's filters leave, at the final levels picked, for
/// Explorer to list. Runs on the boards in memory; nothing is sent.
#[tauri::command(rename_all = "snake_case")]
pub async fn stats_table(
    stats: State<'_, Arc<Stats>>,
    filters: Vec<Filter>,
    levels: Option<Levels>,
) -> Result<Table, String> {
    on_boards(&stats, "stats.table", move |boards| {
        boards.table(&filters, levels.unwrap_or_default())
    })
    .await?
    .map_err(|e| e.to_string())
}

/// What a champion would change on the board in the planner, by the past ranked boards that ended at
/// `levels`. Runs on the boards in memory; nothing is sent.
#[tauri::command(rename_all = "snake_case")]
pub async fn stats_fit(
    stats: State<'_, Arc<Stats>>,
    team: Vec<String>,
    unit_id: String,
    levels: Option<Levels>,
) -> Result<Fit, String> {
    on_boards(&stats, "stats.fit", move |boards| {
        boards.fit(&team, &unit_id, levels.unwrap_or_default())
    })
    .await
}

/// How the board in the planner placed in past ranked games, the best items on it and what would change
/// it; `None` when hardly anyone plays it. Runs on the boards in memory; nothing is sent.
#[tauri::command(rename_all = "snake_case")]
pub async fn stats_breakdown(
    stats: State<'_, Arc<Stats>>,
    unit_ids: Vec<String>,
    bonus_traits: Vec<String>,
) -> Result<Option<Breakdown>, String> {
    on_boards(&stats, "stats.breakdown", move |boards| {
        boards.breakdown(&unit_ids, &bonus_traits)
    })
    .await
}

/// Every comp's numbers with an emblem on the board, and without.
#[tauri::command(rename_all = "snake_case")]
pub async fn stats_emblem_split(stats: State<'_, Arc<Stats>>) -> Result<Vec<EmblemSplit>, String> {
    on_boards(&stats, "stats.emblem_split", Boards::emblem_split).await
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::io::{BufRead, BufReader, Write};
    use std::net::TcpListener;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::mpsc::Receiver;

    use super::*;
    use buddy_link::{HeldBy, LateBoards, StatsCollab};

    const SET: u32 = 19;

    fn pack(set: u32, patch: &str) -> StatsPack {
        StatsPack {
            schema: 1,
            set,
            patch: patch.into(),
            platform: "na1".into(),
            lobby_floor_score: 0,
            rank: None,
            rank_by: RankedBy::default(),
            average: None,
            patch_start_ms: 0,
            newest_game_ms: 0,
            generated_ms: 0,
            sampled_boards: 0,
            comps: vec![],
            items: vec![],
            builds: BTreeMap::new(),
            emblems: vec![],
            collab: Some(vec![]),
            finishes: Some(vec![]),
            explorer: None,
        }
    }

    /// A catalog server that sends the pack `answer` gives, or an error for `None`.
    fn server(answer: impl Fn() -> Option<StatsPack> + Send + 'static) -> ServerSettings {
        serve(move |_| answer().map(|pack| serde_json::to_vec(&pack).unwrap()))
    }

    /// A catalog server that sends what `answer` gives for the path asked, or an error for `None`.
    fn serve(answer: impl Fn(&str) -> Option<Vec<u8>> + Send + 'static) -> ServerSettings {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let server_url = format!("http://{}", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                let request: Vec<String> = BufReader::new(stream.try_clone().unwrap())
                    .lines()
                    .map_while(Result::ok)
                    .take_while(|line| !line.is_empty())
                    .collect();
                // "GET /api/pack HTTP/1.1"
                let path = request[0].split(' ').nth(1).unwrap();
                let (status, body) = match answer(path) {
                    Some(body) => ("200 OK", body),
                    None => ("500 Internal Server Error", vec![]),
                };
                let _ = write!(
                    stream,
                    "HTTP/1.1 {status}\r\ncontent-length: {}\r\nconnection: close\r\n\r\n",
                    body.len()
                );
                let _ = stream.write_all(&body);
            }
        });
        ServerSettings {
            server_url,
            ..ServerSettings::default()
        }
    }

    /// A server that says when it's asked, and answers with `pack` once told to.
    fn held(pack: StatsPack) -> (ServerSettings, Receiver<()>, Sender<()>) {
        let (asked, asks) = mpsc::channel();
        let (go, wait) = mpsc::channel::<()>();
        let settings = server(move || {
            let _ = asked.send(());
            let _ = wait.recv();
            Some(pack.clone())
        });
        (settings, asks, go)
    }

    /// An empty cache folder, or one holding `cached`, sent by the server it's paired with.
    fn cache_dir(name: &str, cached: Option<(&ServerSettings, StatsPack)>) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("buddy-stats-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        if let Some((from, pack)) = cached {
            Cache::new(&dir)
                .store(&Cached {
                    server: Some(from.server_url.clone()),
                    route: None,
                    etag: None,
                    fetched_ms: 5,
                    pack,
                })
                .unwrap();
        }
        dir
    }

    /// The stats started, and a word each time they change: the first is already taken.
    fn start(dir: &Path, settings: &ServerSettings) -> (Arc<Stats>, Receiver<()>) {
        let (tx, changes) = mpsc::channel();
        let on_change = move || {
            let _ = tx.send(());
        };
        let mut catalog = Catalog::bundled();
        catalog.set = SET;
        let stats = Stats::start(on_change, dir, &catalog, settings);
        next(&changes);
        (stats, changes)
    }

    fn next(signals: &Receiver<()>) {
        signals.recv_timeout(Duration::from_secs(10)).unwrap();
    }

    /// A pack of this patch that names its own files of ranked boards.
    fn pack_with_boards(patch: &str) -> StatsPack {
        StatsPack {
            explorer: Some(ExplorerFiles {
                boards: vec![format!("boards-{patch}.bin")],
                comps: format!("comps-{patch}.bin"),
                samples: Some(format!("samples-{patch}.bin")),
            }),
            ..pack(SET, patch)
        }
    }

    /// A file of ranked boards, or of their comps: `boards` boards with no units, on no known comp.
    fn board_file(path: &str, boards: usize) -> Vec<u8> {
        let (header, columns) = if path.contains("samples") {
            // One Master, in Korea; the rest are Emerald, in NA.
            let header = format!(
                r#"{{"ranks":["emerald","diamond","master"],"regions":["na","kr"],"boards":{boards}}}"#
            );
            let mut players = vec![0; boards];
            players[0] = 2 | 1 << 4;
            (header, players)
        } else if path.contains("comps") {
            (
                format!(r#"{{"comps":[],"boards":{boards}}}"#),
                vec![255; boards],
            )
        } else {
            let header =
                format!(r#"{{"units":[],"items":[],"boards":{boards},"copies":0,"held":0}}"#);
            (header, vec![0; 2 * boards])
        };
        let length = (header.len() as u32).to_le_bytes();
        [b"TFTB", &length[..], header.as_bytes(), &columns].concat()
    }

    /// How many ranked boards a question is asked of, or what the player is told.
    fn asked_of(stats: &Stats) -> Result<usize, String> {
        tauri::async_runtime::block_on(on_boards(stats, "test", Boards::len))
    }

    /// The name the UI knows the boards in use by.
    fn boards_status(stats: &Stats) -> StatsStatus {
        stats.overview().pack.unwrap().explorer_status
    }

    fn boards_named(stats: &Stats) -> Option<String> {
        stats.overview().pack?.explorer_boards
    }

    /// What the UI is sent, one of each status, as src/planner/stats.test.ts also reads it. The
    /// comps and emblems are the pack's own, held to the UI's types by the link crate's stats.json.
    #[test]
    fn the_overview_reaches_the_ui_in_the_shape_it_reads() {
        let empty = |status| StatsOverview {
            status,
            fetched_ms: None,
            pack: None,
        };
        let ready = StatsOverview {
            status: StatsStatus::Ready,
            fetched_ms: Some(1_798_000_000_000),
            pack: Some(OverviewPack {
                set: SET,
                patch: "19.2".into(),
                platform: "na1".into(),
                lobby_floor_score: 2000,
                rank: Some(Rank::Master),
                rank_by: RankedBy::Lobby,
                average: Some(SampleAverage {
                    avg_place: 4.37,
                    top4_rate: 0.53,
                    win_rate: 0.14,
                }),
                sampled_boards: 215_224,
                comps: vec![],
                items: vec!["DA_InfinityEdge".into()],
                preferred: BTreeMap::from([(
                    "DA_Jhin19".into(),
                    ["DA_InfinityEdge", "DA_InfinityEdge", "DA_LastWhisper"]
                        .map(String::from)
                        .to_vec(),
                )]),
                held_by: Holders::from([(
                    "DA_InfinityEdge".into(),
                    vec![
                        HeldBy {
                            unit_id: "DA_Jhin19".into(),
                            count: 5569,
                            delta: -0.03,
                        },
                        HeldBy {
                            unit_id: "DA_Draven19".into(),
                            count: 1200,
                            delta: 0.12,
                        },
                    ],
                )]),
                emblems: vec![],
                explorer_boards: Some("comps-1.bin".into()),
                explorer_status: StatsStatus::Ready,
            }),
        };
        let sent = [
            empty(StatsStatus::Off),
            empty(StatsStatus::Loading),
            ready,
            empty(StatsStatus::Error {
                message: "the server answered 500".into(),
            }),
            empty(StatsStatus::OtherSet { set: SET + 1 }),
        ];
        let fixture: serde_json::Value =
            serde_json::from_str(include_str!("../../tests/fixtures/stats_overviews.json"))
                .unwrap();
        assert_eq!(serde_json::to_value(sent).unwrap(), fixture);
    }

    /// The status, and the patch of the pack shown.
    fn shown(stats: &Stats) -> (StatsStatus, Option<String>) {
        let overview = stats.overview();
        (overview.status, overview.pack.map(|p| p.patch))
    }

    #[test]
    fn a_cached_pack_shows_at_once_but_only_for_the_server_it_came_from() {
        let (ours, _asks, _go) = held(pack(SET, "new"));
        let (other, _other_asks, _other_go) = held(pack(SET, "new"));
        let dir = cache_dir("cached", Some((&ours, pack(SET, "cached"))));
        let (stats, _changes) = start(&dir, &ours);
        assert_eq!(shown(&stats), (StatsStatus::Loading, Some("cached".into())));
        let (stats, _changes) = start(&dir, &other);
        assert_eq!(shown(&stats), (StatsStatus::Loading, None));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_collab_group_is_found_by_its_champions() {
        let ids = |names: [&str; 2]| names.map(String::from).to_vec();
        let late = LateBoards {
            collab: [10; 8],
            others: [10; 8],
        };
        let group = StatsCollab {
            unit_ids: ids(["Gnar", "Mel"]),
            late,
        };
        let ours = server(move || {
            Some(StatsPack {
                collab: Some(vec![group.clone()]),
                ..pack(SET, "new")
            })
        });
        let dir = cache_dir("collab", None);
        let (stats, changes) = start(&dir, &ours);
        assert_eq!(stats.late_collab(&ids(["Gnar", "Mel"])), None);
        while stats.overview().status != StatsStatus::Ready {
            next(&changes);
        }
        assert!(stats.late_collab(&ids(["Gnar", "Mel"])).is_some());
        assert_eq!(stats.late_collab(&ids(["Gnar", "Sona"])), None);
    }

    #[test]
    fn an_answer_from_the_server_before_is_dropped() {
        let (old, old_asks, old_go) = held(pack(SET, "old"));
        let (new, new_asks, new_go) = held(pack(SET, "new"));
        let dir = cache_dir("generation", None);
        let (stats, changes) = start(&dir, &old);
        next(&old_asks);
        // Another server is named while the first is still answering.
        stats.settings_changed(&old, &new);
        next(&changes);
        old_go.send(()).unwrap();
        // The new one is asked only once the old one's answer is dealt with.
        next(&new_asks);
        assert_eq!(shown(&stats), (StatsStatus::Loading, None));
        new_go.send(()).unwrap();
        next(&changes);
        assert_eq!(shown(&stats), (StatsStatus::Ready, Some("new".into())));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_pack_for_another_set_is_never_shown() {
        let next_set = server(|| Some(pack(SET + 1, "new")));
        let dir = cache_dir("other-set", Some((&next_set, pack(SET, "cached"))));
        let (stats, changes) = start(&dir, &next_set);
        next(&changes);
        assert_eq!(
            shown(&stats),
            (StatsStatus::OtherSet { set: SET + 1 }, None)
        );
        // Nor from the cache at the next start.
        let (stats, _changes) = start(&dir, &next_set);
        assert_eq!(shown(&stats).1, None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn without_ranked_boards_the_player_is_told_why() {
        let none = server(|| Some(pack(SET, "new")));
        let dir = cache_dir("no-boards", None);
        let (stats, changes) = start(&dir, &none);
        next(&changes);
        assert_eq!(
            asked_of(&stats),
            Err("This catalog server has no ranked boards.".into())
        );
        stats.settings_changed(
            &none,
            &ServerSettings {
                server_url: "off".into(),
                ..ServerSettings::default()
            },
        );
        assert_eq!(
            asked_of(&stats),
            Err("This needs a catalog server with stats for this set.".into())
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn ranked_boards_answer_once_theyre_here_and_until_newer_ones_are() {
        let (go, wait) = mpsc::channel::<()>();
        let packs = Cell::new(0);
        let settings = serve(move |path| {
            if path == "/api/pack" {
                packs.set(packs.get() + 1);
                let pack = pack_with_boards(&packs.get().to_string());
                return Some(serde_json::to_vec(&pack).unwrap());
            }
            if path.contains("/boards-") {
                let _ = wait.recv();
            }
            Some(board_file(
                path,
                if path.contains("-1.bin") { 3 } else { 5 },
            ))
        });
        let dir = cache_dir("boards", None);
        let (stats, changes) = start(&dir, &settings);
        next(&changes);
        assert_eq!(shown(&stats).1.as_deref(), Some("1"));
        let waiting = Err("The ranked boards are still downloading.".into());
        assert_eq!((asked_of(&stats), boards_named(&stats)), (waiting, None));
        go.send(()).unwrap();
        next(&changes);
        let first = (Ok(3), Some("comps-1.bin".into()));
        assert_eq!((asked_of(&stats), boards_named(&stats)), first);

        // The next pack names newer ones: the old ones answer while they download.
        stats.wake.send(()).unwrap();
        next(&changes);
        assert_eq!(shown(&stats).1.as_deref(), Some("2"));
        assert_eq!((asked_of(&stats), boards_named(&stats)), first);
        assert_eq!(boards_status(&stats), StatsStatus::Loading);
        go.send(()).unwrap();
        next(&changes);
        let newer = (Ok(5), Some("comps-2.bin".into()));
        assert_eq!((asked_of(&stats), boards_named(&stats)), newer);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn another_rank_gets_its_own_pack_and_only_its_boards() {
        let whole = serve(|path| {
            let patch = match path {
                "/api/pack" => "whole",
                "/api/packs/master-na-euw-kr" => "masters",
                _ if path.starts_with("/api/packs/") => return None,
                _ => return Some(board_file(path, 3)),
            };
            let pack = StatsPack {
                patch: patch.into(),
                ..pack_with_boards("1")
            };
            Some(serde_json::to_vec(&pack).unwrap())
        });
        let masters = ServerSettings {
            sample: Sample {
                rank: Rank::Master,
                ..Sample::default()
            },
            ..whole.clone()
        };
        let dir = cache_dir("sample", None);
        let (stats, changes) = start(&dir, &whole);
        let wait_for = |boards: usize| {
            while asked_of(&stats) != Ok(boards) {
                next(&changes);
            }
        };
        wait_for(3);
        assert_eq!(shown(&stats).1.as_deref(), Some("whole"));
        assert_eq!(boards_named(&stats), Some("comps-1.bin".into()));

        stats.settings_changed(&whole, &masters);
        // The other sample's numbers never pass for this one's.
        assert_ne!(shown(&stats).1.as_deref(), Some("whole"));
        wait_for(1);
        assert_eq!(shown(&stats).1.as_deref(), Some("masters"));
        let named = Some("comps-1.bin master-na-euw-kr".into());
        assert_eq!(boards_named(&stats), named);
        // Kept for the next start, which shows it at once.
        let (again, _changes) = start(&dir, &masters);
        assert_eq!(shown(&again).1.as_deref(), Some("masters"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn ranked_boards_that_cant_be_fetched_say_so_until_they_are() {
        let up = Arc::new(AtomicBool::new(false));
        let is_up = up.clone();
        let settings = serve(move |path| match path {
            "/api/pack" => Some(serde_json::to_vec(&pack_with_boards("1")).unwrap()),
            _ => is_up.load(Ordering::SeqCst).then(|| board_file(path, 3)),
        });
        let dir = cache_dir("boards-failed", None);
        let (stats, changes) = start(&dir, &settings);
        next(&changes);
        assert_eq!(boards_status(&stats), StatsStatus::Loading);
        // The panel is told of the failure without asking.
        next(&changes);
        let told = asked_of(&stats).unwrap_err();
        let message = told.clone();
        assert_eq!(boards_status(&stats), StatsStatus::Error { message });
        assert!(
            told.starts_with("Couldn't download the ranked boards: "),
            "{told}"
        );
        up.store(true, Ordering::SeqCst);
        stats.wake.send(()).unwrap();
        while asked_of(&stats).is_err() {
            next(&changes);
        }
        assert_eq!(asked_of(&stats), Ok(3));
        assert_eq!(boards_status(&stats), StatsStatus::Ready);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_failed_refresh_keeps_the_pack_and_turning_stats_off_clears_it() {
        let broken = server(|| None);
        let dir = cache_dir("failed", Some((&broken, pack(SET, "cached"))));
        let (stats, changes) = start(&dir, &broken);
        next(&changes);
        let (status, patch) = shown(&stats);
        assert!(matches!(status, StatsStatus::Error { .. }), "{status:?}");
        assert_eq!(patch.as_deref(), Some("cached"));
        assert!(stats.builds("DA_Jinx19", &[]).is_some());

        let off = ServerSettings {
            server_url: "off".into(),
            ..ServerSettings::default()
        };
        stats.settings_changed(&broken, &off);
        next(&changes);
        assert_eq!(shown(&stats), (StatsStatus::Off, None));
        assert!(stats.builds("DA_Jinx19", &[]).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
