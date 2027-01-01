//! Collects cuts for the labelled dataset the pipelines are scored against, in dev builds: a few of
//! each region from every match ([`log`]), and short bursts of the board's hardest moments ([`burst`]).
//!
//! Nothing is kept while no match is on screen: a cut goes in only within [`HUD_GONE_MS`] of some
//! pipeline reading a value off the HUD ([`Reading::shows_match`]). Between matches the same spots
//! of the window show the lobby, the results, the friends list and chats.
//!
//! Each match has a folder ([`crate::dataset`]). The hub says when a new one begins
//! ([`crate::matches`]); what was collected after the old match was last seen under way (the lobby, the
//! new match's first rounds) moves to the new one's. A restart of the app or of the capture mid-match
//! keeps filling the newest folder. Each cut is kept only in the hub's epoch it was captured in
//! ([`crate::matches::Epoch`]): a read that finishes after a restart or a new match keeps nothing.
//!
//! Every lane offers its cuts here, and the hub turns to a new match with its state locked, so all
//! that's done on the spot is to decide, by what is in memory. What the disk has of a match is looked
//! up before ([`Collector::find`]), and the files are written, moved and thinned out behind, in the
//! same order ([`writer`]).

mod burst;
mod log;
mod writer;

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use self::burst::Bursts;
use self::log::{RegionLog, rejected_reason};
use self::writer::Writer;
use crate::cut::{Cut, Region};
use crate::dataset::{self, Burst};
use crate::matches::NewMatch;
use crate::state::{BoardRead, Reading};

pub(crate) use self::log::MIN_GAP_MS;

/// How long after a value was last read off the HUD cuts are still kept.
const HUD_GONE_MS: u64 = 5_000;
/// The jobs that may wait with a cut still being taken. It leaves the regions' cuts room beside a burst's
/// ([`burst::WAITING`]), and with each region's [`MIN_GAP_MS`] apart, only a disk that does nothing for
/// half a minute fills it. A cut it has no room for isn't kept, so the region's next is wanted.
const WAITING: usize = 40;

/// The dataset folder and the match being collected, shared by every lane. Dropped, it first writes
/// what it has kept.
pub struct Collector {
    root: PathBuf,
    store: Arc<Mutex<Store>>,
    bursts: Bursts,
    writer: Arc<Writer>,
}

/// Which match the collector is filling, and what each region has kept of it.
#[derive(Default)]
struct Store {
    /// The hub's epoch this is filling; a cut from any other is dropped.
    generation: u64,
    game: Option<Game>,
    /// Cuts captured at or before this belong to the match before.
    after_ms: Option<u64>,
    /// When a value was last read off the HUD, by its cut's capture time.
    hud_ms: Option<u64>,
    /// What each region has kept of the current match.
    logs: HashMap<Region, RegionLog>,
    /// The regions whose folder holds cuts that aren't in `logs` yet: they keep nothing.
    loading: HashSet<Region>,
}

/// A match in the game process `pid`.
#[derive(Clone, PartialEq)]
struct Game {
    pid: u32,
    /// The folder of the process's first match: its name stays while the process runs, past midnight.
    first: String,
    folder: String,
}

/// What the dataset has of the match a game process is in.
pub struct Found {
    game: Game,
    /// The regions with anything in its folder.
    regions: HashSet<Region>,
    bursts: Vec<Burst>,
    /// When a player list kept of it last showed it under way.
    hurt_ms: Option<u64>,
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
        let writer = Arc::new(Writer::start());
        Self {
            store: Arc::default(),
            bursts: Bursts::new(writer.clone()),
            writer,
            root,
        }
    }

    fn store(&self) -> MutexGuard<'_, Store> {
        locked(&self.store)
    }

    /// Looks up the match that the game process `pid` is in at `t_ms`: the one being collected, or else
    /// the newest it has a folder of. It takes as long as the disk does, and holds up no one.
    pub fn find(&self, pid: u32, t_ms: u64) -> Found {
        let known = self.store().game.clone().filter(|game| game.pid == pid);
        let game = known.unwrap_or_else(|| {
            let first = dataset::first_match(&self.root, pid, t_ms);
            let folder = dataset::newest_match(&self.root, &first);
            Game { pid, first, folder }
        });
        let folder = self.root.join(&game.folder);
        Found {
            regions: regions_in(&folder),
            bursts: dataset::bursts_in(&folder),
            hurt_ms: dataset::last_hurt(&folder.join(Region::Players.name())),
            game,
        }
    }

    /// The capture (re)started on the game process of `found`, as the hub's epoch `generation`:
    /// collects into its match's folder from now on.
    ///
    /// Returns when that match was last seen under way: a restart between two matches must still see
    /// the next one start.
    pub fn start_run(&self, generation: u64, found: Found) -> Option<u64> {
        let store = &mut *self.store();
        // The same process after a gap goes on with its match, and what that kept is known.
        let known = store.game.take().filter(|game| game.pid == found.game.pid);
        // If another match has begun since it was looked up, the lists were of the one before.
        let current = known.as_ref().is_none_or(|known| *known == found.game);
        if known.is_none() {
            *store = Store {
                loading: found.regions,
                ..Store::default()
            };
        }
        let game = known.unwrap_or(found.game);
        let folder = self.root.join(&game.folder);
        store.game = Some(game);
        (store.generation, store.after_ms, store.hud_ms) = (generation, None, None);
        self.bursts.start_run(generation, &folder, found.bursts);
        self.catch_up(store);
        found.hurt_ms.filter(|_| current)
    }

    /// A new match began in the same game process, as the hub's epoch `generation`: collects into
    /// a folder of its own from now on, and moves what was captured after the old match was last seen
    /// under way into it.
    pub fn new_match(&self, generation: u64, m: NewMatch) {
        let store = &mut *self.store();
        store.generation = generation;
        let Some(game) = &mut store.game else {
            return;
        };
        let folder = dataset::later_match(&game.first, m.at_ms);
        let old = self.root.join(&game.folder);
        let new = self.root.join(&folder);
        game.folder = folder;
        store.after_ms = Some(m.since_ms);
        for log in store.logs.values_mut() {
            log.turn_to_match(m.since_ms);
        }
        self.bursts.new_match(generation, &new, m.since_ms);
        self.writer.give(move || {
            let bursts = dataset::move_bursts_after(&old, &new, m.since_ms);
            let bursts = bursts.map_err(|e| e.to_string());
            if let Err(e) = dataset::move_cuts_after(&old, &new, m.since_ms).and(bursts) {
                eprintln!("new match: {e}");
            }
        });
        self.catch_up(store);
    }

    /// On a thread of its own, loads what the regions still `loading` have kept in the match's folder,
    /// then drops the oldest games and bursts. It begins once what was given to the writer before is in
    /// that folder, and gives up when another epoch begins, which does the same for its own.
    fn catch_up(&self, store: &Store) {
        let Some(game) = &store.game else { return };
        let (generation, current) = (store.generation, game.folder.clone());
        let loading = store.loading.clone();
        let (store, root) = (self.store.clone(), self.root.clone());
        let work = move || {
            for region in Region::ALL.into_iter().filter(|r| loading.contains(r)) {
                let log = {
                    let _span = buddy_perf::span_of("collect.load", region.name());
                    RegionLog::load(&root.join(&current).join(region.name()))
                };
                if !locked(&store).loaded(generation, region, log) {
                    return;
                }
            }
            let _span = buddy_perf::span("collect.prune");
            dataset::prune_bursts(&root);
            dataset::prune_games(&root, &current);
        };
        self.writer.give(move || {
            let thread = std::thread::Builder::new().name("collector-load".into());
            if let Err(e) = thread.spawn(work) {
                eprintln!("no old games are dropped, nor cuts kept beside those of before: {e}");
            }
        });
    }

    /// Takes note of a board cut read in the hub's epoch `generation`, its units named as in `live`,
    /// for the bursts.
    pub fn saw_board(&self, generation: u64, cut: &Arc<Cut>, live: Option<BoardRead>) {
        self.bursts.saw(generation, cut, live);
    }

    /// Keeps the cut, read as `reading` in the hub's epoch `generation`, if it's new enough;
    /// says whether it did.
    pub fn offer(&self, generation: u64, cut: &Arc<Cut>, print: &[u8], reading: &Reading) -> bool {
        let (region, t_ms) = (cut.region(), cut.meta.t_ms);
        // The loading screen is nothing but players' names, and nothing labels it.
        if region == Region::Loading {
            return false;
        }
        let store = &mut *self.store();
        if store.generation != generation || store.after_ms.is_some_and(|after| t_ms <= after) {
            return false;
        }
        if reading.shows_match() {
            store.hud_ms = store.hud_ms.max(Some(t_ms));
        }
        let in_match = store.hud_ms.is_some_and(|hud| t_ms <= hud + HUD_GONE_MS);
        if !in_match || store.loading.contains(&region) {
            return false;
        }
        let Some(game) = &store.game else {
            return false;
        };
        let log = store.logs.entry(region).or_default();
        let rejected = rejected_reason(reading);
        if !log.wants(t_ms, print, rejected) || self.writer.waiting() >= WAITING {
            return false;
        }
        let dir = self.root.join(&game.folder).join(region.name());
        if rejected.is_none() {
            self.thin(region, log, &dir);
        }
        log.add(t_ms, print, rejected);
        let (cut, reading, store) = (cut.clone(), reading.clone(), self.store.clone());
        self.writer.give(move || {
            let extra = serde_json::json!({ "reading": reading, "values": reading.values() });
            if !dataset::save_cut(&cut, &dir, extra)
                && let Some(log) = locked(&store).logs.get_mut(&region)
            {
                log.forget(t_ms);
            }
        });
        true
    }

    /// Makes room for another cut if the region is full.
    fn thin(&self, region: Region, log: &mut RegionLog, dir: &Path) {
        let times = log.thin();
        if times.is_empty() {
            return;
        }
        let (root, dir, store) = (self.root.clone(), dir.to_path_buf(), self.store.clone());
        self.writer.give(move || {
            let dropped = dataset::drop_cuts(&root, &dir, times);
            if let Some(log) = locked(&store).logs.get_mut(&region) {
                log.thinned(&dropped);
            }
        });
    }

    /// Waits until everything kept so far is written.
    pub fn flush(&self) {
        self.writer.flush();
    }
}

/// The regions with anything in a match's folder.
fn regions_in(game: &Path) -> HashSet<Region> {
    let holds_any = |region: &Region| {
        fs::read_dir(game.join(region.name())).is_ok_and(|mut files| files.next().is_some())
    };
    Region::ALL.into_iter().filter(holds_any).collect()
}

#[cfg(test)]
impl Collector {
    /// The match folder being filled, if any.
    pub(crate) fn game(&self) -> Option<String> {
        self.store().game.as_ref().map(|game| game.folder.clone())
    }

    pub(crate) fn bursts_taken(&self) -> Vec<Burst> {
        self.bursts.taken()
    }

    pub(crate) fn run_on(&self, generation: u64, pid: u32, t_ms: u64) -> Option<u64> {
        self.start_run(generation, self.find(pid, t_ms))
    }
}

#[cfg(test)]
mod tests {
    use super::log::PER_GAME;
    use super::*;
    use crate::cut::{CutMeta, Region};
    use crate::dataset::{HELD_OUT_MARK, KEEP_MARK, LABELLED_MARK, UNLABELLED_KEPT};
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

    /// The folder of a game with process id 7 that began [`LATE`].
    const GAME: &str = "2026-12-22-p7";

    /// Puts cuts out to be labelled, as the labelling tool does.
    fn ask(root: &Path, cuts: &[PathBuf]) {
        let packet = root.join(".jobs").join("round-1");
        fs::create_dir_all(&packet).unwrap();
        let batch = serde_json::json!({ "seat": "one", "region": "gold", "cuts": cuts });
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

    /// Offers a cut and waits for what comes of it.
    fn offer_as(collector: &Collector, generation: u64, cut: Cut, reading: &Reading) -> bool {
        let kept = offer_and_go_on(collector, generation, cut, reading);
        collector.flush();
        kept
    }

    fn offer_and_go_on(
        collector: &Collector,
        generation: u64,
        cut: Cut,
        reading: &Reading,
    ) -> bool {
        let print = cut.fingerprint();
        collector.offer(generation, &Arc::new(cut), &print, reading)
    }

    fn offer(collector: &Collector, generation: u64, cut: Cut) -> bool {
        offer_as(collector, generation, cut, &reading())
    }

    /// Holds up the disk until what it gives is dropped.
    fn stuck(collector: &Collector) -> std::sync::mpsc::Sender<()> {
        let (go_on, wait) = std::sync::mpsc::channel::<()>();
        collector.writer.give(move || {
            let _ = wait.recv();
        });
        go_on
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
        before.run_on(1, 7, LATE);
        assert!(offer(&before, 1, gold(0, 10)));

        let again = Collector::new(root.clone());
        again.run_on(1, 7, LATE);
        eventually(|| again.store().loading.is_empty());
        assert!(!offer(&again, 1, gold(MIN_GAP_MS, 12)), "the same picture");
        assert!(offer(&again, 1, gold(MIN_GAP_MS, 200)));

        // While they load, its own region waits and the others don't.
        again.store().loading.insert(Region::Gold);
        assert!(!offer(&again, 1, gold(2 * MIN_GAP_MS, 100)));
        let board = board_cut(2 * MIN_GAP_MS, 100);
        let read = board_reading(Phase::Planning);
        assert!(offer_as(&again, 1, board, &read));
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn cuts_loaded_for_a_match_that_is_over_are_dropped() {
        let root = temp_root("overtaken");
        let collector = Collector::new(root.clone());
        collector.run_on(1, 7, LATE);
        assert!(offer(&collector, 1, gold(1_000, 10)));
        let old = root.join(collector.game().expect("a game")).join("gold");
        let m = NewMatch {
            since_ms: 50_000,
            at_ms: 60_000,
        };
        collector.new_match(2, m);
        collector.flush();
        // The old match's cuts, gone through for it, come in only now.
        let log = RegionLog::load(&old);
        assert!(!log.wants(60_000, &gold(0, 10).fingerprint(), None));
        assert!(!collector.store().loaded(1, Region::Gold, log));
        // The old match had this picture; the new one hasn't.
        assert!(offer(&collector, 2, gold(70_000, 10)));
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn a_new_match_gets_its_own_folder_and_the_cuts_after_the_old_one() {
        let root = temp_root("matches");
        let collector = Collector::new(root.clone());
        assert_eq!(collector.run_on(1, 7, LATE), None);
        assert_eq!(collector.game(), Some(GAME.into()));
        let old = root.join(GAME).join("stage");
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
        collector.new_match(2, m);
        collector.flush();
        let game = format!("{GAME}-m8");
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
        fs::create_dir_all(root.join(format!("{GAME}-m10"))).unwrap();
        let again = Collector::new(root.clone());
        again.run_on(1, 7, LATE);
        assert_eq!(again.game(), Some(format!("{GAME}-m10")));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn a_labelled_cut_moves_only_into_a_marked_folder() {
        let root = temp_root("labelled-move");
        let collector = Collector::new(root.clone());
        collector.run_on(1, 7, LATE);
        let old = root.join(GAME).join("stage");
        fs::create_dir_all(&old).unwrap();
        fs::write(old.join("2000.png"), b"").unwrap();
        // Votes but no answer yet: still protected.
        fs::write(old.join("2000.json"), r#"{"label":{"status":"pending"}}"#).unwrap();
        collector.new_match(
            2,
            NewMatch {
                since_ms: 1_000,
                at_ms: 4_000,
            },
        );
        collector.flush();
        let game = root.join(format!("{GAME}-m4"));
        assert!(game.join(LABELLED_MARK).exists());
        assert!(game.join("stage").join("2000.json").exists());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn restart_evidence_reads_past_partial_and_fresh_lists() {
        let root = temp_root("evidence");
        let dir = root.join(GAME).join("players");
        write_players(&dir, 1_000, &HURT);
        // A late damage panel: two hurt rows readable, the rest not.
        let partial = [Some(50), Some(40), None, None, None, None, None, None];
        write_players(&dir, 2_000, &partial);
        // The next match's first read, at full HP, before the split.
        write_players(&dir, 3_000, &[Some(100); 8]);
        fs::write(dir.join("4000.json"), "{ not json").unwrap();
        let collector = Collector::new(root.clone());
        assert_eq!(collector.run_on(1, 7, LATE), Some(1_000));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn a_match_that_begins_while_the_disk_is_read_is_the_one_gone_on_with() {
        let root = temp_root("found-late");
        write_players(&root.join(GAME).join("players"), 1_000, &HURT);
        let collector = Collector::new(root.clone());
        collector.run_on(1, 7, LATE);
        let found = collector.find(7, LATE);
        let m = NewMatch {
            since_ms: 1_000,
            at_ms: 8_000,
        };
        collector.new_match(2, m);
        assert_eq!(collector.start_run(3, found), None, "the old one's list");
        assert_eq!(collector.game(), Some(format!("{GAME}-m8")));
        collector.flush();
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn the_same_process_keeps_its_folder_across_midnight() {
        let root = temp_root("midnight");
        let collector = Collector::new(root.clone());
        collector.run_on(1, 7, LATE);
        // A capture restart past midnight: same process, same folder.
        collector.run_on(2, 7, NEXT_DAY);
        assert_eq!(collector.game(), Some(GAME.into()));
        // So does one the app was restarted beside.
        fs::create_dir_all(root.join(GAME)).unwrap();
        let restarted = Collector::new(root.clone());
        restarted.run_on(1, 7, NEXT_DAY);
        assert_eq!(restarted.game(), Some(GAME.into()));
        // Another process is another game.
        collector.run_on(3, 8, NEXT_DAY);
        assert_eq!(collector.game(), Some("2026-12-23-p8".into()));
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
        collector.run_on(1, 7, LATE);
        let mut shade = 0u8;
        let mut offer = |phase: Phase, s: u64| {
            shade += 20;
            self::offer(&collector, 1, gold(LATE + s * 1000, 9));
            let cut = board_cut(LATE + s * 1000, shade);
            offer_as(&collector, 1, cut, &board_reading(phase))
        };
        assert!(offer(Phase::Not(NoUnits), 0));
        assert!(!offer(Phase::Not(NoUnits), 10), "too soon after the last");
        assert!(offer(Phase::Not(NoUnits), 60));
        assert!(!offer(Phase::Not(NoUnits), 120), "its reason is full");
        assert!(offer(Phase::Not(Dark), 180));
        // A planning board goes in the region's own sample, whatever the other holds.
        assert!(offer(Phase::Planning, 181));
        // A restart finds the sample as it was left.
        collector.run_on(2, 7, LATE + 200_000);
        let offer = |phase: Phase, s: u64, shade: u8| {
            self::offer(&collector, 2, gold(LATE + s * 1000, 9));
            let cut = board_cut(LATE + s * 1000, shade);
            offer_as(&collector, 2, cut, &board_reading(phase))
        };
        assert!(!offer(Phase::Not(NoUnits), 300, 200));
        assert!(offer(Phase::Unsure, 360, 220));
        let dir = root.join(collector.game().expect("a game")).join("board");
        let json: serde_json::Value = serde_json::from_str(
            &fs::read_to_string(dir.join(format!("{}.json", LATE + 180_000))).expect("kept"),
        )
        .expect("json");
        assert_eq!(json["reading"]["phase"]["not"], "dark");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn nothing_is_kept_while_no_match_is_on_screen() {
        let root = temp_root("lobby");
        let collector = Collector::new(root.clone());
        collector.run_on(1, 7, LATE);
        let unread = Reading::Gold { gold: None };
        let offer = |ms: u64, shade: u8, reading: &Reading| {
            offer_as(&collector, 1, gold(LATE + ms, shade), reading)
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
    fn keeps_new_pictures_spaced_out_and_never_twice() {
        let root = temp_root("keep");
        let collector = Collector::new(root.clone());
        // No game yet: nothing kept.
        assert!(!offer(&collector, 0, gold(0, 10)));
        collector.run_on(1, 7, LATE);
        let dir = root.join(GAME).join("gold");
        assert!(offer(&collector, 1, gold(0, 10)));
        // Too soon, then the same picture, then a new one.
        assert!(!offer(&collector, 1, gold(1000, 200)));
        assert!(!offer(&collector, 1, gold(MIN_GAP_MS, 12)));
        assert!(offer(&collector, 1, gold(MIN_GAP_MS, 200)));
        assert!(dir.join("0.png").exists() && dir.join("0.json").exists());
        assert!(dir.join(format!("{MIN_GAP_MS}.png")).exists());

        // After a restart the kept cuts still count as seen.
        collector.run_on(2, 7, LATE);
        assert!(!offer(&collector, 2, gold(60_000, 200)));
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn a_cut_from_another_epoch_or_the_match_before_is_dropped() {
        let root = temp_root("epochs");
        let collector = Collector::new(root.clone());
        collector.run_on(1, 7, LATE);
        // Read before the restart, finished after it.
        assert!(!offer(&collector, 0, gold(0, 10)));
        collector.new_match(
            2,
            NewMatch {
                since_ms: 50_000,
                at_ms: 60_000,
            },
        );
        collector.flush();
        // Read in the old match, finished in the new one.
        assert!(!offer(&collector, 1, gold(70_000, 10)));
        // Captured before the new match began.
        assert!(!offer(&collector, 2, gold(40_000, 10)));
        assert!(offer(&collector, 2, gold(70_000, 10)));
        let game = root.join(format!("{}-m60", GAME));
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
        collector.run_on(1, 7, LATE);
        for i in 0..PER_GAME {
            assert!(offer(&collector, 1, two_tone(i as u64 * MIN_GAP_MS, i)));
        }
        let dir = root.join(GAME).join("gold");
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
        collector.run_on(2, 7, LATE);
        let t = t + 3 * MIN_GAP_MS;
        assert!(!offer(&collector, 2, two_tone(t, PER_GAME + 3)));
        assert!(offer(&collector, 2, two_tone(t + MIN_GAP_MS, PER_GAME + 4)));
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn thinning_never_drops_a_labelled_voted_asked_or_unreadable_cut() {
        let root = temp_root("thin-protected");
        let collector = Collector::new(root.clone());
        collector.run_on(1, 7, LATE);
        for i in 0..PER_GAME {
            assert!(offer(&collector, 1, two_tone(i as u64 * MIN_GAP_MS, i)));
        }
        let dir = root.join(GAME).join("gold");
        let json = |i: u64| dir.join(format!("{}.json", i * MIN_GAP_MS));
        fs::write(json(1), r#"{"expect":{"gold":3}}"#).unwrap();
        fs::write(json(3), r#"{"label":{"status":"disputed"}}"#).unwrap();
        // Half written by the labeller as the collector looks.
        fs::write(json(5), r#"{"meta":"#).unwrap();
        ask(&root, &[json(9)]);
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
    fn cuts_that_cant_be_dropped_neither_widen_the_gap_nor_fill_the_sample() {
        let root = temp_root("thin-asked");
        let collector = Collector::new(root.clone());
        collector.run_on(1, 7, LATE);
        let offer = |i: usize| offer(&collector, 1, two_tone(i as u64 * MIN_GAP_MS, i));
        assert!((0..PER_GAME).all(offer));
        let dir = root.join(GAME).join("gold");
        let json = |i: usize| dir.join(format!("{}.json", i as u64 * MIN_GAP_MS));
        ask(&root, &(0..PER_GAME).map(json).collect::<Vec<_>>());
        // Half of them no longer count: there's room for as many again, no further apart.
        let full = PER_GAME + PER_GAME / 2;
        assert!((PER_GAME..=full).all(offer));
        assert!((0..PER_GAME).all(|i| json(i).exists()));
        // Then the new ones thin out as ever.
        assert!(!json(full - 1).exists() && json(full).exists());
        assert!(!offer(full + 1) && offer(full + 2));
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
            // cut out to be labelled; marked to be kept; held out.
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
        }
        ask(&root, &[asked]);
        fs::create_dir_all(root.join("notes")).unwrap();
        Collector::new(root.clone()).run_on(1, 99, LATE);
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

    #[test]
    fn a_stuck_disk_holds_up_no_lane_and_only_so_much_waits_for_it() {
        let root = temp_root("stuck");
        let collector = Collector::new(root.clone());
        collector.run_on(1, 7, LATE);
        collector.flush();
        let disk = stuck(&collector);
        let kept: Vec<u64> = (0..2 * WAITING as u64)
            .map(|i| i * MIN_GAP_MS)
            .filter(|&t_ms| {
                let cut = two_tone(t_ms, (t_ms / MIN_GAP_MS) as usize);
                offer_and_go_on(&collector, 1, cut, &reading())
            })
            .collect();
        assert_eq!(kept.len(), WAITING - 1, "beside the job that is stuck");
        let dir = root.join(GAME).join("gold");
        assert!(!dir.exists());
        // At a clean exit all of them are written first.
        drop(disk);
        drop(collector);
        let mut written: Vec<u64> = names(&dir)
            .iter()
            .filter_map(|name| name.strip_suffix(".png")?.parse().ok())
            .collect();
        written.sort_unstable();
        assert_eq!(written, kept);
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn jobs_that_panic_stop_nothing() {
        let root = temp_root("panics");
        let collector = Collector::new(root.clone());
        collector.run_on(1, 7, LATE);
        for _ in 0..WAITING {
            collector.writer.give(|| panic!("a broken cut"));
        }
        collector.flush();
        assert!(offer(&collector, 1, gold(0, 10)));
        assert_eq!(names(&root.join(GAME).join("gold")), ["0.json", "0.png"]);
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn a_new_match_gets_its_cuts_though_they_werent_written_when_it_began() {
        let root = temp_root("late-writes");
        let collector = Collector::new(root.clone());
        collector.run_on(1, 7, LATE);
        let disk = stuck(&collector);
        let offer = |generation, t_ms, shade| {
            offer_and_go_on(&collector, generation, gold(t_ms, shade), &reading())
        };
        assert!(offer(1, 10_000, 10) && offer(1, 55_000, 200));
        let m = NewMatch {
            since_ms: 50_000,
            at_ms: 60_000,
        };
        collector.new_match(2, m);
        assert!(!offer(2, 70_000, 100), "too soon after its first");
        assert!(!offer(2, 85_000, 200), "it has this picture");
        assert!(offer(2, 90_000, 10), "only the old match had this one");
        drop(disk);
        collector.flush();
        let of = |game: &str| names(&root.join(game).join("gold"));
        assert_eq!(of(GAME), ["10000.json", "10000.png"]);
        assert_eq!(
            of(&format!("{GAME}-m60")),
            ["55000.json", "55000.png", "90000.json", "90000.png"]
        );
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn a_cut_that_couldnt_be_written_is_wanted_again() {
        let root = temp_root("unwritten");
        let collector = Collector::new(root.clone());
        collector.run_on(1, 7, LATE);
        // A file where the region's folder should be.
        let dir = root.join(GAME).join("gold");
        fs::create_dir_all(root.join(GAME)).unwrap();
        fs::write(&dir, "").unwrap();
        offer(&collector, 1, gold(0, 10));
        fs::remove_file(&dir).unwrap();
        assert!(offer(&collector, 1, gold(1_000, 10)));
        assert_eq!(names(&dir), ["1000.json", "1000.png"]);
        let _ = fs::remove_dir_all(root);
    }
}
