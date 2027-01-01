//! A recording read again as the hub reads the live game: each frame through the gate, and what it
//! lets through read by the pipelines that say which units the player has ([`REGIONS`]).
//!
//! What was read at each [`Moment`] can be saved, the units' pictures too. Then another way to name
//! or follow units, or another network, is tried on it in seconds, without the frames.

mod files;
mod moment;

use std::collections::{BTreeSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use buddy_vision::ocr::TextReader;
use image::RgbaImage;

pub use self::files::{frames_in, images_in};
pub use self::moment::{Moment, Read};
use crate::bench;
use crate::cut::{Cut, Region, Seen};
use crate::dataset;
use crate::engine::Engine;
use crate::gate::Scene;
use crate::pipelines::board::RoundKind;
use crate::state::{Reading, RoundSeen};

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

/// How many files are loaded ahead of the one being read.
const AHEAD: usize = 8;

/// A file of a recording: a whole frame, or a cut of one.
enum Loaded {
    Frame(RgbaImage),
    Cut(Box<Cut>),
}

impl Loaded {
    fn of(path: &Path) -> Option<Self> {
        Some(if path.with_extension("json").exists() {
            Self::Cut(Box::new(Cut::load(path).ok()?.0))
        } else {
            Self::Frame(image::open(path).ok()?.to_rgba8())
        })
    }
}

/// Reads a recording from its first frame to its last.
pub struct Replay {
    engine: Engine,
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
            engine: Engine::of(&REGIONS, ocr),
            stages: Vec::new(),
            video: false,
        }
    }

    /// What there is to read in a recording, and when each was captured, in order: its frames
    /// ([`frames_in`]) or, of a match of the collected dataset, its cuts.
    pub fn files(dir: &Path) -> Result<Vec<(u64, PathBuf)>, String> {
        let cuts = dataset::cuts_in(dir);
        if cuts.is_empty() {
            return frames_in(dir);
        }
        let t_ms = |p: &Path| p.file_stem()?.to_str()?.parse().ok();
        let timed = |p: PathBuf| Some((t_ms(&p)?, p));
        let mut cuts: Vec<(u64, PathBuf)> = cuts.into_iter().filter_map(timed).collect();
        cuts.sort();
        Ok(cuts)
    }

    /// [`Self::files`] of a collected match, with those of its bursts ([`crate::dataset`]) among them.
    pub fn files_with_bursts(game: &Path) -> Result<Vec<(u64, PathBuf)>, String> {
        let mut files = Self::files(game)?;
        let of_board = |(_, p): &&(u64, PathBuf)| p.parent().is_some_and(|d| d.ends_with("board"));
        let own: BTreeSet<u64> = files.iter().filter(of_board).map(|(t, _)| *t).collect();
        for burst in dataset::bursts_in(game) {
            let cuts = Self::files(&burst.folder(game))?.into_iter();
            files.extend(cuts.filter(|(t, _)| !own.contains(t)));
        }
        files.sort();
        Ok(files)
    }

    /// Reads the files, in order, and gives `take` what each showed. One that isn't an image is
    /// passed over.
    pub fn read(
        &mut self,
        files: &[(u64, PathBuf)],
        mut take: impl FnMut(Moment) -> Result<(), String>,
    ) -> Result<(), String> {
        self.stages = files
            .iter()
            .filter_map(|(_, path)| bench::stage_in(path))
            .collect();
        std::thread::scope(|s| {
            // Most of the time goes to decoding, and that needs no order.
            let mut loads = files
                .iter()
                .map(|(t_ms, path)| (*t_ms, path, s.spawn(|| Loaded::of(path))));
            let mut ahead: VecDeque<_> = loads.by_ref().take(AHEAD).collect();
            while let Some((t_ms, path, load)) = ahead.pop_front() {
                ahead.extend(loads.next());
                if let Ok(Some(loaded)) = load.join() {
                    take(self.moment(t_ms, path, loaded))?;
                }
            }
            Ok(())
        })
    }

    fn moment(&mut self, t_ms: u64, path: &Path, loaded: Loaded) -> Moment {
        let (cuts, closed) = match loaded {
            Loaded::Cut(cut) => {
                self.keep_round(t_ms);
                (vec![*cut], Vec::new())
            }
            Loaded::Frame(image) => self.cuts(&image, t_ms),
        };
        for region in &closed {
            self.engine.state.out_of_sight(*region);
        }
        let in_order = REGIONS.map(|region| cuts.iter().find(|c| c.region() == region));
        let reads = in_order.into_iter().flatten();
        let reads = reads.filter_map(|cut| self.read_cut(cut, t_ms)).collect();
        let file = path.file_name().unwrap_or_default().to_string_lossy();
        Moment {
            t_ms,
            file: file.into_owned(),
            closed,
            reads,
        }
    }

    /// What the gate lets through of a frame, and the regions it closes.
    fn cuts(&mut self, frame: &RgbaImage, t_ms: u64) -> (Vec<Cut>, Vec<Region>) {
        let Engine { ingress, state, .. } = &mut self.engine;
        let read = |region| REGIONS.contains(&region);
        let (verdict, seen) = ingress.admit(frame, t_ms, state.stage.value, read);
        let mut cuts: Vec<Cut> = seen.iter().map(Seen::cut).collect();
        if self.video && verdict.scene == Scene::Unsure {
            let board = |c: &Cut| c.region() == Region::Board;
            cuts.extend(ingress.cut(frame, t_ms).into_iter().filter(board));
        }
        let closed = REGIONS.into_iter().filter(|r| !verdict.opens(*r));
        (cuts, closed.collect())
    }

    /// Live, the stage lane says at every frame that the round is still on. A collected match keeps
    /// only a cut now and then, so what they say of the time between them stands in for it.
    fn keep_round(&mut self, t_ms: u64) {
        let Some(stage) = self.engine.state.stage.value else {
            return;
        };
        if RoundKind::of(stage) == bench::round_at(&self.stages, t_ms)
            && let Some(lane) = self.engine.state.lanes.get_mut(Region::Stage.name())
        {
            lane.seen_ms = t_ms;
        }
    }

    fn read_cut(&mut self, cut: &Cut, t_ms: u64) -> Option<Read> {
        let fresh = self.engine.read(cut, t_ms)?;
        let covered = matches!(&fresh.reading, Reading::Board { board: Some(b), .. } if b.covered);
        if self.video && covered {
            return None;
        }
        let read = Read::new(fresh, cut);
        read.show(&mut self.engine.state, t_ms, |r| Some(r.clone()));
        Some(read)
    }
}
