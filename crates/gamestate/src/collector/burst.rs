//! Short bursts of board cuts round the moments that are hardest to follow: a unit picked up or put
//! down, one that stands still and changes its name or loses it, and the board coming back after a
//! fight ([`Why`]). The collector's other cuts are half a minute apart and say nothing of these, which
//! are over within a second.
//!
//! The last [`BEFORE_MS`] of cuts are always at hand. When such a moment comes, they and those of
//! the next [`AFTER_MS`] are kept, each as it was read, fewer while nothing moves. A match costs up to
//! about 350 MB, and the few that keep theirs ([`crate::dataset`]) 3 GB.
//!
//! Each cut's JSON has the units as they were named at the time (`live`). A burst ([`Burst::folder`])
//! can be replayed by itself or with its match ([`crate::replay::Replay::files_with_bursts`]).

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use super::writer::Writer;
use crate::cut::{Cut, CutNotes};
use crate::dataset::{Burst, Why, save_cut};
use crate::matches::Generation;
use crate::state::{BoardRead, BoardUnit};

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

/// How long the player's board is gone in a fight, at least.
const FIGHT_MS: u64 = 10_000;
/// Boards further apart aren't compared: a still one is read again before that
/// (`hub::lane::REREAD_AFTER_MS`).
const COMPARED_MS: u64 = 4_000;
/// How far the bar of a unit that stands still may be from where it was, in a frame 1440 high.
const STILL_PX: f32 = 6.0;
/// The cuts at hand, whatever their times say: about 6 MB each.
const AT_HAND: usize = 12;
/// The jobs that may wait to be written with a cut still being taken.
pub(super) const WAITING: usize = 20;

pub(super) struct Bursts {
    writer: Arc<Writer>,
    /// `None` before the first match.
    watch: Mutex<Option<Watch>>,
}

struct Watch {
    /// The hub's epoch this is of, and the match's folder.
    generation: Generation,
    game: PathBuf,
    /// The newest cuts, oldest first.
    at_hand: VecDeque<Shot>,
    /// The last planning board.
    last: Option<Arc<BoardRead>>,
    /// The match's bursts.
    taken: Vec<Burst>,
    /// The one being kept.
    now: Option<Now>,
}

/// A cut as it was read. The picture is the lane's own, not a copy.
#[derive(Clone)]
struct Shot {
    cut: Arc<Cut>,
    live: Option<Arc<BoardRead>>,
}

struct Now {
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

    /// The match in the folder `game` is collected from now on, as the hub's epoch `generation`. Its
    /// bursts are those `found` there, or known from before: they may not all be written yet.
    pub fn start_run(&self, generation: Generation, game: &Path, found: Vec<Burst>) {
        let mut watch = self.watch();
        let taken = match watch.take() {
            Some(last) if last.game == game => last.taken,
            _ => found,
        };
        *watch = Some(Watch::of(generation, game, taken));
    }

    /// The next match is collected into the folder `game`, with what was taken after `since_ms`.
    pub fn new_match(&self, generation: Generation, game: &Path, since_ms: u64) {
        let mut watch = self.watch();
        let mut taken = watch.take().map(|last| last.taken).unwrap_or_default();
        taken.retain(|burst| burst.t_ms > since_ms);
        *watch = Some(Watch::of(generation, game, taken));
    }

    #[cfg(test)]
    pub fn taken(&self) -> Vec<Burst> {
        let watch = self.watch();
        watch.as_ref().map_or_else(Vec::new, |w| w.taken.clone())
    }

    /// Takes note of a board cut read in the hub's epoch `generation`. `live` is the board as it was
    /// named, or `None` when it didn't show a planning board. A fight was last on screen at `fight_ms`.
    pub fn saw(
        &self,
        generation: Generation,
        cut: &Arc<Cut>,
        live: Option<BoardRead>,
        fight_ms: Option<u64>,
    ) {
        let mut watch = self.watch();
        let Some(watch) = watch.as_mut().filter(|w| w.generation == generation) else {
            return;
        };
        let shot = Shot {
            cut: cut.clone(),
            live: live.map(Arc::new),
        };
        let shots = watch.take(shot, fight_ms);
        let Some(burst) = &watch.now else { return };
        let dir = burst.folder.join(cut.region().name());
        for Shot { cut, live } in shots {
            if self.writer.waiting() >= WAITING {
                return;
            }
            let dir = dir.clone();
            self.writer.give(move || {
                let notes = CutNotes {
                    live: Some(serde_json::json!(live.as_deref())),
                    ..CutNotes::default()
                };
                save_cut(&cut, &dir, notes);
            });
        }
    }
}

impl Watch {
    fn of(generation: Generation, game: &Path, taken: Vec<Burst>) -> Self {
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
    fn take(&mut self, shot: Shot, fight_ms: Option<u64>) -> Vec<Shot> {
        let t = shot.cut.meta.t_ms;
        let why = shot.live.as_ref().and_then(|board| {
            let still_px = STILL_PX * shot.cut.meta.frame_height as f32 / 1440.0;
            let last = self.last.replace(board.clone())?;
            let fought = fight_ms.is_some_and(|fight| (last.t_ms..t).contains(&fight));
            match t.saturating_sub(last.t_ms) {
                FIGHT_MS.. if fought => Some(Why::Back),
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
        let of_kind = self.taken.iter().filter(|b| b.why == why).count();
        let apart = |b: &Burst| if b.why == why { AGAIN_MS } else { APART_MS };
        let soon = |b: &Burst| t < b.t_ms + apart(b);
        of_kind < why.most() && !self.taken.iter().any(soon)
    }

    fn begin(&mut self, t: u64, why: Why) -> Vec<Shot> {
        let shots: Vec<Shot> = self.at_hand.iter().cloned().collect();
        let burst = Burst { t_ms: t, why };
        self.taken.push(burst);
        self.now = Some(Now {
            folder: burst.folder(&self.game),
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

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;
    use crate::collector::Collector;
    use crate::cut::Region;
    use crate::dataset::bursts_in;
    use crate::layout::Px;
    use crate::matches::NewMatch;
    use crate::replay::Replay;
    use crate::testing::{self, TempDir, meta};
    use image::RgbaImage;

    const T: u64 = 1_797_983_940_000;

    fn unit(spot: &str, id: &str, x: u32) -> BoardUnit {
        let bar = Px {
            x,
            y: 100,
            w: 116,
            h: 9,
        };
        BoardUnit {
            unit_id: (!id.is_empty()).then(|| id.into()),
            bar,
            body: bar,
            ..testing::unit(spot.parse().expect("a spot"), 1)
        }
    }

    fn cut(t_ms: u64) -> Arc<Cut> {
        Arc::new(Cut {
            image: RgbaImage::new(8, 4),
            meta: meta(Region::Board, t_ms),
        })
    }

    fn board(t_ms: u64, units: Vec<BoardUnit>) -> BoardRead {
        BoardRead {
            t_ms,
            units,
            ..BoardRead::default()
        }
    }

    /// The only burst of the match being collected, and when its cuts were.
    fn written(collector: &Collector, game: &Path) -> (PathBuf, Vec<u64>) {
        collector.flush();
        let [burst] = &*bursts_in(game) else {
            panic!("not one burst");
        };
        let burst = burst.folder(game);
        let files = Replay::files(&burst).expect("cuts");
        (burst, files.into_iter().map(|f| f.t_ms).collect())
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
        let root = TempDir::new();
        let collector = Collector::new(root.to_path_buf());
        collector.run_on(1, 7, T);
        let game = root.join(collector.game().expect("a game"));
        let see = |t: u64, id: &str| {
            let live = board(T + t, vec![unit("A1", id, 10)]);
            collector.saw_board(Generation(1), &cut(T + t), Some(live), None);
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
        let live = CutNotes::load(&json).expect("kept").live.expect("named");
        assert_eq!(live["units"][0]["unit_id"], "y");

        // The same again too soon, then once more, then the match has had its two.
        for (at, kept) in [(60_000, 1), (AGAIN_MS + 5_000, 2), (3 * AGAIN_MS, 2)] {
            see(at, "a");
            see(at + 100, "b");
            let taken = collector.bursts_taken().into_iter();
            assert_eq!(taken.filter(|b| b.why == Why::Renamed).count(), kept);
        }

        // The match's own cuts don't show them, and a cut in both is read once.
        let own = cut(T + 2_000);
        fs::create_dir_all(game.join("board")).unwrap();
        let own_path = game.join(format!("board/{}", T + 2_000));
        own.save(&own_path, CutNotes::default()).unwrap();
        assert_eq!(Replay::files(&game).unwrap().len(), 1);
        let all = Replay::files_with_bursts(&game).unwrap();
        let first: Vec<u64> = all.iter().map(|f| f.t_ms).take(30).collect();
        assert_eq!(first, times);
    }

    #[test]
    fn a_board_back_after_a_fight_is_kept_with_the_end_of_the_fight() {
        let root = TempDir::new();
        let collector = Collector::new(root.to_path_buf());
        collector.run_on(1, 7, T);
        let see = |generation: u64, t: u64, planning: bool, fight: Option<u64>| {
            let live = planning.then(|| board(T + t, vec![unit("A1", "x", 10)]));
            collector.saw_board(
                Generation(generation),
                &cut(T + t),
                live,
                fight.map(|t| T + t),
            );
        };
        see(1, 0, true, None);
        see(1, 29_800, false, Some(29_700));
        see(1, 29_900, false, Some(29_700));
        // Read in an epoch that's over.
        see(0, 29_950, true, Some(29_700));
        see(1, 30_000, true, Some(29_700));
        let back = Burst {
            t_ms: T + 30_000,
            why: Why::Back,
        };
        assert_eq!(collector.bursts_taken(), [back]);
        let game = root.join(collector.game().expect("a game"));
        let (_, times) = written(&collector, &game);
        assert_eq!(times, [29_800, 29_900, 30_000].map(|t| T + t));

        // It belongs to the next match if that had begun, and a restart remembers it.
        let m = NewMatch {
            since_ms: T + 20_000,
            at_ms: T + 40_000,
        };
        collector.new_match(Generation(2), m);
        collector.flush();
        assert!(bursts_in(&game).is_empty());
        assert_eq!(collector.bursts_taken(), [back]);
    }

    #[test]
    fn a_board_back_from_anything_but_a_fight_is_nothing_to_keep() {
        let root = TempDir::new();
        let collector = Collector::new(root.to_path_buf());
        collector.run_on(1, 7, T);
        let see = |t: u64, fight: Option<u64>| {
            let live = board(T + t, vec![unit("A1", "x", 10)]);
            collector.saw_board(Generation(1), &cut(T + t), Some(live), fight.map(|t| T + t));
        };
        see(0, None);
        see(30_000, None);
        // The last fight was before the board was last seen, or has begun since it was captured.
        see(60_000, Some(20_000));
        see(90_000, Some(90_010));
        assert_eq!(collector.bursts_taken(), []);
    }

    #[test]
    fn of_thirty_boards_a_second_ten_are_kept_and_the_moment_itself() {
        let root = TempDir::new();
        let collector = Collector::new(root.to_path_buf());
        collector.run_on(1, 7, T);
        for i in 0..20 {
            let live = board(
                T + i * 33,
                vec![unit("A1", if i < 16 { "x" } else { "y" }, 10)],
            );
            collector.saw_board(Generation(1), &cut(T + i * 33), Some(live), None);
        }
        let game = root.join(collector.game().expect("a game"));
        let (_, times) = written(&collector, &game);
        let kept = [0, 3, 6, 9, 12, 15, 16, 19];
        assert_eq!(times, kept.map(|i| T + i * 33));
    }
}
