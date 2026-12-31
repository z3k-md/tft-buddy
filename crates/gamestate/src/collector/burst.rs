//! Short bursts of board cuts round the moments that are hardest to follow: a unit picked up or put
//! down, one that stands still and changes its name or loses it, and the board coming back after a
//! fight ([`Why`]). The collector's other cuts are half a minute apart and say nothing of these, which
//! are over within a second.
//!
//! The last [`BEFORE_MS`] of cuts are always at hand. When such a moment comes, they and those of
//! the next [`AFTER_MS`] are kept, each as it was read, fewer while nothing moves. A match costs up to
//! about 350 MB, and the [`MATCHES_KEPT`] that keep theirs 3 GB.
//!
//! A burst is `<root>/<game>/.bursts/<t_ms>-<why>/board/<t_ms>.png` and `.json`: the cut's meta, and
//! the units as they were named at the time (`live`). It can be replayed by itself or with its match
//! ([`crate::replay::Replay::files_with_bursts`]). What goes through a match's cuts skips it, as the
//! folder's name starts with a dot.

use std::collections::VecDeque;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use super::folders::{is_spared, save_cut};
use super::writer::Writer;
use crate::cut::Cut;
use crate::state::{BoardRead, BoardUnit};

/// The folder in a match's that holds its bursts.
const FOLDER: &str = ".bursts";
/// How much of what came before the moment a burst keeps, and of what came after.
pub const BEFORE_MS: u64 = 1_000;
pub const AFTER_MS: u64 = 2_000;
/// The least time between two cuts, but for the one a burst is kept for. The lane reads more.
const EVERY_MS: u64 = 90;
/// The most cuts of one burst.
pub const CUTS: usize = 32;
/// The least time between two bursts for the same reason, and between any two.
pub const AGAIN_MS: u64 = 4 * 60_000;
const APART_MS: u64 = 20_000;
pub const MATCHES_KEPT: usize = 8;

/// How long the player's board is gone in a fight, at least.
const FIGHT_MS: u64 = 10_000;
/// Boards further apart aren't compared: a still one is read again before that
/// ([`crate::hub::REREAD_AFTER`]).
const COMPARED_MS: u64 = 4_000;
/// How far the bar of a unit that stands still may be from where it was, in a frame 1440 high.
const STILL_PX: f32 = 6.0;
/// The cuts at hand, whatever their times say: about 6 MB each.
const AT_HAND: usize = 12;
/// The jobs that may wait to be written with a cut still being taken.
pub(super) const WAITING: usize = 20;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Why {
    /// A unit was picked up, moved or put down.
    Held,
    /// A unit that stands still got another name.
    Renamed,
    /// A unit that stands still lost its name.
    Lost,
    /// The board came back after a fight.
    Back,
}

impl Why {
    const ALL: [Why; 4] = [Why::Held, Why::Renamed, Why::Lost, Why::Back];

    pub fn name(self) -> &'static str {
        match self {
            Why::Held => "held",
            Why::Renamed => "renamed",
            Why::Lost => "lost",
            Why::Back => "back",
        }
    }

    /// The most bursts of it a match keeps.
    pub fn most(self) -> usize {
        match self {
            Why::Held => 3,
            Why::Renamed | Why::Lost | Why::Back => 2,
        }
    }
}

pub(super) struct Bursts {
    writer: Arc<Writer>,
    /// `None` before the first match.
    watch: Mutex<Option<Watch>>,
}

struct Watch {
    /// The hub's epoch this is of, and the match's folder.
    generation: u64,
    game: PathBuf,
    /// The newest cuts, oldest first.
    at_hand: VecDeque<Shot>,
    /// The last planning board.
    last: Option<Arc<BoardRead>>,
    /// The match's bursts: when, and why.
    taken: Vec<(u64, Why)>,
    /// The burst being kept.
    now: Option<Burst>,
}

/// A cut as it was read. The picture is the lane's own, not a copy.
#[derive(Clone)]
struct Shot {
    cut: Arc<Cut>,
    live: Option<Arc<BoardRead>>,
}

struct Burst {
    folder: PathBuf,
    until_ms: u64,
    left: usize,
}

impl Bursts {
    pub fn new(writer: Arc<Writer>) -> Self {
        Self {
            writer,
            watch: Mutex::default(),
        }
    }

    fn watch(&self) -> MutexGuard<'_, Option<Watch>> {
        self.watch.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The match in the folder `game` is collected from now on, as the hub's epoch `generation`.
    pub fn start_run(&self, generation: u64, game: &Path) {
        let mut watch = self.watch();
        let taken = match watch.take() {
            // They may not all be written yet.
            Some(last) if last.game == game => last.taken,
            _ => bursts_of(game).map(|(t, why, _)| (t, why)).collect(),
        };
        *watch = Some(Watch::of(generation, game, taken));
    }

    /// The next match is collected into the folder `game`, with what was taken after `since_ms`.
    pub fn new_match(&self, generation: u64, game: &Path, since_ms: u64) {
        let mut watch = self.watch();
        let mut taken = watch.take().map(|last| last.taken).unwrap_or_default();
        taken.retain(|(t, _)| *t > since_ms);
        *watch = Some(Watch::of(generation, game, taken));
    }

    #[cfg(test)]
    pub fn taken(&self) -> Vec<(u64, Why)> {
        let watch = self.watch();
        watch.as_ref().map_or_else(Vec::new, |w| w.taken.clone())
    }

    /// Takes note of a board cut read in the hub's epoch `generation`. `live` is the board as it was
    /// named, or `None` when it didn't show a planning board.
    pub fn saw(&self, generation: u64, cut: &Arc<Cut>, live: Option<BoardRead>) {
        let mut watch = self.watch();
        let Some(watch) = watch.as_mut().filter(|w| w.generation == generation) else {
            return;
        };
        let shot = Shot {
            cut: cut.clone(),
            live: live.map(Arc::new),
        };
        let shots = watch.take(shot);
        let Some(burst) = &watch.now else { return };
        let dir = burst.folder.join(cut.region().name());
        for Shot { cut, live } in shots {
            if self.writer.waiting() >= WAITING {
                return;
            }
            let dir = dir.clone();
            self.writer.give(move || {
                save_cut(&cut, &dir, serde_json::json!({ "live": live.as_deref() }));
            });
        }
    }
}

impl Watch {
    fn of(generation: u64, game: &Path, taken: Vec<(u64, Why)>) -> Self {
        Self {
            generation,
            game: game.to_path_buf(),
            taken,
            at_hand: VecDeque::new(),
            last: None,
            now: None,
        }
    }

    /// Takes in the newest cut, and gives those to write into the folder of the burst being kept.
    fn take(&mut self, shot: Shot) -> Vec<Shot> {
        let t = shot.cut.meta.t_ms;
        let why = shot.live.as_ref().and_then(|board| {
            let still_px = STILL_PX * shot.cut.meta.frame_height as f32 / 1440.0;
            let last = self.last.replace(board.clone())?;
            match t.saturating_sub(last.t_ms) {
                FIGHT_MS.. => Some(Why::Back),
                ..=COMPARED_MS if board.dragging && !last.dragging => Some(Why::Held),
                ..=COMPARED_MS => changed(&last.units, &board.units, still_px),
                _ => None,
            }
        });
        if self
            .now
            .as_ref()
            .is_some_and(|b| t > b.until_ms || b.left == 0)
        {
            self.now = None;
        }
        let begins = why.filter(|why| self.now.is_none() && self.wants(t, *why));
        let last_ms = self.at_hand.back().map(|s| s.cut.meta.t_ms);
        if begins.is_none() && last_ms.is_some_and(|last| t < last + EVERY_MS) {
            return Vec::new();
        }
        self.at_hand.push_back(shot.clone());
        while self.at_hand.len() > AT_HAND
            || (self.at_hand.front()).is_some_and(|s| s.cut.meta.t_ms + BEFORE_MS < t)
        {
            self.at_hand.pop_front();
        }
        if let Some(burst) = &mut self.now {
            burst.left -= 1;
            return vec![shot];
        }
        begins.map_or_else(Vec::new, |why| self.begin(t, why))
    }

    /// Whether the match has room for a burst for `why` at `t`.
    fn wants(&self, t: u64, why: Why) -> bool {
        let of_kind = self.taken.iter().filter(|(_, w)| *w == why).count();
        let soon = |(at, w): &(u64, Why)| t < at + if *w == why { AGAIN_MS } else { APART_MS };
        of_kind < why.most() && !self.taken.iter().any(soon)
    }

    fn begin(&mut self, t: u64, why: Why) -> Vec<Shot> {
        let shots: Vec<Shot> = self.at_hand.iter().cloned().collect();
        self.taken.push((t, why));
        self.now = Some(Burst {
            folder: self.game.join(FOLDER).join(format!("{t}-{}", why.name())),
            until_ms: t + AFTER_MS,
            left: CUTS.saturating_sub(shots.len()),
        });
        shots
    }
}

/// What happened between two boards a moment apart that makes the later hard to follow.
fn changed(before: &[BoardUnit], now: &[BoardUnit], still_px: f32) -> Option<Why> {
    let there = |units: &[BoardUnit], like: &BoardUnit| {
        let same = |u: &&BoardUnit| u.unit_id == like.unit_id && u.star == like.star;
        units.iter().filter(same).any(|u| u.spot == like.spot)
    };
    let left = |u: &&BoardUnit| u.unit_id.is_some() && !there(now, u);
    let came = |u: &&BoardUnit| u.unit_id.is_some() && !there(before, u);
    let moved = before.iter().filter(left).any(|gone| {
        let same = |u: &BoardUnit| u.unit_id == gone.unit_id && u.star == gone.star;
        now.iter().filter(came).any(same)
    });
    if moved {
        return Some(Why::Held);
    }
    let still = |a: &BoardUnit, b: &BoardUnit| {
        let off = |a: u32, b: u32| a.abs_diff(b) as f32 <= still_px;
        a.spot == b.spot && a.star == b.star && off(a.bar.x, b.bar.x) && off(a.bar.y, b.bar.y)
    };
    let stayed = before
        .iter()
        .filter_map(|a| Some((a, now.iter().find(|b| still(a, b))?)));
    let mut whys = stayed.filter_map(|(a, b)| match (&a.unit_id, &b.unit_id) {
        (Some(was), Some(is)) if was != is => Some(Why::Renamed),
        (Some(_), None) => Some(Why::Lost),
        _ => None,
    });
    whys.next()
}

/// Deletes the bursts of all but the newest [`MATCHES_KEPT`] matches that have any. A match that is
/// to be kept ([`is_spared`]) keeps its own, and isn't counted.
pub(super) fn prune(root: &Path) {
    let games = fs::read_dir(root).into_iter().flatten().flatten();
    let mut games: Vec<(u64, PathBuf)> = games
        .map(|e| e.path())
        .filter(|game| !is_spared(game))
        .filter_map(|game| Some((bursts_of(&game).map(|(t, ..)| t).max()?, game)))
        .collect();
    games.sort();
    let old = games.len().saturating_sub(MATCHES_KEPT);
    for (_, game) in &games[..old] {
        let _ = fs::remove_dir_all(game.join(FOLDER));
    }
}

/// The bursts of the match in the folder `game`: when each was, why, and its folder.
fn bursts_of(game: &Path) -> impl Iterator<Item = (u64, Why, PathBuf)> + use<> {
    let bursts = fs::read_dir(game.join(FOLDER)).into_iter().flatten();
    bursts.flatten().filter_map(|e| {
        let name = e.file_name().into_string().ok()?;
        let (t, why) = name.split_once('-')?;
        let why = Why::ALL.into_iter().find(|w| w.name() == why)?;
        Some((t.parse().ok()?, why, e.path()))
    })
}

/// The folders of a match's bursts, oldest first. Each is a recording.
pub fn bursts_in(game: &Path) -> Vec<PathBuf> {
    let mut bursts: Vec<_> = bursts_of(game).map(|(t, _, path)| (t, path)).collect();
    bursts.sort();
    bursts.into_iter().map(|(_, path)| path).collect()
}

/// Moves the bursts taken after `t_ms` from one match's folder to another's.
pub(super) fn move_after(from: &Path, to: &Path, t_ms: u64) -> std::io::Result<()> {
    for (_, _, burst) in bursts_of(from).filter(|(t, ..)| *t > t_ms) {
        let folder = to.join(FOLDER);
        fs::create_dir_all(&folder)?;
        fs::rename(&burst, folder.join(burst.file_name().unwrap_or_default()))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::collector::Collector;
    use crate::collector::folders::KEEP_MARK;
    use crate::cut::{CutMeta, Region};
    use crate::layout::Px;
    use crate::matches::NewMatch;
    use crate::replay::Replay;
    use image::RgbaImage;

    const T: u64 = 1_797_983_940_000;

    fn unit(spot: &str, id: &str, x: u32) -> BoardUnit {
        let bar = Px {
            x,
            y: 100,
            w: 116,
            h: 9,
        };
        let spot: crate::state::Spot = spot.parse().expect("a spot");
        BoardUnit {
            place: spot.place(),
            spot,
            star: Some(1),
            unit_id: (!id.is_empty()).then(|| id.into()),
            look: None,
            bar,
            body: bar,
        }
    }

    fn cut(t_ms: u64) -> Arc<Cut> {
        Arc::new(Cut {
            image: RgbaImage::new(8, 4),
            meta: CutMeta {
                region: Region::Board,
                t_ms,
                frame_width: 3440,
                frame_height: 1440,
                hud_dx: 0.0,
                x: 0,
                y: 0,
            },
        })
    }

    fn board(t_ms: u64, units: Vec<BoardUnit>) -> BoardRead {
        BoardRead {
            t_ms,
            enemies: false,
            covered: false,
            dragging: false,
            in_hand: None,
            units,
            instruments: None,
        }
    }

    fn temp_root(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("buddy-burst-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    /// The only burst of the match being collected, and when its cuts were.
    fn written(collector: &Collector, game: &Path) -> (PathBuf, Vec<u64>) {
        collector.flush();
        let [burst] = &*bursts_in(game) else {
            panic!("not one burst");
        };
        let files = Replay::files(burst).expect("cuts");
        (burst.clone(), files.into_iter().map(|(t, _)| t).collect())
    }

    #[test]
    fn tells_what_makes_a_board_hard_to_follow() {
        let a = [unit("A1", "x", 10), unit("A2", "y", 200)];
        let says = |now: &[BoardUnit]| changed(&a, now, 6.0);
        assert_eq!(says(&a), None);
        assert_eq!(says(&a[..1]), None, "sold");
        let more = [a[0].clone(), a[1].clone(), unit("bench1", "z", 10)];
        assert_eq!(says(&more), None, "bought");
        assert_eq!(says(&[unit("B1", "x", 90), a[1].clone()]), Some(Why::Held));
        assert_eq!(says(&[unit("A2", "x", 190), a[1].clone()]), Some(Why::Held));
        assert_eq!(
            says(&[unit("A1", "z", 13), a[1].clone()]),
            Some(Why::Renamed)
        );
        assert_eq!(says(&[unit("A1", "", 13), a[1].clone()]), Some(Why::Lost));
        assert_eq!(says(&[unit("A1", "", 40), a[1].clone()]), None, "it moves");
    }

    #[test]
    fn a_burst_holds_what_came_before_and_after_and_replays_with_its_match() {
        let root = temp_root("keep");
        let collector = Collector::new(root.clone());
        collector.start_run(1, 7, T);
        let game = root.join(collector.game().expect("a game"));
        let see = |t: u64, id: &str| {
            let live = board(T + t, vec![unit("A1", id, 10)]);
            collector.saw_board(1, &cut(T + t), Some(live));
        };
        for i in 0..20 {
            see(i * 100, "x");
        }
        see(2_000, "y");
        for i in 21..40 {
            see(i * 100, "y");
            // Live, a tenth of a second is time enough to write one.
            collector.flush();
        }
        let (burst, times) = written(&collector, &game);
        assert_eq!(burst, game.join(format!(".bursts/{}-renamed", T + 2_000)));
        let kept: Vec<u64> = (10..40).map(|i| T + i * 100).collect();
        assert_eq!(times, kept);
        let json = burst.join(format!("board/{}.json", T + 2_000));
        let json = fs::read_to_string(json).expect("kept");
        let json: serde_json::Value = serde_json::from_str(&json).expect("json");
        assert_eq!(json["live"]["units"][0]["unit_id"], "y");

        // The same again too soon, then once more, then the match has had its two.
        for (at, kept) in [(60_000, 1), (AGAIN_MS + 5_000, 2), (3 * AGAIN_MS, 2)] {
            // The board is back from a fight 25 s before.
            for before in [25_000, 20_000, 15_000, 10_000, 5_000, 0] {
                see(at - before, "a");
            }
            see(at + 100, "b");
            let taken = collector.bursts_taken().into_iter();
            assert_eq!(taken.filter(|(_, why)| *why == Why::Renamed).count(), kept);
        }

        // The match's own cuts don't show them, and a cut in both is read once.
        let own = cut(T + 2_000);
        fs::create_dir_all(game.join("board")).unwrap();
        own.save(
            &game.join(format!("board/{}", T + 2_000)),
            serde_json::json!({}),
        )
        .unwrap();
        assert_eq!(Replay::files(&game).unwrap().len(), 1);
        let all = Replay::files_with_bursts(&game).unwrap();
        let first: Vec<u64> = all.iter().map(|(t, _)| *t).take(30).collect();
        assert_eq!(first, times);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn a_board_back_after_a_fight_is_kept_with_the_end_of_the_fight() {
        let root = temp_root("back");
        let collector = Collector::new(root.clone());
        collector.start_run(1, 7, T);
        let units = || vec![unit("A1", "x", 10)];
        collector.saw_board(1, &cut(T), Some(board(T, units())));
        for t in [29_800, 29_900] {
            collector.saw_board(1, &cut(T + t), None);
        }
        // Read in an epoch that's over.
        collector.saw_board(0, &cut(T + 29_950), Some(board(T + 29_950, units())));
        collector.saw_board(1, &cut(T + 30_000), Some(board(T + 30_000, units())));
        assert_eq!(collector.bursts_taken(), [(T + 30_000, Why::Back)]);
        let game = root.join(collector.game().expect("a game"));
        let (_, times) = written(&collector, &game);
        assert_eq!(times, [29_800, 29_900, 30_000].map(|t| T + t));

        // It belongs to the next match if that had begun, and a restart remembers it.
        let m = NewMatch {
            since_ms: T + 20_000,
            at_ms: T + 40_000,
        };
        collector.new_match(2, m);
        collector.flush();
        assert!(bursts_in(&game).is_empty());
        assert_eq!(collector.bursts_taken(), [(T + 30_000, Why::Back)]);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn of_thirty_boards_a_second_ten_are_kept_and_the_moment_itself() {
        let root = temp_root("rate");
        let collector = Collector::new(root.clone());
        collector.start_run(1, 7, T);
        for i in 0..20 {
            let live = board(
                T + i * 33,
                vec![unit("A1", if i < 16 { "x" } else { "y" }, 10)],
            );
            collector.saw_board(1, &cut(T + i * 33), Some(live));
        }
        let game = root.join(collector.game().expect("a game"));
        let (_, times) = written(&collector, &game);
        let kept = [0, 3, 6, 9, 12, 15, 16, 19];
        assert_eq!(times, kept.map(|i| T + i * 33));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn only_the_newest_matches_and_the_marked_keep_theirs() {
        let root = temp_root("prune");
        let game = |i: usize| root.join(format!("2026-12-01-p{i:02}"));
        for i in 0..MATCHES_KEPT + 3 {
            fs::create_dir_all(game(i).join(FOLDER).join(format!("{i}00-held"))).unwrap();
        }
        fs::write(game(0).join(KEEP_MARK), "").unwrap();
        fs::create_dir_all(root.join("notes")).unwrap();
        prune(&root);
        let has = |i: usize| !bursts_in(&game(i)).is_empty();
        assert!(has(0) && !has(1) && !has(2) && game(1).exists());
        assert!((3..MATCHES_KEPT + 3).all(has));
        let _ = fs::remove_dir_all(&root);
    }
}
