//! A recording read again as the hub reads the live game: each frame through the gate, and what it
//! lets through read by the pipelines that say which units the player has ([`REGIONS`]).
//!
//! What was read at each [`Moment`] can be saved, the units' pictures too. Then another way to name
//! or follow units, or another network, is tried on it in seconds, without the frames.

use std::collections::{BTreeSet, VecDeque};
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use buddy_vision::ocr::TextReader;
use image::{RgbImage, RgbaImage};
use serde::{Deserialize, Serialize};

use crate::bench;
use crate::collector::burst;
use crate::cut::{Cut, Region, Seen};
use crate::gate::Scene;
use crate::ingress::Ingress;
use crate::matches::{MatchWatch, NewMatch};
use crate::pipeline::Pipeline;
use crate::pipelines;
use crate::pipelines::board::RoundKind;
use crate::sight::{self, Glances, PORTRAIT};
use crate::state::{BoardRead, GameState, Reading, Stage};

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

/// What one frame of a recording showed.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Moment {
    /// When it was captured, Unix ms.
    pub t_ms: u64,
    pub file: String,
    /// The regions the gate let nothing through of.
    pub closed: Vec<Region>,
    pub reads: Vec<Read>,
}

/// What one region showed.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Read {
    pub reading: Reading,
    /// The match that this read showed to have begun.
    pub new_match: Option<NewMatch>,
    /// How long it took to read, ms.
    #[serde(skip)]
    pub ms: f32,
    /// A board's units as they looked ([`sight::portrait`]), in its order; `None` for one that
    /// wasn't looked at.
    #[serde(skip)]
    pub portraits: Vec<Option<RgbImage>>,
    /// What a saved reading leaves out: whether each unit was looked at, and whether each card of
    /// the shop is unread, and changing.
    looked: Vec<bool>,
    cards: Vec<(bool, bool)>,
}

impl Moment {
    /// Has `state` take it in, each reading as `how` gives it, or not at all.
    pub fn show(&self, state: &mut GameState, how: impl Fn(&Reading) -> Option<Reading>) {
        for region in &self.closed {
            state.out_of_sight(*region);
        }
        for read in &self.reads {
            read.show(state, self.t_ms, &how);
        }
    }

    /// The player's board, if it showed one.
    pub fn board(&self) -> Option<(&BoardRead, &Read)> {
        self.reads.iter().find_map(|read| match &read.reading {
            Reading::Board { board, .. } => Some((board.as_ref()?, read)),
            _ => None,
        })
    }

    /// Writes it as a line of `lines`, and its pictures to `pictures`.
    pub fn save(&self, lines: &mut impl Write, pictures: &mut impl Write) -> Result<(), String> {
        let line = serde_json::to_string(self).map_err(|e| e.to_string())?;
        writeln!(lines, "{line}").map_err(|e| e.to_string())?;
        for picture in self.reads.iter().flat_map(|r| r.portraits.iter().flatten()) {
            pictures.write_all(picture).map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    /// Every moment saved to `lines` and `pictures`, one after the other. Its units are looked at
    /// again, by the network in use now.
    pub fn saved<L: BufRead, P: std::io::Read>(
        lines: L,
        mut pictures: P,
    ) -> impl Iterator<Item = Result<Moment, String>> {
        let mut glances = Glances::default();
        lines.lines().map(move |line| {
            let line = line.map_err(|e| e.to_string())?;
            let mut moment: Moment = serde_json::from_str(&line).map_err(|e| e.to_string())?;
            for read in &mut moment.reads {
                read.restore(&mut pictures, moment.t_ms, &mut glances)?;
            }
            Ok(moment)
        })
    }
}

impl Read {
    fn new(reading: Reading, new_match: Option<NewMatch>, ms: f32, cut: &Cut) -> Self {
        let mut read = Read {
            reading,
            new_match,
            ms,
            portraits: Vec::new(),
            looked: Vec::new(),
            cards: Vec::new(),
        };
        match &read.reading {
            Reading::Board { board: Some(b), .. } => {
                let portrait = |u: &crate::state::BoardUnit| {
                    u.look.is_some().then(|| sight::portrait(cut, u.bar))
                };
                read.portraits = b.units.iter().map(portrait).collect();
                read.looked = read.portraits.iter().map(Option::is_some).collect();
            }
            Reading::Shop { shop: Some(slots) } => {
                read.cards = slots.iter().map(|s| (s.unread, s.changed)).collect();
            }
            _ => {}
        }
        read
    }

    /// Puts back what a saved reading leaves out.
    fn restore(
        &mut self,
        pictures: &mut impl std::io::Read,
        t_ms: u64,
        glances: &mut Glances,
    ) -> Result<(), String> {
        match &mut self.reading {
            Reading::Board { board: Some(b), .. } => {
                for (unit, looked) in b.units.iter_mut().zip(&self.looked) {
                    let portrait = if *looked {
                        let mut portrait = RgbImage::new(PORTRAIT, PORTRAIT);
                        let bytes = &mut *portrait;
                        pictures.read_exact(bytes).map_err(|e| e.to_string())?;
                        Some(portrait)
                    } else {
                        None
                    };
                    let look = |p| glances.look_at(p, unit.bar, t_ms);
                    unit.look = portrait.as_ref().map(look);
                    unit.unit_id = unit
                        .look
                        .as_ref()
                        .and_then(|l| l.champion())
                        .map(str::to_owned);
                    self.portraits.push(portrait);
                }
                glances.end_board();
            }
            Reading::Shop { shop: Some(slots) } => {
                for (slot, (unread, changed)) in slots.iter_mut().zip(&self.cards) {
                    (slot.unread, slot.changed) = (*unread, *changed);
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn show(&self, state: &mut GameState, t_ms: u64, how: impl Fn(&Reading) -> Option<Reading>) {
        if let Some(m) = self.new_match {
            state.new_match(m);
        }
        let region = self.reading.region().name();
        let lane = state.lanes.entry(region).or_default();
        (lane.t_ms, lane.seen_ms) = (t_ms, t_ms);
        if let Some(reading) = how(&self.reading) {
            state.apply(reading, t_ms);
        }
    }
}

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
    pipelines: [Box<dyn Pipeline>; REGIONS.len()],
    state: GameState,
    watch: MatchWatch,
    ingress: Ingress,
    /// The stage cuts of the collected match being read.
    stages: Vec<(u64, Option<Stage>)>,
    /// The frames are stills of a compressed video: the thin gold lines the gate finds the player
    /// list by lose their colour there, so a board is read without the list, unless a panel
    /// covers it.
    pub video: bool,
}

impl Replay {
    pub fn new(ocr: &Arc<dyn TextReader>) -> Self {
        Self {
            pipelines: REGIONS.map(|r| pipelines::make(r, ocr.clone())),
            state: GameState::default(),
            watch: MatchWatch::default(),
            ingress: Ingress::new(),
            stages: Vec::new(),
            video: false,
        }
    }

    /// What there is to read in a recording, and when each was captured, in order: its frames
    /// ([`bench::frames_in`]) or, of a match of the collected dataset, its cuts.
    pub fn files(dir: &Path) -> Result<Vec<(u64, PathBuf)>, String> {
        let cuts = bench::cuts_in(dir);
        if cuts.is_empty() {
            return bench::frames_in(dir);
        }
        let t_ms = |p: &Path| p.file_stem()?.to_str()?.parse().ok();
        let timed = |p: PathBuf| Some((t_ms(&p)?, p));
        let mut cuts: Vec<(u64, PathBuf)> = cuts.into_iter().filter_map(timed).collect();
        cuts.sort();
        Ok(cuts)
    }

    /// [`Self::files`] of a collected match, with those of its bursts ([`crate::collector::burst`]) among them.
    pub fn files_with_bursts(game: &Path) -> Result<Vec<(u64, PathBuf)>, String> {
        let mut files = Self::files(game)?;
        let of_board = |(_, p): &&(u64, PathBuf)| p.parent().is_some_and(|d| d.ends_with("board"));
        let own: BTreeSet<u64> = files.iter().filter(of_board).map(|(t, _)| *t).collect();
        for burst in burst::bursts_in(game) {
            let cuts = Self::files(&burst)?.into_iter();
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
        let mut closed = Vec::new();
        let cuts = match loaded {
            Loaded::Cut(cut) => {
                self.keep_round(t_ms);
                vec![*cut]
            }
            Loaded::Frame(image) => {
                let round = self.state.stage.value;
                let (verdict, seen) = self.ingress.admit(&image, t_ms, round, |_| true);
                let mut cuts: Vec<Cut> = seen.iter().map(Seen::cut).collect();
                if self.video && verdict.scene == Scene::Unsure {
                    let board = |c: &Cut| c.region() == Region::Board;
                    cuts.extend(self.ingress.cut(&image, t_ms).into_iter().filter(board));
                }
                closed.extend(REGIONS.into_iter().filter(|r| !verdict.opens(*r)));
                cuts
            }
        };
        for region in &closed {
            self.state.out_of_sight(*region);
        }
        let mut reads = Vec::new();
        for (i, region) in REGIONS.into_iter().enumerate() {
            if let Some(cut) = cuts.iter().find(|c| c.region() == region) {
                reads.extend(self.read_cut(i, cut, t_ms));
            }
        }
        let file = path.file_name().unwrap_or_default().to_string_lossy();
        Moment {
            t_ms,
            file: file.into_owned(),
            closed,
            reads,
        }
    }

    /// Live, the stage lane says at every frame that the round is still on. A collected match keeps
    /// only a cut now and then, so what they say of the time between them stands in for it.
    fn keep_round(&mut self, t_ms: u64) {
        let Some(stage) = self.state.stage.value else {
            return;
        };
        if RoundKind::of(stage) == bench::round_at(&self.stages, t_ms)
            && let Some(lane) = self.state.lanes.get_mut(Region::Stage.name())
        {
            lane.seen_ms = t_ms;
        }
    }

    fn read_cut(&mut self, pipeline: usize, cut: &Cut, t_ms: u64) -> Option<Read> {
        self.pipelines[pipeline].see(&self.state);
        let started = std::time::Instant::now();
        let reading = self.pipelines[pipeline].read(cut);
        let ms = started.elapsed().as_secs_f32() * 1000.0;
        let mut new_match = None;
        match &reading {
            Reading::Players { players } => {
                new_match = self.watch.observe(players.as_deref(), t_ms);
                if new_match.is_some() {
                    self.pipelines.iter_mut().for_each(|p| p.new_match());
                }
            }
            Reading::Board { board: Some(b), .. } if self.video && b.covered => return None,
            _ => {}
        }
        let read = Read::new(reading, new_match, ms, cut);
        read.show(&mut self.state, t_ms, |r| Some(r.clone()));
        Some(read)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::Px;
    use crate::pipelines::board::Phase;
    use crate::sight::Sight;
    use crate::state::{BoardUnit, ShopSlot, Spot};

    #[test]
    fn a_saved_moment_comes_back_as_it_was_read() {
        let portrait = RgbImage::from_fn(PORTRAIT, PORTRAIT, |x, y| {
            image::Rgb([(x * 2) as u8, (y * 2) as u8, (x + y) as u8])
        });
        let unit = |spot: Spot, looked: bool| {
            let look = looked.then(|| Sight::shared().look_at(&portrait));
            BoardUnit {
                place: spot.place(),
                spot,
                star: Some(2),
                unit_id: look.as_ref().and_then(|l| l.champion()).map(str::to_owned),
                look,
                bar: Px::default(),
                body: Px::default(),
            }
        };
        let hidden = unit(Spot::Hex { row: 1, column: 6 }, false);
        let board = Reading::Board {
            board: Some(BoardRead {
                t_ms: 5,
                enemies: false,
                covered: false,
                dragging: false,
                in_hand: None,
                units: vec![hidden, unit(Spot::Bench(3), true)],
                instruments: None,
            }),
            phase: Phase::Planning,
            round: RoundKind::Unknown,
        };
        let shop = Reading::Shop {
            shop: Some(vec![ShopSlot {
                name: None,
                unread: true,
                changed: true,
            }]),
        };
        let read = |reading: &Reading| Read {
            reading: reading.clone(),
            new_match: None,
            ms: 0.0,
            portraits: Vec::new(),
            looked: Vec::new(),
            cards: Vec::new(),
        };
        let moment = Moment {
            t_ms: 5,
            file: "5.png".into(),
            closed: vec![Region::Level],
            reads: vec![
                Read {
                    cards: vec![(true, true)],
                    ..read(&shop)
                },
                Read {
                    portraits: vec![None, Some(portrait.clone())],
                    looked: vec![false, true],
                    ..read(&board)
                },
            ],
        };
        let (mut lines, mut pictures) = (Vec::new(), Vec::new());
        moment.save(&mut lines, &mut pictures).unwrap();
        moment.save(&mut lines, &mut pictures).unwrap();
        let back: Vec<Moment> = Moment::saved(&lines[..], &pictures[..])
            .collect::<Result<_, _>>()
            .unwrap();
        assert_eq!(back.len(), 2);
        for back in &back {
            assert_eq!(back.closed, moment.closed);
            assert_eq!(back.reads[0].reading, shop);
            assert_eq!(back.reads[1].reading, board);
            assert_eq!(back.reads[1].portraits, moment.reads[1].portraits);
        }
    }
}
