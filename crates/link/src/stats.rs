//! The stats pack (GET /api/pack): what the catalog server knows from ranked games, in one file
//! the app keeps on disk and reads offline. It holds the comps players run (with the boards they
//! field at each level), every unit's finished item builds, and how each emblem placed. Mirrored by
//! hand from the server's `packContract.ts`; unknown fields are ignored.
//!
//! All of it is the same for every player and keyed to nothing in a match: the planner shows it for
//! the champions and emblems the player picks by hand (docs/compliance.md).
//!
//! [`builds`] ranks a unit's item builds and its next item, given the items it already holds, from
//! the pack's raw triples. Placements are final boards: a delta says how boards with that build
//! placed against boards with other finished builds on the same unit, never what an item will do.

use std::collections::BTreeMap;
use std::io;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::cache::{self, Cached};
use crate::client::{Client, LinkError};
use crate::files::write_json;

/// The stats pack's contract version (`schema` in packContract.ts).
pub const STATS_SCHEMA: u32 = 1;

/// Rows on fewer copies than this say next to nothing: they come last, most played first.
pub const MIN_COPIES: u32 = 25;
/// Rows on fewer copies than this are shown apart and dimmed, never ranked first.
pub const THIN_COPIES: u32 = 100;
/// The spread of placements in a lobby (1 to 8, one each): the standard deviation a row's noise is
/// worked out from.
const PLACEMENT_SD: f64 = 2.291_287_847;
/// The most whole builds listed.
const MAX_BUILDS: usize = 20;
/// Thin builds are listed only to bring the list up to this many.
const FEW_BUILDS: usize = 6;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StatsLineup {
    pub level: u8,
    /// Sorted unit ids; each unit once.
    pub unit_ids: Vec<String>,
    /// Boards that fielded exactly these units at this level.
    pub count: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StatsComp {
    /// Stable within one comp generation only.
    pub key: String,
    pub name: String,
    pub core: Vec<String>,
    pub carries: Vec<String>,
    pub trait_ids: Vec<String>,
    /// Boards assigned to the comp.
    pub count: u32,
    pub avg_place: f64,
    pub top4_rate: f64,
    pub win_rate: f64,
    pub play_rate: f64,
    /// The most common board at each level 7 to 10, ascending; may be empty.
    pub lineups: Vec<StatsLineup>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EmblemComp {
    pub key: String,
    /// The comp's boards holding the emblem.
    pub count: u32,
    /// Against the comp's other boards at the same final level. Lower is better.
    pub delta: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EmblemHolder {
    pub unit_id: String,
    /// Boards where this unit held it.
    pub count: u32,
    /// Against boards at the same level where the unit stood without it. Lower is better.
    pub delta: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StatsEmblem {
    pub item_id: String,
    /// Boards holding at least one.
    pub count: u32,
    pub avg_place: f64,
    /// Against every board at the same final level without it; `None` when no level compares.
    pub delta: Option<f64>,
    pub comps: Vec<EmblemComp>,
    pub holders: Vec<EmblemHolder>,
}

/// One unit's finished builds: `[a, b, c, copies, placement sum]`, `a ≤ b ≤ c` indexes into
/// [`StatsPack::items`].
pub type BuildRows = Vec<[u32; 5]>;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StatsPack {
    pub schema: u32,
    pub set: u32,
    pub patch: String,
    pub platform: String,
    pub lobby_floor_score: u32,
    // Nothing reads these three, so a pack without them is as good.
    #[serde(default)]
    pub patch_start_ms: u64,
    #[serde(default)]
    pub newest_game_ms: u64,
    /// When the server last grouped comps; the pack only changes then.
    #[serde(default)]
    pub generated_ms: u64,
    pub sampled_boards: u32,
    /// Best first.
    pub comps: Vec<StatsComp>,
    /// Craftable completed item ids.
    pub items: Vec<String>,
    pub builds: BTreeMap<String, BuildRows>,
    pub emblems: Vec<StatsEmblem>,
    /// The board files Explorer runs on; `None` from a server that has none.
    #[serde(default)]
    pub explorer: Option<ExplorerFiles>,
}

/// The names of the files at `GET /api/boards/<name>` ([`crate::boards`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExplorerFiles {
    /// Oldest first.
    pub boards: Vec<String>,
    /// The comp of every board in them, in the same order.
    pub comps: String,
}

impl StatsPack {
    /// A problem that makes the pack unusable, for a log line: rows pointing past `items`.
    pub fn problem(&self) -> Option<String> {
        let n = self.items.len() as u32;
        self.builds
            .iter()
            .find(|(_, rows)| rows.iter().any(|r| r[0] >= n || r[1] >= n || r[2] >= n))
            .map(|(unit, _)| format!("{unit}'s builds point past the item list"))
    }
}

// ---------------------------------------------------------------------------------------------
// Ranking builds

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Outcome {
    pub count: u32,
    pub avg_place: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct BuildRow {
    /// One item, or a whole build: the held items first, as held, then the rest.
    pub item_ids: Vec<String>,
    /// Copies that held it.
    pub count: u32,
    pub avg_place: f64,
    /// `avg_place` minus that of every copy the rows were ranked among. Lower is better.
    pub delta: f64,
    /// Under [`THIN_COPIES`]: listed after the ranked rows, never ranked with them.
    pub thin: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Builds {
    pub unit_id: String,
    pub holding: Vec<String>,
    /// Every copy of the unit with three finished items; `None` when the pack has none.
    pub average: Option<Outcome>,
    /// The copies holding every held item; `None` when the pack has none.
    pub held: Option<Outcome>,
    /// Whole builds around the held items.
    pub builds: Vec<BuildRow>,
    /// Every item to add to the held ones that some copy did add, best first.
    pub items: Vec<BuildRow>,
}

#[derive(Default, Clone, Copy)]
struct Acc {
    n: u32,
    sum: u64,
}

impl Acc {
    fn add(&mut self, n: u32, sum: u32) {
        self.n += n;
        self.sum += u64::from(sum);
    }

    fn avg(self) -> f64 {
        self.sum as f64 / f64::from(self.n.max(1))
    }

    fn outcome(self) -> Option<Outcome> {
        (self.n > 0).then(|| Outcome {
            count: self.n,
            avg_place: self.avg(),
        })
    }
}

/// The noise on an average over `n` placements.
fn noise(n: u32) -> f64 {
    PLACEMENT_SD / f64::from(n.max(1)).sqrt()
}

/// What `row` holds beyond `held`; `None` when it lacks one of them. An item held twice needs two
/// copies of it.
fn beyond(row: &[u32; 5], held: &[u32]) -> Option<Vec<u32>> {
    let mut rest = row[..3].to_vec();
    for h in held {
        rest.remove(rest.iter().position(|r| r == h)?);
    }
    Some(rest)
}

/// Best first on `delta` plus its noise, so a big delta on few copies doesn't outrank a solid one
/// on many. Rows under [`THIN_COPIES`] follow, ranked the same way, then those under
/// [`MIN_COPIES`], most played first.
fn rank(pack: &StatsPack, groups: BTreeMap<Vec<u32>, Acc>, average: f64) -> Vec<BuildRow> {
    let mut scored: Vec<(u8, f64, BuildRow)> = groups
        .into_iter()
        .map(|(items, a)| {
            let delta = a.avg() - average;
            let (band, score) = match a.n {
                THIN_COPIES.. => (0, delta + noise(a.n)),
                MIN_COPIES.. => (1, delta + noise(a.n)),
                n => (2, -f64::from(n)),
            };
            let row = BuildRow {
                item_ids: items
                    .iter()
                    .map(|&i| pack.items[i as usize].clone())
                    .collect(),
                count: a.n,
                avg_place: a.avg(),
                delta,
                thin: a.n < THIN_COPIES,
            };
            (band, score, row)
        })
        .collect();
    scored.sort_by(|a, b| {
        a.0.cmp(&b.0)
            .then(a.1.total_cmp(&b.1))
            .then(b.2.count.cmp(&a.2.count))
            .then(a.2.item_ids.cmp(&b.2.item_ids))
    });
    scored.into_iter().map(|(_, _, r)| r).collect()
}

/// Ranks `unit_id`'s whole builds and its next item, for the items it already holds (up to three,
/// by id; the same item may be held more than once).
///
/// Only copies that finished with three craftable items count, and only those holding every held
/// item: each row's delta is against all of those. A copy adds to each distinct item it holds
/// beyond the held ones (A, A, B with A held adds to A and B).
///
/// With three held there is no next item, so the rows are the choices for the third, the held one
/// among them, and only `held` is about all three.
pub fn builds(pack: &StatsPack, unit_id: &str, holding: &[String]) -> Builds {
    let mut out = Builds {
        unit_id: unit_id.to_owned(),
        holding: holding.to_vec(),
        average: None,
        held: None,
        builds: Vec::new(),
        items: Vec::new(),
    };
    let Some(rows) = pack.builds.get(unit_id) else {
        return out;
    };
    let mut all = Acc::default();
    for row in rows {
        all.add(row[3], row[4]);
    }
    out.average = all.outcome();
    let ids: Option<Vec<u32>> = holding
        .iter()
        .map(|id| pack.items.iter().position(|i| i == id).map(|p| p as u32))
        .collect();
    let Some(held) = ids.filter(|h| h.len() <= 3) else {
        return out;
    };

    let kept = &held[..held.len().min(2)];
    let (mut whole, mut among) = (Acc::default(), Acc::default());
    let mut by_build: BTreeMap<Vec<u32>, Acc> = BTreeMap::new();
    let mut by_item: BTreeMap<Vec<u32>, Acc> = BTreeMap::new();
    for row in rows {
        if beyond(row, &held).is_some() {
            whole.add(row[3], row[4]);
        }
        let Some(mut rest) = beyond(row, kept) else {
            continue;
        };
        among.add(row[3], row[4]);
        by_build
            .entry([kept, &rest].concat())
            .or_default()
            .add(row[3], row[4]);
        rest.dedup();
        for item in rest {
            by_item.entry(vec![item]).or_default().add(row[3], row[4]);
        }
    }
    out.held = whole.outcome();
    let builds = rank(pack, by_build, among.avg());
    let solid = builds.iter().filter(|r| !r.thin).count();
    out.builds = builds
        .into_iter()
        .take(solid.clamp(FEW_BUILDS, MAX_BUILDS))
        .collect();
    out.items = rank(pack, by_item, among.avg());
    out
}

// ---------------------------------------------------------------------------------------------
// On disk

/// What the cache file holds.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CachedStats {
    /// The server it came from (`Client::base_url`): a pack is only ever shown for its own server.
    #[serde(default)]
    pub server: String,
    /// The ETag the server sent with it, quotes included.
    pub etag: Option<String>,
    /// When it was last confirmed current (fetched, or answered 304), Unix ms.
    pub fetched_ms: u64,
    pub pack: StatsPack,
}

impl Cached for CachedStats {
    const WHAT: &str = "stats cache";
    const ROUTE: &str = "GET /api/pack";
    const SCHEMA: u32 = STATS_SCHEMA;

    fn schema(&self) -> u32 {
        self.pack.schema
    }

    fn etag(&self) -> Option<&str> {
        self.etag.as_deref()
    }

    fn confirm(&mut self, now_ms: u64) {
        self.fetched_ms = now_ms;
    }
}

/// The stats pack kept on disk, refreshed with `If-None-Match`, so it is there from the first
/// frame and an unchanged pack costs a 304.
pub struct StatsCache {
    path: PathBuf,
}

impl StatsCache {
    /// The cache file's name inside the app's cache directory.
    pub const FILE: &str = "stats.json";

    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }

    /// The cached pack; `None` when there is none, it can't be read, or it is for another
    /// contract version.
    pub fn load(&self) -> Option<CachedStats> {
        cache::load(&self.path)
    }

    /// Writes whole or not at all.
    pub fn store(&self, cached: &CachedStats) -> io::Result<()> {
        write_json(&self.path, cached)
    }

    /// Asks the server for a newer pack than `cached` and stores what comes back. Returns the
    /// pack now current and whether it is new; a pack that couldn't be written is still returned.
    pub fn refresh(
        &self,
        client: &Client,
        cached: Option<CachedStats>,
    ) -> Result<(CachedStats, bool), LinkError> {
        cache::refresh(
            &self.path,
            cached,
            |etag| client.stats_pack(etag),
            |pack, etag, fetched_ms| {
                if let Some(problem) = pack.problem() {
                    return Err(LinkError::Decode(format!("GET /api/pack: {problem}")));
                }
                Ok(CachedStats {
                    server: client.base_url().to_owned(),
                    etag,
                    fetched_ms,
                    pack,
                })
            },
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pack(rows: BuildRows) -> StatsPack {
        StatsPack {
            schema: 1,
            set: 19,
            patch: "19.2".into(),
            platform: "na1".into(),
            lobby_floor_score: 0,
            patch_start_ms: 0,
            newest_game_ms: 0,
            generated_ms: 0,
            sampled_boards: 0,
            comps: vec![],
            items: ["A", "B", "C", "D", "E"].map(String::from).to_vec(),
            builds: BTreeMap::from([("U".to_owned(), rows)]),
            emblems: vec![],
            explorer: None,
        }
    }

    fn held(ids: &[&str]) -> Vec<String> {
        ids.iter().map(|s| s.to_string()).collect()
    }

    fn ids(rows: &[BuildRow]) -> Vec<String> {
        rows.iter().map(|r| r.item_ids.join("")).collect()
    }

    #[test]
    fn next_items_count_each_copy_once_per_distinct_item_beyond_the_held_ones() {
        // A,A,B: 200 copies at 3.0; A,B,C: 400 at 4.0; B,C,D: 400 at 5.0.
        let p = pack(vec![
            [0, 0, 1, 200, 600],
            [0, 1, 2, 400, 1600],
            [1, 2, 3, 400, 2000],
        ]);
        let b = builds(&p, "U", &held(&["A"]));
        assert_eq!(b.average.unwrap().count, 1000);
        // Copies holding A: the first two rows.
        let with = b.held.unwrap();
        assert_eq!(with.count, 600);
        assert!((with.avg_place - 2200.0 / 600.0).abs() < 1e-9);
        let by = |id: &str| b.items.iter().find(|r| r.item_ids == [id]).unwrap();
        // B is in both rows (A,A,B adds to A and B once each; A,B,C to B and C).
        assert_eq!(by("B").count, 600);
        assert_eq!(by("A").count, 200);
        assert_eq!(by("C").count, 400);
        assert_eq!(b.items.len(), 3, "no copy with A held D");
        // Whole builds start with what is held.
        assert_eq!(ids(&b.builds), ["AAB", "ABC"]);
        // Two held: the third item.
        let b = builds(&p, "U", &held(&["B", "A"]));
        assert_eq!(b.held.unwrap().count, 600);
        assert_eq!(ids(&b.items), ["A", "C"]);
        assert_eq!(ids(&b.builds), ["BAA", "BAC"]);
        // The same item held twice needs two copies of it.
        let b = builds(&p, "U", &held(&["A", "A"]));
        assert_eq!(b.held.unwrap().count, 200);
        assert_eq!(ids(&b.items), ["B"]);
    }

    #[test]
    fn three_held_still_rank_the_choices_for_the_third() {
        let p = pack(vec![[0, 0, 1, 200, 600], [0, 1, 2, 400, 1600]]);
        let b = builds(&p, "U", &held(&["A", "B", "C"]));
        assert_eq!(b.held.unwrap().count, 400);
        assert_eq!(ids(&b.items), ["A", "C"]);
        assert_eq!(ids(&b.builds), ["ABA", "ABC"]);
        // Three no copy finished with: nothing for them, the choices still there.
        let b = builds(&p, "U", &held(&["A", "B", "D"]));
        assert_eq!(b.held, None);
        assert_eq!(ids(&b.items), ["A", "C"]);
    }

    #[test]
    fn rows_rank_on_delta_plus_noise_then_thin_ones_then_the_barely_played() {
        // A big delta on 40 copies, a solid one on 2000, a weak one on 1000, and 1.0 on 10.
        let p = pack(vec![
            [0, 1, 2, 40, 40],
            [0, 1, 3, 2000, 7800],
            [1, 2, 3, 1000, 4600],
            [0, 0, 0, 10, 10],
        ]);
        let b = builds(&p, "U", &[]);
        assert_eq!(ids(&b.builds), ["ABD", "BCD", "ABC", "AAA"]);
        assert_eq!(
            b.builds.iter().map(|r| r.thin).collect::<Vec<_>>(),
            [false, false, true, true]
        );
    }

    #[test]
    fn up_to_twenty_solid_builds_are_listed_and_thin_ones_only_fill_the_list_to_six() {
        let every = |copies: u32| -> BuildRows {
            let to_e = |from: u32| from..5;
            to_e(0)
                .flat_map(|a| to_e(a).flat_map(move |b| to_e(b).map(move |c| [a, b, c])))
                .map(|[a, b, c]| [a, b, c, copies, 4 * copies])
                .collect()
        };
        let listed = |rows| {
            let rows = builds(&pack(rows), "U", &[]).builds;
            (rows.len(), rows.iter().filter(|r| r.thin).count())
        };
        assert_eq!(listed(every(200)), (20, 0));
        let solid_first = |solid: usize| [&every(200)[..solid], &every(40)[solid..]].concat();
        assert_eq!(listed(solid_first(2)), (6, 4));
        assert_eq!(listed(solid_first(10)), (10, 0));
    }

    #[test]
    fn unknown_units_and_items_give_nothing() {
        let p = pack(vec![[0, 1, 2, 300, 1200]]);
        assert_eq!(builds(&p, "V", &[]).average, None);
        // Not in the pack, in no build, unknown after two that are in one, and one too many.
        for ids in [&["Z"][..], &["D"], &["A", "B", "Z"], &["A", "B", "C", "A"]] {
            let b = builds(&p, "U", &held(ids));
            assert_eq!(b.average.unwrap().count, 300);
            assert_eq!(b.held, None);
            assert!(b.items.is_empty() && b.builds.is_empty(), "{ids:?}");
        }
    }

    #[test]
    fn a_pack_pointing_past_its_items_is_refused() {
        assert!(pack(vec![[0, 1, 9, 30, 90]]).problem().is_some());
        assert!(pack(vec![[0, 1, 3, 30, 90]]).problem().is_none());
    }
}
