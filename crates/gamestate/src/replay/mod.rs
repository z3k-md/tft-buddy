//! A recording read again through the gate, as the hub reads the live game: what it lets through of
//! each frame is read by the pipelines that say which units the player has ([`REGIONS`]). Unlike the
//! hub's lanes, they read what hasn't changed too.
//!
//! What was read at each [`Moment`] can be saved, the units' pictures too. Then another way to name
//! or follow units, or another network, is tried on it in seconds, without the frames.

mod files;
mod moment;

use std::collections::{BTreeSet, VecDeque};
use std::path::Path;
use std::sync::Arc;

use buddy_vision::ocr::TextReader;
use image::RgbaImage;

use self::files::named_by_time;
pub use self::files::{Recorded, frames_in, images_in};
pub use self::moment::{Moment, Read};
use crate::cut::{Cut, Region, Seen};
use crate::dataset;
use crate::engine::InTurn;
use crate::gate::Scene;
use crate::ingress::Ingress;
use crate::pipelines::board::{BoardPipeline, RoundKind};
use crate::state::{GameState, Reading, RoundSeen};

/// The regions read, in the order they are: the board comes last, as it's named by what the others
/// say.
pub const REGIONS: [Region; 6] = [
    Region::Players,
    Region::Stage,
    Region::Level,
    Region::Shop,
    Region::Traits,
    Region::Board,
];

/// How many frames are loaded ahead of the one being read.
const AHEAD: usize = 8;

enum Loaded {
    Frame(RgbaImage),
    Cut(Cut),
}

impl Loaded {
    fn of(path: &Path) -> Result<Self, String> {
        if path.with_extension("json").exists() {
            return Ok(Self::Cut(Cut::load(path)?.0));
        }
        let image = image::open(path).map_err(|e| e.to_string())?;
        Ok(Self::Frame(image.to_rgba8()))
    }
}

/// Whether two files of a recording are cuts of the same frame, which they're both named after.
fn of_one_frame(a: &Recorded, b: &Recorded) -> bool {
    a.t_ms == b.t_ms && a.path.file_name() == b.path.file_name()
}

/// Reads a recording from its first frame to its last.
pub struct Replay {
    ingress: Ingress,
    pipelines: InTurn,
    state: GameState,
    /// What the stage cuts of the collected match being read show.
    stages: Vec<RoundSeen>,
    /// The frames are stills of a compressed video: the thin gold lines the gate finds the player
    /// list by lose their colour there, so a board is read without the list, unless a panel
    /// covers it.
    pub video: bool,
}

impl Replay {
    pub fn new(ocr: &Arc<dyn TextReader>) -> Self {
        Self {
            ingress: Ingress::new(),
            pipelines: InTurn::new(&REGIONS, ocr),
            state: GameState::default(),
            stages: Vec::new(),
            video: false,
        }
    }

    /// Reads the boards by [`BoardPipeline::with_bench`].
    pub fn with_bench(mut self, x: f32) -> Self {
        let board = BoardPipeline::with_bench(x);
        self.pipelines.replace(Box::new(board));
        self
    }

    /// What there is to read in a recording, in order: its frames ([`frames_in`]) or, of a match of
    /// the collected dataset, its cuts.
    pub fn files(dir: &Path) -> Result<Vec<Recorded>, String> {
        let cuts = dataset::cuts_in(dir);
        if cuts.is_empty() {
            return frames_in(dir);
        }
        let mut cuts: Vec<Recorded> = cuts.into_iter().filter_map(named_by_time).collect();
        cuts.sort();
        Ok(cuts)
    }

    /// [`Self::files`] of a collected match, with those of its bursts ([`crate::dataset`]) among them.
    pub fn files_with_bursts(game: &Path) -> Result<Vec<Recorded>, String> {
        let mut files = Self::files(game)?;
        let of_board = |f: &&Recorded| f.path.parent().is_some_and(|d| d.ends_with("board"));
        let own: BTreeSet<u64> = files.iter().filter(of_board).map(|f| f.t_ms).collect();
        for burst in dataset::bursts_in(game) {
            let cuts = Self::files(&burst.folder(game))?.into_iter();
            files.extend(cuts.filter(|f| !own.contains(&f.t_ms)));
        }
        files.sort();
        Ok(files)
    }

    /// Reads the files, in order, and gives `take` what each frame showed. Says how many couldn't be
    /// loaded: they're named on stderr and passed over.
    pub fn read<'a>(
        &mut self,
        files: &'a [Recorded],
        mut take: impl FnMut(Moment) -> Result<(), String>,
    ) -> Result<usize, String> {
        self.stages = files
            .iter()
            .filter_map(|f| dataset::stage_in(&f.path))
            .collect();
        let mut unread = 0;
        std::thread::scope(|s| {
            // Most of the time goes to decoding, and that needs no order.
            let load = |f: &'a Recorded| (&f.path, s.spawn(|| Loaded::of(&f.path)));
            let mut frames = files
                .chunk_by(of_one_frame)
                .map(|files| (&files[0], files.iter().map(load).collect::<Vec<_>>()));
            let mut ahead: VecDeque<_> = frames.by_ref().take(AHEAD).collect();
            while let Some((first, loads)) = ahead.pop_front() {
                ahead.extend(frames.next());
                let mut loaded = Vec::new();
                for (path, load) in loads {
                    match load.join().unwrap_or_else(|_| Err("it panicked".into())) {
                        Ok(part) => loaded.push(part),
                        Err(e) => {
                            eprintln!("couldn't load {}: {e}", path.display());
                            unread += 1;
                        }
                    }
                }
                if !loaded.is_empty() {
                    take(self.moment(first, loaded))?;
                }
            }
            Ok(unread)
        })
    }

    /// Reads a frame, or the cuts kept of one, `first` the first of its files.
    fn moment(&mut self, first: &Recorded, loaded: Vec<Loaded>) -> Moment {
        let t_ms = first.t_ms;
        let (mut cuts, mut closed) = (Vec::new(), Vec::new());
        for part in loaded {
            match part {
                Loaded::Frame(image) => (cuts, closed) = self.cuts(&image, t_ms),
                Loaded::Cut(cut) => {
                    self.keep_round(t_ms);
                    cuts.push(cut);
                }
            }
        }
        for region in &closed {
            self.state.out_of_sight(*region);
        }
        let in_order = REGIONS.map(|region| cuts.iter().find(|c| c.region() == region));
        let reads = in_order.into_iter().flatten();
        let reads = reads.filter_map(|cut| self.read_cut(cut)).collect();
        let file = first.path.file_name().unwrap_or_default().to_string_lossy();
        Moment {
            t_ms,
            file: file.into_owned(),
            closed,
            reads,
        }
    }

    /// What the gate lets through of a frame, and the regions it closes.
    fn cuts(&mut self, frame: &RgbaImage, t_ms: u64) -> (Vec<Cut>, Vec<Region>) {
        let (ingress, round) = (&mut self.ingress, self.state.stage.value);
        let due = ingress.due(frame, t_ms);
        let (verdict, mut seen) = ingress.admit(due, round, |r| REGIONS.contains(&r));
        if self.video && verdict.scene == Scene::Unsure {
            seen.extend(ingress.find(frame.into(), t_ms, |r| r == Region::Board));
        }
        let closed = REGIONS.into_iter().filter(|r| !verdict.opens(*r));
        (seen.iter().map(Seen::cut).collect(), closed.collect())
    }

    /// Live, the stage lane says at every frame that the round is still on. A collected match keeps
    /// only a cut now and then, so what they say of the time between them stands in for it.
    fn keep_round(&mut self, t_ms: u64) {
        let Some(stage) = self.state.stage.value else {
            return;
        };
        if RoundKind::of(stage) == dataset::round_at(&self.stages, t_ms)
            && let Some(lane) = self.state.lanes.get_mut(&Region::Stage)
        {
            lane.seen_ms = t_ms;
        }
    }

    fn read_cut(&mut self, cut: &Cut) -> Option<Read> {
        let fresh = self.pipelines.read(cut, &self.state)?;
        let covered = matches!(&fresh.reading, Reading::Board { board: Some(b), .. } if b.covered);
        if self.video && covered {
            return None;
        }
        let read = Read::new(&fresh, cut);
        self.state.take(fresh);
        Some(read)
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::cut::CutNotes;
    use crate::ingress::Ingress;
    use crate::testing::{Says, TempDir, with_round};

    /// What a recording's boards were read as being in, in order.
    fn rounds(dir: &Path, video: bool) -> Vec<RoundKind> {
        let ocr: Arc<dyn TextReader> = Arc::new(Says("2-1"));
        let mut replay = Replay::new(&ocr);
        replay.video = video;
        let mut rounds = Vec::new();
        let files = Replay::files(dir).expect("files");
        let took = replay.read(&files, |moment| {
            rounds.extend(moment.reads.iter().filter_map(|read| match read.reading {
                Reading::Board { round, .. } => Some(round),
                _ => None,
            }));
            Ok(())
        });
        took.expect("read");
        rounds
    }

    /// Keeps a region of a frame captured at `t_ms`, as the collector does.
    fn keep(game: &Path, region: Region, t_ms: u64, round: u8) {
        let cuts = Ingress::new().cut(&with_round(), t_ms);
        let cut = cuts.iter().find(|cut| cut.region() == region);
        let dir = game.join(region.name());
        std::fs::create_dir_all(&dir).unwrap();
        let notes = CutNotes {
            values: Some(json!({ "stage": { "stage": 2, "round": round } })),
            ..CutNotes::default()
        };
        let saved = cut.expect("a cut").save(&dir.join(t_ms.to_string()), notes);
        saved.expect("saved");
    }

    #[test]
    fn of_the_cuts_of_one_frame_the_board_is_read_last() {
        let game = TempDir::new();
        keep(&game, Region::Board, 1_000, 1);
        keep(&game, Region::Stage, 1_000, 1);
        assert_eq!(rounds(&game, false), [RoundKind::Pvp]);
    }

    #[test]
    fn a_cut_that_wont_load_is_counted_and_the_rest_of_its_frame_read() {
        let game = TempDir::new();
        keep(&game, Region::Board, 1_000, 1);
        keep(&game, Region::Stage, 1_000, 1);
        std::fs::write(game.join("stage/1000.png"), "half a pict").unwrap();
        let mut read = Vec::new();
        let ocr: Arc<dyn TextReader> = Arc::new(Says("2-1"));
        let unread = Replay::new(&ocr).read(&Replay::files(&game).unwrap(), |moment| {
            read.extend(moment.reads.iter().map(|read| read.reading.region()));
            Ok(())
        });
        assert_eq!((unread, read), (Ok(1), vec![Region::Board]));
    }

    #[test]
    fn a_round_is_still_on_until_a_stage_cut_says_otherwise() {
        let game = TempDir::new();
        keep(&game, Region::Stage, 0, 1);
        keep(&game, Region::Board, 30_000, 1);
        keep(&game, Region::Stage, 60_000, 3);
        // No later one says how long this one lasted.
        keep(&game, Region::Board, 90_000, 1);
        assert_eq!(rounds(&game, false), [RoundKind::Pvp, RoundKind::Unknown]);
    }

    #[test]
    fn a_videos_board_is_read_though_the_player_list_cant_be_found() {
        let video = TempDir::new();
        with_round().save(video.join("1000.png")).unwrap();
        assert_eq!(rounds(&video, false), []);
        assert_eq!(rounds(&video, true), [RoundKind::Pvp]);
    }
}
