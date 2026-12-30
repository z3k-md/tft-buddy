//! Collects cuts for the labelled dataset the pipelines are scored against.
//!
//! A cut is kept when its *pixels* are new, whatever its pipeline read: a pipeline stuck on a
//! wrong answer still gets the cuts it fails on. Each region keeps at most one cut every
//! [`MIN_GAP_MS`], and never one that looks like a cut it already kept that game
//! ([`DUPLICATE_BELOW`]), so a long stretch of the same screen costs one cut. A region that fills
//! its [`PER_GAME`] drops every other cut (never one with a label or a vote) and doubles its gap,
//! so its cuts span the whole game.
//!
//! A board cut goes in only while the board pipeline reads a planning board: fights and scouting
//! move too fast to label and show other players' units, and the board is the largest cut. So
//! its misses still get labelled, a board cut read as anything else goes in a sample of its own,
//! apart from the region's count and its thinning: at most [`REJECTED_PER_REASON`] cuts of
//! each reason it wasn't read ([`crate::pipelines::board::Phase`]) and [`REJECTED_PER_GAME`]
//! in all, [`REJECTED_GAP_MS`] apart.
//!
//! Nothing is kept while no match is on screen: a cut goes in only within [`HUD_GONE_MS`] of some
//! pipeline reading a value off the HUD ([`Reading::shows_match`]). Between matches the same spots
//! of the window show the lobby, the results, the friends list and chats.
//!
//! The dataset is `<root>/<game>/<region>/<t_ms>.png` and `.json` (the cut's meta and what its
//! pipeline read). A game is one match: the game process (`YYYY-MM-DD-p<pid>`, the day it was
//! first captured) for its first match, and `-m<unix s>` after it for each later one, since TFT
//! plays match after match in one process. The hub says when a new match begins
//! ([`crate::matches`]); what the old folder collected after the old match was last seen under
//! way (the lobby, the new match's first rounds) moves to the new one. A restart of the app or of
//! the capture mid-match keeps filling the newest folder.
//!
//! Labelling adds votes (`label`) and the true answer (`expect`) to each cut's JSON, and
//! marks the game labelled ([`LABELLED_MARK`]). The newest [`UNLABELLED_KEPT`] unlabelled games
//! are kept and older ones dropped; a game with the mark, or any label or vote in it, never is, nor
//! one that is held out ([`HELD_OUT_MARK`]) or has an empty file named [`KEEP_MARK`].
//!
//! The moments that are over too fast for these cuts are kept as bursts ([`crate::burst`]).
//!
//! The collector is one writer: every lane's cuts, and every change of folder, go through one
//! lock, so no lane writes into a folder being moved or picks up one half moved. Each cut is
//! kept only in the hub's epoch it was captured in ([`crate::matches::Epoch`]): a read that
//! finishes after a restart or a new match keeps nothing.
//!
//! The hub changes folders with its state locked, and every lane offers its cuts here, so what takes
//! long is done on a thread of its own ([`Collector::catch_up`]): going through the pictures a match's
//! folder already holds, and dropping old games. A region keeps nothing until its own are known.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use crate::bench::{HELD_OUT_MARK, being_labelled, cut_id};
use crate::burst::{self, Bursts};
use crate::cut::{Cut, Region, difference};
use crate::matches::{NewMatch, shows_hurt};
use crate::state::{BoardRead, Reading};

/// The least time between two kept cuts of a region at the start of a game.
pub const MIN_GAP_MS: u64 = 25_000;
/// The most cuts a region keeps from one game; reaching it thins them out.
pub const PER_GAME: usize = 80;
/// A cut no cell of which is this far from one already kept is the same picture.
pub const DUPLICATE_BELOW: u8 = 12;
/// Unlabelled games kept (a game is up to ~60 MB, mostly shop bands); older ones are deleted
/// when a new game starts.
pub const UNLABELLED_KEPT: usize = 20;
/// The file labelling leaves in a game's folder once any of its cuts is labelled.
pub const LABELLED_MARK: &str = ".labelled";
/// The file that keeps a game from being dropped, whatever is in it.
pub const KEEP_MARK: &str = ".keep";

/// The most board cuts not read as a planning board kept from one game for each reason, and in
/// all.
pub const REJECTED_PER_REASON: usize = 2;
pub const REJECTED_PER_GAME: usize = 8;
/// The least time between two kept board cuts not read as a planning board.
pub const REJECTED_GAP_MS: u64 = 60_000;

/// How long after a value was last read off the HUD cuts are still kept.
pub const HUD_GONE_MS: u64 = 5_000;

/// Which sample a cut would go in, by what its pipeline read: a board cut not read as a planning
/// board goes in the sample of those, under the reason; every other cut in its region's.
fn rejected_reason(reading: &Reading) -> Option<&'static str> {
    match reading {
        Reading::Board {
            board: None, phase, ..
        } => Some(phase.name()),
        _ => None,
    }
}

/// The reason a kept cut's JSON says its board wasn't read, if it's in that sample.
fn rejected_reason_in(json: &serde_json::Value) -> Option<String> {
    let reading = &json["reading"];
    if reading["region"] != "board" || !reading["board"].is_null() {
        return None;
    }
    let phase = &reading["phase"];
    let name = phase.as_str().or_else(|| phase["not"].as_str())?;
    Some(name.to_string())
}

/// The dataset folder and the match being collected, shared by every lane.
pub struct Collector {
    store: Arc<Mutex<Store>>,
    bursts: Bursts,
    root: PathBuf,
}

const DAY_MS: u64 = 86_400_000;

/// Which match the collector is filling, and what each region has kept of it.
#[derive(Default)]
struct Store {
    /// The hub's epoch this is filling; a cut from any other is dropped.
    generation: u64,
    /// The game process, and its folder name: kept while the same process runs, past midnight.
    pid: Option<u32>,
    base: Option<String>,
    /// The current match's folder.
    game: Option<String>,
    /// Cuts captured at or before this belong to the match before.
    after_ms: Option<u64>,
    /// When a value was last read off the HUD, by its cut's capture time.
    hud_ms: Option<u64>,
    /// What each region has kept of the current match.
    logs: HashMap<Region, RegionLog>,
    /// The regions whose folder holds cuts that aren't in `logs` yet: they keep nothing.
    loading: HashSet<Region>,
}

impl Store {
    /// Takes in what a region had kept, loaded for the epoch `generation`; says whether that's
    /// still the one.
    fn loaded(&mut self, generation: u64, region: Region, log: RegionLog) -> bool {
        let current = self.generation == generation;
        if current {
            self.logs.insert(region, log);
            self.loading.remove(&region);
        }
        current
    }
}

fn locked(store: &Mutex<Store>) -> MutexGuard<'_, Store> {
    store.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Collector {
    pub fn new(root: PathBuf) -> Self {
        Self {
            store: Arc::default(),
            bursts: Bursts::new(root.clone()),
            root,
        }
    }

    fn store(&self) -> MutexGuard<'_, Store> {
        locked(&self.store)
    }

    /// The match folder being filled, if any.
    pub fn game(&self) -> Option<String> {
        self.store().game.clone()
    }

    /// The game's folder name: the day (UTC) of `t_ms` and the game's process id.
    pub fn game_name(pid: u32, t_ms: u64) -> String {
        let (y, m, d) = civil_date(t_ms / DAY_MS);
        format!("{y:04}-{m:02}-{d:02}-p{pid}")
    }

    /// The capture (re)started on the game process `pid` at `t_ms`, as the hub's epoch
    /// `generation`: collects into its newest match's folder from now on, and drops the oldest
    /// unlabelled games past [`UNLABELLED_KEPT`]. The same process keeps its folder name across
    /// midnight.
    ///
    /// Returns when that folder last showed the match under way, from the newest player list it
    /// kept that did: a restart between two matches must still see the next one start.
    pub fn start_run(&self, generation: u64, pid: u32, t_ms: u64) -> Option<u64> {
        let mut store = self.store();
        let base = match (&store.base, store.pid) {
            (Some(base), Some(p)) if p == pid => base.clone(),
            // The app was restarted: past midnight, the game's folder has yesterday's date.
            _ => {
                let yesterday = Self::game_name(pid, t_ms.saturating_sub(DAY_MS));
                let kept = self.root.join(&yesterday).is_dir();
                if kept {
                    yesterday
                } else {
                    Self::game_name(pid, t_ms)
                }
            }
        };
        let game = newest_match(&self.root, &base);
        let hurt_ms = last_hurt(&self.root.join(&game).join(Region::Players.name()));
        // The same match after a gap: what it kept is known, and loading it takes a while.
        let same = store.game.as_ref() == Some(&game);
        let logs = same.then(|| std::mem::take(&mut store.logs));
        *store = Store {
            generation,
            pid: Some(pid),
            base: Some(base),
            game: Some(game.clone()),
            logs: logs.unwrap_or_default(),
            ..Store::default()
        };
        self.bursts.turn_to(generation, &game);
        self.catch_up(&mut store, game);
        hurt_ms
    }

    /// On a thread of its own, loads what the regions have already kept in the match's folder
    /// `game`, then drops the oldest unlabelled games. Cuts read meanwhile aren't kept, in the
    /// regions still to be loaded; what is loaded for an epoch that is over is dropped.
    fn catch_up(&self, store: &mut Store, game: String) {
        let folder = self.root.join(&game);
        let holds_any = |region: &Region| {
            fs::read_dir(folder.join(region.name())).is_ok_and(|mut files| files.next().is_some())
        };
        let regions: Vec<Region> = Region::ALL
            .into_iter()
            .filter(|region| !store.logs.contains_key(region) && holds_any(region))
            .collect();
        store.loading = regions.iter().copied().collect();
        let generation = store.generation;
        let (store, root) = (self.store.clone(), self.root.clone());
        let work = move || {
            for region in regions {
                let log = {
                    let _span = buddy_perf::span_of("collect.load", region.name());
                    RegionLog::load(&folder.join(region.name()))
                };
                // The epoch that followed goes through its own match's folder, and drops old games.
                if !locked(&store).loaded(generation, region, log) {
                    return;
                }
            }
            let _span = buddy_perf::span("collect.prune");
            prune_games(&root, &game);
        };
        let thread = std::thread::Builder::new().name("collector".into());
        if let Err(e) = thread.spawn(work) {
            eprintln!("no old games are dropped, nor cuts kept beside those of before: {e}");
        }
    }

    /// A new match began in the same game process, as the hub's epoch `generation`: collects into
    /// a folder of its own from now on, and moves what the old folder collected after the old
    /// match was last seen under way into it. A labelled cut moves only once the new folder is
    /// marked labelled too.
    pub fn new_match(&self, generation: u64, m: NewMatch) -> Result<(), String> {
        let mut store = self.store();
        store.generation = generation;
        store.logs.clear();
        let Some(base) = store.base.clone() else {
            return Ok(());
        };
        let game = format!("{base}-m{}", m.at_ms / 1000);
        let old = store.game.replace(game.clone());
        store.after_ms = Some(m.since_ms);
        let moved = match old {
            Some(old) if old != game => {
                let (old, new) = (self.root.join(old), self.root.join(&game));
                let bursts = burst::move_after(&old, &new, m.since_ms).map_err(|e| e.to_string());
                move_cuts_after(&old, &new, m.since_ms).and(bursts)
            }
            _ => Ok(()),
        };
        self.bursts.turn_to(generation, &game);
        self.catch_up(&mut store, game);
        moved
    }

    /// Takes note of a board cut read in the hub's epoch `generation`, its units named as in `live`,
    /// for the bursts ([`crate::burst`]). It writes nothing itself and waits for no other lane.
    pub fn saw_board(&self, generation: u64, cut: &Arc<Cut>, live: Option<BoardRead>) {
        self.bursts.saw(generation, cut, live);
    }

    #[cfg(test)]
    pub(crate) fn bursts_taken(&self) -> Vec<(u64, burst::Why)> {
        self.bursts.taken()
    }

    /// Keeps the cut, read as `reading` in the hub's epoch `generation`, if it's new enough;
    /// says whether it did.
    pub fn offer(
        &self,
        generation: u64,
        cut: &Cut,
        print: &[u8],
        reading: &Reading,
    ) -> Result<bool, String> {
        let rejected = rejected_reason(reading);
        let mut store = self.store();
        let t = cut.meta.t_ms;
        if store.generation != generation || store.after_ms.is_some_and(|after| t <= after) {
            return Ok(false);
        }
        if reading.shows_match() {
            store.hud_ms = store.hud_ms.max(Some(t));
        }
        if store.hud_ms.is_none_or(|hud| t > hud + HUD_GONE_MS) {
            return Ok(false);
        }
        let Some(game) = store.game.clone() else {
            return Ok(false);
        };
        if store.loading.contains(&cut.region()) {
            return Ok(false);
        }
        let dir = self.root.join(game).join(cut.region().name());
        let log = store.logs.entry(cut.region()).or_default();
        let wanted = match rejected {
            Some(why) => log.wants_rejected(t, print, why),
            None => log.wants(t, print),
        };
        if !wanted {
            return Ok(false);
        }
        if rejected.is_none() && log.kept.len() >= PER_GAME {
            // Full: thin to every other cut and double the gap, so the cuts keep spanning the
            // whole game however long it runs.
            log.thin(&dir, &being_labelled(&self.root));
        }
        fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let extra = serde_json::json!({ "reading": reading, "values": reading.values() });
        cut.save(&dir.join(t.to_string()), extra)?;
        match rejected {
            Some(why) => log.rejected.push((t, print.to_vec(), why.to_string())),
            None => log.kept.push((t, print.to_vec())),
        }
        Ok(true)
    }
}

/// What one region has kept of the current match.
struct RegionLog {
    /// The kept cuts' times and fingerprints, oldest first.
    kept: Vec<(u64, Vec<u8>)>,
    /// The kept board cuts not read as a planning board, and why, oldest first: apart from
    /// `kept`, never thinned.
    rejected: Vec<(u64, Vec<u8>, String)>,
    /// The least time between kept cuts now: [`MIN_GAP_MS`], doubled at each thinning.
    gap: u64,
}

impl Default for RegionLog {
    fn default() -> Self {
        Self {
            kept: Vec::new(),
            rejected: Vec::new(),
            gap: MIN_GAP_MS,
        }
    }
}

impl RegionLog {
    /// What a region's folder already holds.
    fn load(dir: &Path) -> Self {
        let (mut kept, mut rejected) = (Vec::new(), Vec::new());
        for (t, print, why) in kept_cuts(dir) {
            match why {
                Some(why) => rejected.push((t, print, why)),
                None => kept.push((t, print)),
            }
        }
        let gap = gap_for(&kept);
        Self {
            kept,
            rejected,
            gap,
        }
    }

    /// Whether a board cut at `t` that looks like `print`, not read as a planning board for
    /// `why`, is wanted in the sample of those: its reason and the sample have room, it isn't
    /// too soon after the last, and it looks like no cut kept.
    fn wants_rejected(&self, t: u64, print: &[u8], why: &str) -> bool {
        let of_reason = self.rejected.iter().filter(|(_, _, w)| w == why).count();
        let too_soon = self
            .rejected
            .last()
            .is_some_and(|(last, _, _)| t < last + REJECTED_GAP_MS);
        let seen = self
            .kept
            .iter()
            .map(|(_, p)| p)
            .chain(self.rejected.iter().map(|(_, p, _)| p))
            .any(|p| looks_like(p, print));
        of_reason < REJECTED_PER_REASON
            && self.rejected.len() < REJECTED_PER_GAME
            && !too_soon
            && !seen
    }

    /// Whether a cut at `t` that looks like `print` is new enough to keep.
    fn wants(&self, t: u64, print: &[u8]) -> bool {
        let too_soon = self
            .kept
            .last()
            .is_some_and(|(last, _)| t < last + self.gap);
        let seen = self.kept.iter().any(|(_, p)| looks_like(p, print));
        !too_soon && !seen
    }

    /// Drops every other kept cut, from its folder too, and doubles the gap. A cut with a label
    /// or a vote is never dropped, nor one out to be labelled (`asked`, [`being_labelled`]) or
    /// whose JSON can't be read: a game can be labelled while it's still being collected.
    fn thin(&mut self, dir: &Path, asked: &BTreeSet<String>) {
        let mut i = 0;
        self.kept.retain(|(t, _)| {
            i += 1;
            let json = dir.join(format!("{t}.json"));
            i % 2 == 1 || asked.contains(&cut_id(&json)) || protected(&json) || !remove_cut(dir, *t)
        });
        self.gap *= 2;
    }
}

/// Whether two cuts' fingerprints are of the same picture ([`DUPLICATE_BELOW`]).
fn looks_like(a: &[u8], b: &[u8]) -> bool {
    difference(a, b).is_some_and(|d| d < DUPLICATE_BELOW)
}

/// Deletes a kept cut, its JSON first so no reader is left with a JSON and no picture. Says
/// whether it's gone.
fn remove_cut(dir: &Path, t: u64) -> bool {
    if fs::remove_file(dir.join(format!("{t}.json"))).is_err() {
        return false;
    }
    let _ = fs::remove_file(dir.join(format!("{t}.png")));
    true
}

/// When the newest player list kept in `dir` that showed a match under way was taken; `None`
/// when none did. A partial list, or one at full HP, says nothing about the match before it.
fn last_hurt(dir: &Path) -> Option<u64> {
    let mut times: Vec<u64> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().into_string().ok()?;
            name.strip_suffix(".json")?.parse().ok()
        })
        .collect();
    times.sort_unstable();
    times.into_iter().rev().find(|t| {
        let Ok(text) = fs::read_to_string(dir.join(format!("{t}.json"))) else {
            return false;
        };
        let Ok(json) = serde_json::from_str::<serde_json::Value>(&text) else {
            return false;
        };
        json["reading"]["players"].as_array().is_some_and(|rows| {
            shows_hurt(
                rows.iter()
                    .map(|r| r["hp"].as_u64().and_then(|hp| u32::try_from(hp).ok())),
            )
        })
    })
}

/// Whether a cut's JSON holds a label or a vote, or can't be read (and so might).
fn protected(json: &Path) -> bool {
    let Ok(text) = fs::read_to_string(json) else {
        return json.exists();
    };
    serde_json::from_str::<serde_json::Value>(&text).map_or(true, |j| {
        j.get("expect").is_some() || j.get("label").is_some()
    })
}

/// Whether any cut in a game's folder is protected ([`protected`]) or out to be labelled (`asked`);
/// a folder that can't be read counts as one with such a cut.
fn holds_labels(game: &Path, asked: &BTreeSet<String>) -> bool {
    let Ok(regions) = fs::read_dir(game) else {
        return true;
    };
    for region in regions {
        let Ok(region) = region else { return true };
        let path = region.path();
        if !path.is_dir() {
            continue;
        }
        let Ok(files) = fs::read_dir(&path) else {
            return true;
        };
        for file in files {
            let Ok(file) = file else { return true };
            let p = file.path();
            if p.extension().is_some_and(|x| x == "json")
                && (asked.contains(&cut_id(&p)) || protected(&p))
            {
                return true;
            }
        }
    }
    false
}

/// The times and fingerprints of the cuts already in a region's folder, oldest first, each with
/// the reason its board wasn't read if it's in that sample ([`rejected_reason_in`]).
fn kept_cuts(dir: &Path) -> Vec<(u64, Vec<u8>, Option<String>)> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut kept: Vec<(u64, Vec<u8>, Option<String>)> = entries
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "png"))
        .filter_map(|p| Cut::load(&p).ok())
        .map(|(cut, json)| (cut.meta.t_ms, cut.fingerprint(), rejected_reason_in(&json)))
        .collect();
    kept.sort_by_key(|(t, _, _)| *t);
    kept
}

/// The gap a region's kept cuts were taken at: [`MIN_GAP_MS`] doubled as often as their mean
/// spacing allows, so a restart mid-game carries on as before. Only a thinned region's gap was
/// ever doubled, and thinning leaves half of [`PER_GAME`]: fewer cuts than that are far apart
/// because the screen was still, or some came over from the match before.
fn gap_for(kept: &[(u64, Vec<u8>)]) -> u64 {
    let mut gap = MIN_GAP_MS;
    if kept.len() < PER_GAME / 2 {
        return gap;
    }
    if let [(first, _), .., (last, _)] = kept {
        let mean = (last - first) / (kept.len() as u64 - 1);
        while gap * 2 <= mean {
            gap *= 2;
        }
    }
    gap
}

/// Moves the cuts taken after `t_ms` from one game's region folders to another's, each PNG and
/// its JSON together. When the old game is marked labelled or a moving cut is protected, the new
/// game is marked first, so a labelled cut is never in an unmarked folder. Every move is
/// checked: a cut that couldn't move stays whole where it was, and the errors are returned.
fn move_cuts_after(from: &Path, to: &Path, t_ms: u64) -> Result<(), String> {
    let mut moves: Vec<(PathBuf, PathBuf, u64)> = Vec::new();
    for region in fs::read_dir(from).into_iter().flatten().flatten() {
        let src = region.path();
        if !src.is_dir() {
            continue;
        }
        let mut times: Vec<u64> = fs::read_dir(&src)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|f| {
                let name = f.file_name().into_string().ok()?;
                let stem = name
                    .strip_suffix(".json")
                    .or_else(|| name.strip_suffix(".png"))?;
                stem.parse::<u64>().ok().filter(|&t| t > t_ms)
            })
            .collect();
        times.sort_unstable();
        times.dedup();
        let dest = to.join(region.file_name());
        moves.extend(times.into_iter().map(|t| (src.clone(), dest.clone(), t)));
    }
    if moves.is_empty() {
        return Ok(());
    }
    let labelled = from.join(LABELLED_MARK).exists()
        || moves
            .iter()
            .any(|(src, _, t)| protected(&src.join(format!("{t}.json"))));
    if labelled {
        fs::create_dir_all(to)
            .and_then(|()| fs::write(to.join(LABELLED_MARK), ""))
            .map_err(|e| {
                format!(
                    "couldn't mark {} labelled, so moved nothing: {e}",
                    to.display()
                )
            })?;
    }
    let mut errors = Vec::new();
    for (src, dest, t) in moves {
        if let Err(e) = move_cut(&src, &dest, t) {
            errors.push(format!("{}/{t}: {e}", src.display()));
        }
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "couldn't move {} cuts: {}",
            errors.len(),
            errors.join("; ")
        ))
    }
}

/// Moves one cut's PNG, then its JSON; puts the PNG back if the JSON won't go.
fn move_cut(src: &Path, dest: &Path, t: u64) -> std::io::Result<()> {
    fs::create_dir_all(dest)?;
    let (png, json) = (format!("{t}.png"), format!("{t}.json"));
    let has_png = src.join(&png).exists();
    if has_png {
        fs::rename(src.join(&png), dest.join(&png))?;
    }
    if src.join(&json).exists()
        && let Err(e) = fs::rename(src.join(&json), dest.join(&json))
    {
        if has_png {
            let _ = fs::rename(dest.join(&png), src.join(&png));
        }
        return Err(e);
    }
    Ok(())
}

/// The newest match folder of the game process `base`: `base` itself, or the latest
/// `base-m<unix s>` after it.
fn newest_match(root: &Path, base: &str) -> String {
    let prefix = format!("{base}-m");
    fs::read_dir(root)
        .into_iter()
        .flatten()
        .filter_map(|e| e.ok()?.file_name().into_string().ok())
        .filter_map(|n| {
            let s: u64 = n.strip_prefix(&prefix)?.parse().ok()?;
            Some((s, n))
        })
        .max()
        .map_or_else(|| base.to_string(), |(_, n)| n)
}

/// Whether a folder's name is a match folder's: `YYYY-MM-DD-p<pid>`, maybe with `-m<unix s>`.
fn is_match_folder(name: &str) -> bool {
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    let Some((date, rest)) = name.split_at_checked(10) else {
        return false;
    };
    let date_ok = date.split('-').map(str::len).eq([4, 2, 2]) && date.split('-').all(digits);
    let Some(rest) = rest.strip_prefix("-p") else {
        return false;
    };
    let pid_ok = match rest.split_once("-m") {
        Some((pid, m)) => digits(pid) && digits(m),
        None => digits(rest),
    };
    date_ok && pid_ok
}

/// Whether a game's folder is marked as one never to be dropped.
pub(crate) fn is_spared(game: &Path) -> bool {
    let marks = [LABELLED_MARK, HELD_OUT_MARK, KEEP_MARK];
    marks.iter().any(|mark| game.join(mark).exists())
}

/// Deletes the oldest unlabelled games past [`UNLABELLED_KEPT`]: only match folders
/// ([`is_match_folder`]), never `current`, one marked to be kept ([`is_spared`]), or one that holds a label, a
/// vote or a cut out to be labelled. Labelling keeps its job packets beside them, in
/// `.jobs`.
fn prune_games(root: &Path, current: &str) {
    let Ok(entries) = fs::read_dir(root) else {
        return;
    };
    let mut games: Vec<(std::time::SystemTime, PathBuf)> = entries
        .filter_map(|e| e.ok())
        .filter(|e| e.path().is_dir())
        .filter(|e| {
            let name = e.file_name();
            let name = name.to_string_lossy();
            name != current && is_match_folder(&name)
        })
        .filter(|e| !is_spared(&e.path()))
        .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path())))
        .collect();
    games.sort();
    let asked = being_labelled(root);
    // Room for `current` among the kept; a game found to hold labels doesn't count.
    let mut unlabelled = games.len() + 1;
    for (_, dir) in games {
        if unlabelled <= UNLABELLED_KEPT {
            break;
        }
        unlabelled -= 1;
        if !holds_labels(&dir, &asked) {
            let _ = fs::remove_dir_all(dir);
        }
    }
}

/// The calendar date of a day counted from 1970-01-01 (Howard Hinnant's `civil_from_days`).
fn civil_date(days: u64) -> (i64, u32, u32) {
    let z = days as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let y = yoe + era * 400 + i64::from(m <= 2);
    (y, m, d)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cut::{CutMeta, Region};
    use crate::pipelines::board::{NotPlanning, Phase, RoundKind};
    use crate::state::Field;
    use image::RgbaImage;

    /// 2026-12-22T23:59:00Z, and a minute later, the next day.
    const LATE: u64 = 1_797_983_940_000;
    const NEXT_DAY: u64 = LATE + 120_000;

    fn gold(t_ms: u64, shade: u8) -> Cut {
        let mut image = RgbaImage::new(135, 48);
        for p in image.pixels_mut() {
            p.0 = [shade, shade, shade, 255];
        }
        Cut {
            image,
            meta: CutMeta {
                region: Region::Gold,
                t_ms,
                frame_width: 3440,
                frame_height: 1440,
                hud_dx: 0.0,
                x: 0,
                y: 0,
            },
        }
    }

    /// Puts a cut out to be labelled, as the labelling tool does.
    fn ask(root: &Path, json: &Path) {
        let packet = root.join(".jobs").join("round-1");
        fs::create_dir_all(&packet).unwrap();
        let batch = serde_json::json!({ "seat": "one", "region": "gold", "cuts": [json] });
        fs::write(packet.join("01.json"), batch.to_string()).unwrap();
    }

    fn reading() -> Reading {
        Reading::Gold {
            gold: Some(Field {
                value: Some(3),
                raw: "3".into(),
            }),
        }
    }

    fn offer(collector: &Collector, generation: u64, cut: Cut) -> bool {
        collector
            .offer(generation, &cut, &cut.fingerprint(), &reading())
            .expect("offer")
    }

    fn temp_root(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("buddy-collector-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    fn players(hps: &[Option<u32>]) -> Reading {
        Reading::Players {
            players: Some(
                hps.iter()
                    .enumerate()
                    .map(|(slot, &hp)| crate::state::Player {
                        slot,
                        name: None,
                        hp,
                        you: false,
                        id: None,
                    })
                    .collect(),
            ),
        }
    }

    const HURT: [Option<u32>; 8] = [
        Some(90),
        Some(80),
        Some(70),
        Some(60),
        Some(100),
        Some(100),
        Some(100),
        Some(100),
    ];

    fn write_players(dir: &Path, t: u64, hps: &[Option<u32>]) {
        fs::create_dir_all(dir).unwrap();
        let json = serde_json::json!({ "reading": players(hps) });
        fs::write(dir.join(format!("{t}.json")), json.to_string()).unwrap();
    }

    fn names(dir: &Path) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(dir)
            .map(|d| {
                d.map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
                    .collect()
            })
            .unwrap_or_default();
        names.sort();
        names
    }

    /// Waits for what a thread of the collector's does.
    fn eventually(done: impl Fn() -> bool) {
        let until = std::time::Instant::now() + std::time::Duration::from_secs(20);
        while !done() {
            assert!(std::time::Instant::now() < until, "it never happened");
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }

    #[test]
    fn a_restarted_app_keeps_no_cut_until_it_knows_the_ones_before() {
        let root = temp_root("restarted");
        let before = Collector::new(root.clone());
        before.start_run(1, 7, LATE);
        assert!(offer(&before, 1, gold(0, 10)));

        let again = Collector::new(root.clone());
        again.start_run(1, 7, LATE);
        eventually(|| again.store().loading.is_empty());
        assert!(!offer(&again, 1, gold(MIN_GAP_MS, 12)), "the same picture");
        assert!(offer(&again, 1, gold(MIN_GAP_MS, 200)));

        // While they load, its own region waits and the others don't.
        again.store().loading.insert(Region::Gold);
        assert!(!offer(&again, 1, gold(2 * MIN_GAP_MS, 100)));
        let board = board_cut(2 * MIN_GAP_MS, 100);
        let read = board_reading(Phase::Planning);
        assert!(again.offer(1, &board, &board.fingerprint(), &read).unwrap());
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn cuts_loaded_for_a_match_that_is_over_are_dropped() {
        let root = temp_root("overtaken");
        let collector = Collector::new(root.clone());
        collector.start_run(1, 7, LATE);
        assert!(offer(&collector, 1, gold(1_000, 10)));
        let old = root.join(collector.game().expect("a game")).join("gold");
        let m = NewMatch {
            since_ms: 50_000,
            at_ms: 60_000,
        };
        collector.new_match(2, m).unwrap();
        // The old match's cuts, gone through for it, come in only now.
        let log = RegionLog::load(&old);
        assert_eq!(log.kept.len(), 1);
        assert!(!collector.store().loaded(1, Region::Gold, log));
        // The old match had this picture; the new one hasn't.
        assert!(offer(&collector, 2, gold(70_000, 10)));
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn a_new_match_gets_its_own_folder_and_the_cuts_after_the_old_one() {
        let root = temp_root("matches");
        let collector = Collector::new(root.clone());
        let base = Collector::game_name(7, LATE);
        assert_eq!(collector.start_run(1, 7, LATE), None);
        assert_eq!(collector.game(), Some(base.clone()));
        let old = root.join(&base).join("stage");
        fs::create_dir_all(&old).unwrap();
        for name in [
            "5000.png",
            "5000.json",
            "6500.png",
            "6500.json",
            "6600.png.tmp",
        ] {
            fs::write(old.join(name), b"{}").unwrap();
        }
        let m = NewMatch {
            since_ms: 6_000,
            at_ms: 8_000,
        };
        collector.new_match(2, m).expect("move");
        let game = format!("{base}-m8");
        assert_eq!(collector.game(), Some(game.clone()));
        // Cuts after the old match was last seen under way move along, in pairs; a cut being
        // written stays (its writer finds the epoch over and drops it).
        assert_eq!(names(&old), ["5000.json", "5000.png", "6600.png.tmp"]);
        assert_eq!(
            names(&root.join(&game).join("stage")),
            ["6500.json", "6500.png"]
        );
        // Nothing was labelled: the new folder isn't marked.
        assert!(!root.join(&game).join(LABELLED_MARK).exists());
        // A restart resumes the newest match's folder.
        fs::create_dir_all(root.join(format!("{base}-m10"))).unwrap();
        let again = Collector::new(root.clone());
        again.start_run(1, 7, LATE);
        assert_eq!(again.game(), Some(format!("{base}-m10")));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn a_labelled_cut_moves_only_into_a_marked_folder() {
        let root = temp_root("labelled-move");
        let collector = Collector::new(root.clone());
        collector.start_run(1, 7, LATE);
        let base = Collector::game_name(7, LATE);
        let old = root.join(&base).join("stage");
        fs::create_dir_all(&old).unwrap();
        fs::write(old.join("2000.png"), b"").unwrap();
        // Votes but no answer yet: still protected.
        fs::write(old.join("2000.json"), r#"{"label":{"status":"pending"}}"#).unwrap();
        collector
            .new_match(
                2,
                NewMatch {
                    since_ms: 1_000,
                    at_ms: 4_000,
                },
            )
            .unwrap();
        let game = root.join(format!("{base}-m4"));
        assert!(game.join(LABELLED_MARK).exists());
        assert!(game.join("stage").join("2000.json").exists());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn restart_evidence_reads_past_partial_and_fresh_lists() {
        let root = temp_root("evidence");
        let base = Collector::game_name(7, LATE);
        let dir = root.join(&base).join("players");
        write_players(&dir, 1_000, &HURT);
        // A late damage panel: two hurt rows readable, the rest not.
        let partial = [Some(50), Some(40), None, None, None, None, None, None];
        write_players(&dir, 2_000, &partial);
        // The next match's first read, at full HP, before the split.
        write_players(&dir, 3_000, &[Some(100); 8]);
        fs::write(dir.join("4000.json"), "{ not json").unwrap();
        let collector = Collector::new(root.clone());
        assert_eq!(collector.start_run(1, 7, LATE), Some(1_000));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn the_same_process_keeps_its_folder_across_midnight() {
        let root = temp_root("midnight");
        let collector = Collector::new(root.clone());
        collector.start_run(1, 7, LATE);
        let today = Collector::game_name(7, LATE);
        assert_ne!(today, Collector::game_name(7, NEXT_DAY));
        // A capture restart past midnight: same process, same folder.
        collector.start_run(2, 7, NEXT_DAY);
        assert_eq!(collector.game(), Some(today.clone()));
        // So does one the app was restarted beside.
        fs::create_dir_all(root.join(&today)).unwrap();
        let restarted = Collector::new(root.clone());
        restarted.start_run(1, 7, NEXT_DAY);
        assert_eq!(restarted.game(), Some(today));
        // Another process is another game.
        collector.start_run(3, 8, NEXT_DAY);
        assert_eq!(collector.game(), Some(Collector::game_name(8, NEXT_DAY)));
        let _ = fs::remove_dir_all(&root);
    }

    fn board_cut(t_ms: u64, shade: u8) -> Cut {
        let mut cut = gold(t_ms, shade);
        cut.meta.region = Region::Board;
        cut
    }

    fn board_reading(phase: Phase) -> Reading {
        let board = (phase == Phase::Planning).then(|| crate::state::BoardRead {
            t_ms: 0,
            enemies: false,
            covered: false,
            dragging: false,
            in_hand: None,
            units: Vec::new(),
            instruments: None,
        });
        Reading::Board {
            board,
            phase,
            round: RoundKind::Unknown,
        }
    }

    #[test]
    fn board_cuts_not_read_as_planning_are_sampled_apart_by_reason() {
        use NotPlanning::{Dark, NoUnits};
        let root = temp_root("rejected");
        let collector = Collector::new(root.clone());
        collector.start_run(1, 7, LATE);
        let mut shade = 0u8;
        let mut offer = |phase: Phase, s: u64| {
            shade += 20;
            self::offer(&collector, 1, gold(LATE + s * 1000, 9));
            let cut = board_cut(LATE + s * 1000, shade);
            collector
                .offer(1, &cut, &cut.fingerprint(), &board_reading(phase))
                .expect("offer")
        };
        assert!(offer(Phase::Not(NoUnits), 0));
        assert!(!offer(Phase::Not(NoUnits), 10), "too soon after the last");
        assert!(offer(Phase::Not(NoUnits), 60));
        assert!(!offer(Phase::Not(NoUnits), 120), "its reason is full");
        assert!(offer(Phase::Not(Dark), 180));
        // A planning board goes in the region's own sample, whatever the other holds.
        assert!(offer(Phase::Planning, 181));
        // A restart finds the sample as it was left.
        collector.start_run(2, 7, LATE + 200_000);
        let offer = |phase: Phase, s: u64, shade: u8| {
            self::offer(&collector, 2, gold(LATE + s * 1000, 9));
            let cut = board_cut(LATE + s * 1000, shade);
            collector
                .offer(2, &cut, &cut.fingerprint(), &board_reading(phase))
                .expect("offer")
        };
        assert!(!offer(Phase::Not(NoUnits), 300, 200));
        assert!(offer(Phase::Unsure, 360, 220));
        let dir = root.join(collector.game().expect("a game")).join("board");
        let json: serde_json::Value = serde_json::from_str(
            &fs::read_to_string(dir.join(format!("{}.json", LATE + 180_000))).expect("kept"),
        )
        .expect("json");
        assert_eq!(rejected_reason_in(&json).as_deref(), Some("dark"));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn nothing_is_kept_while_no_match_is_on_screen() {
        let root = temp_root("lobby");
        let collector = Collector::new(root.clone());
        collector.start_run(1, 7, LATE);
        let unread = Reading::Gold { gold: None };
        let offer = |ms: u64, shade: u8, reading: &Reading| {
            let cut = gold(LATE + ms, shade);
            collector
                .offer(1, &cut, &cut.fingerprint(), reading)
                .expect("offer")
        };
        assert!(!offer(0, 20, &unread), "the lobby before the first match");
        assert!(offer(30_000, 50, &reading()));
        // A cut that can't be read is kept while another shows the match.
        offer(58_000, 50, &reading());
        assert!(offer(60_000, 90, &unread));
        assert!(!offer(90_000, 130, &unread), "the results screen");
        assert!(offer(120_000, 170, &reading()), "the next match");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn only_a_thinned_region_carries_on_at_a_wider_gap() {
        let kept = |n: u64, gap: u64| -> Vec<(u64, Vec<u8>)> {
            (0..n).map(|i| (LATE + i * gap, Vec::new())).collect()
        };
        let thinned = PER_GAME as u64 / 2;
        assert_eq!(gap_for(&kept(thinned, MIN_GAP_MS * 2)), MIN_GAP_MS * 2);
        assert_eq!(gap_for(&kept(thinned, MIN_GAP_MS)), MIN_GAP_MS);
        // A cut from the end of the match before, and the new match's first.
        assert_eq!(gap_for(&kept(2, 900_000)), MIN_GAP_MS);
    }

    #[test]
    fn names_a_game_by_its_day_and_process() {
        // 2026-12-22T19:14:46Z
        assert_eq!(
            Collector::game_name(3668, 1_797_966_886_000),
            "2026-12-22-p3668"
        );
        assert_eq!(Collector::game_name(1, 0), "1970-01-01-p1");
        assert_eq!(Collector::game_name(1, 951_782_400_000), "2000-02-29-p1");
    }

    #[test]
    fn tells_match_folders_from_others() {
        for name in ["2026-12-22-p3668", "2026-12-22-p3668-m1798045965"] {
            assert!(is_match_folder(name), "{name}");
        }
        for name in [
            ".jobs",
            ".culled",
            "notes",
            "2026-12-22",
            "2026-12-22-p",
            "2026-12-22-px",
            "2026-12-22-p1-m",
            "2026-12-22-p1-x",
            "2026-1-222-p1",
            "abcd-ef-gh-p1",
        ] {
            assert!(!is_match_folder(name), "{name}");
        }
    }

    #[test]
    fn keeps_new_pictures_spaced_out_and_never_twice() {
        let root = temp_root("keep");
        let collector = Collector::new(root.clone());
        // No game yet: nothing kept.
        assert!(!offer(&collector, 0, gold(0, 10)));
        collector.start_run(1, 7, LATE);
        let dir = root.join(Collector::game_name(7, LATE)).join("gold");
        assert!(offer(&collector, 1, gold(0, 10)));
        // Too soon, then the same picture, then a new one.
        assert!(!offer(&collector, 1, gold(1000, 200)));
        assert!(!offer(&collector, 1, gold(MIN_GAP_MS, 12)));
        assert!(offer(&collector, 1, gold(MIN_GAP_MS, 200)));
        assert!(dir.join("0.png").exists() && dir.join("0.json").exists());
        assert!(dir.join(format!("{MIN_GAP_MS}.png")).exists());

        // After a restart the kept cuts still count as seen.
        collector.start_run(2, 7, LATE);
        assert!(!offer(&collector, 2, gold(60_000, 200)));
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn a_cut_from_another_epoch_or_the_match_before_is_dropped() {
        let root = temp_root("epochs");
        let collector = Collector::new(root.clone());
        collector.start_run(1, 7, LATE);
        // Read before the restart, finished after it.
        assert!(!offer(&collector, 0, gold(0, 10)));
        collector
            .new_match(
                2,
                NewMatch {
                    since_ms: 50_000,
                    at_ms: 60_000,
                },
            )
            .unwrap();
        // Read in the old match, finished in the new one.
        assert!(!offer(&collector, 1, gold(70_000, 10)));
        // Captured before the new match began.
        assert!(!offer(&collector, 2, gold(40_000, 10)));
        assert!(offer(&collector, 2, gold(70_000, 10)));
        let game = root.join(format!("{}-m60", Collector::game_name(7, LATE)));
        assert_eq!(names(&game.join("gold")), ["70000.json", "70000.png"]);
        let _ = fs::remove_dir_all(root);
    }

    /// A gold cut whose left and right halves are two shades: tells 169 pictures apart.
    fn two_tone(t_ms: u64, i: usize) -> Cut {
        let (a, b) = ((i % 13) as u8 * 20, (i / 13) as u8 * 20);
        let mut cut = gold(t_ms, 0);
        for (x, _, p) in cut.image.enumerate_pixels_mut() {
            let s = if x < 67 { a } else { b };
            p.0 = [s, s, s, 255];
        }
        cut
    }

    #[test]
    fn a_full_region_thins_out_to_span_the_whole_game() {
        let root = temp_root("thin");
        let collector = Collector::new(root.clone());
        collector.start_run(1, 7, LATE);
        for i in 0..PER_GAME {
            assert!(offer(&collector, 1, two_tone(i as u64 * MIN_GAP_MS, i)));
        }
        let dir = root.join(Collector::game_name(7, LATE)).join("gold");
        let count = || {
            names(&dir)
                .into_iter()
                .filter(|n| n.ends_with(".png"))
                .count()
        };
        assert_eq!(count(), PER_GAME);
        // The next cut thins to every other one, then waits out the doubled gap.
        let t = PER_GAME as u64 * MIN_GAP_MS;
        assert!(offer(&collector, 1, two_tone(t, PER_GAME)));
        assert_eq!(count(), PER_GAME / 2 + 1);
        assert!(dir.join("0.png").exists() && !dir.join(format!("{MIN_GAP_MS}.png")).exists());
        assert!(!offer(
            &collector,
            1,
            two_tone(t + MIN_GAP_MS, PER_GAME + 1)
        ));
        assert!(offer(
            &collector,
            1,
            two_tone(t + 2 * MIN_GAP_MS, PER_GAME + 2)
        ));

        // A restart picks the doubled gap back up from the spacing of what's kept.
        collector.start_run(2, 7, LATE);
        let t = t + 3 * MIN_GAP_MS;
        assert!(!offer(&collector, 2, two_tone(t, PER_GAME + 3)));
        assert!(offer(&collector, 2, two_tone(t + MIN_GAP_MS, PER_GAME + 4)));
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn thinning_never_drops_a_labelled_voted_asked_or_unreadable_cut() {
        let root = temp_root("thin-protected");
        let collector = Collector::new(root.clone());
        collector.start_run(1, 7, LATE);
        for i in 0..PER_GAME {
            assert!(offer(&collector, 1, two_tone(i as u64 * MIN_GAP_MS, i)));
        }
        let dir = root.join(Collector::game_name(7, LATE)).join("gold");
        let json = |i: u64| dir.join(format!("{}.json", i * MIN_GAP_MS));
        fs::write(json(1), r#"{"expect":{"gold":3}}"#).unwrap();
        fs::write(json(3), r#"{"label":{"status":"disputed"}}"#).unwrap();
        // Half written by the labeller as the collector looks.
        fs::write(json(5), r#"{"meta":"#).unwrap();
        ask(&root, &json(9));
        assert!(offer(
            &collector,
            1,
            two_tone(PER_GAME as u64 * MIN_GAP_MS, PER_GAME)
        ));
        assert!([1, 3, 5, 9].into_iter().all(|i| json(i).exists()));
        assert!(!json(7).exists() && !json(7).with_extension("png").exists());
        let pngs = names(&dir).iter().filter(|n| n.ends_with(".png")).count();
        assert_eq!(pngs, PER_GAME / 2 + 4 + 1);
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn drops_old_unlabelled_match_folders_only() {
        let root = temp_root("prune");
        let game = |i: usize| format!("2026-12-01-p{i:02}");
        let asked = root.join(game(3)).join("gold").join("6.json");
        for i in 0..UNLABELLED_KEPT + 7 {
            fs::create_dir_all(root.join(game(i))).unwrap();
            // Marked labelled; holding a vote with no mark; holding an unreadable JSON; holding a
            // cut out to be labelled; marked to be kept; held out. Written before the next game's folder is made: writing in
            // one makes it the newest.
            let cut = match i {
                0 => Some((root.join(game(0)).join(LABELLED_MARK), "")),
                1 => Some((root.join(game(1)).join("gold/5.json"), r#"{"label":{}}"#)),
                2 => Some((root.join(game(2)).join("gold/5.json"), "{")),
                3 => Some((asked.clone(), "{}")),
                4 => Some((root.join(game(4)).join(KEEP_MARK), "")),
                5 => Some((root.join(game(5)).join(HELD_OUT_MARK), "")),
                _ => None,
            };
            if let Some((path, text)) = cut {
                fs::create_dir_all(path.parent().unwrap()).unwrap();
                fs::write(path, text).unwrap();
            }
            std::thread::sleep(std::time::Duration::from_millis(15));
        }
        ask(&root, &asked);
        fs::create_dir_all(root.join("notes")).unwrap();
        Collector::new(root.clone()).start_run(1, 99, LATE);
        eventually(|| names(&root).len() == 6 + 2 + UNLABELLED_KEPT - 1);
        let left = names(&root);
        // The protected games, the job packets and a folder that isn't a game's stay. Of the
        // rest, room is left for the new game; the oldest go first.
        for kept in [0, 1, 2, 3, 4, 5]
            .map(game)
            .into_iter()
            .chain([".jobs".into(), "notes".into()])
        {
            assert!(left.contains(&kept), "{kept} was pruned");
        }
        assert!(!left.contains(&game(6)) && !left.contains(&game(7)));
        let unprotected = (6..UNLABELLED_KEPT + 7)
            .filter(|&i| left.contains(&game(i)))
            .count();
        assert_eq!(unprotected, UNLABELLED_KEPT - 1);
        let _ = fs::remove_dir_all(root);
    }
}
