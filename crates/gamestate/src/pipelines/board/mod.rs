//! The player's own units on the board and bench: where each is, whether it's fielded or on the
//! bench, its star level, and which champion its picture says it is ([`crate::sight`]). That one
//! look is all a reading's `unit_id` says; the game state follows units from board to board and
//! names them by the shop too ([`crate::units`]).
//!
//! # How a unit is found
//!
//! By its health bar ([`bars`]): green for the player's own units. Each bar gives:
//! - the **star level**, from the colour of the emblem's tick at the bar's left end;
//! - the **spot**, the hex or bench slot under it ([`Spot`]): bench units stand in a row below
//!   the board's nearest hexes;
//! - the **body**, a box below and around the bar where the champion's model is drawn. The item
//!   icons under the bar fall inside it; nothing reads them yet.
//!
//! # Only the planning board
//!
//! Each cut's [`Phase`] is decided once ([`classify`]), from what the cut shows by itself
//! ([`Evidence`]) and the kind of round on ([`RoundKind`]), before the pipeline remembers
//! anything of it, the collector keeps it as a planning board or the game state takes it.
//! Anything but the planning board reads as `None`, so the last planning board stands:
//! - a dark frame: a loading or transition screen dims the arena, sometimes with bars still
//!   drawn at full brightness;
//! - no green bar at all (scouting another board, a carousel, an empty board). A thin green fill
//!   with no star emblem before it is scenery, not a bar;
//! - a fight: another player's (red) unit on the player's half, or one of the player's on the
//!   far half;
//! - fielded units off their hexes: survivors standing where the fight left them. One alone is in
//!   the player's hand while the hexes are outlined ([`grid`]). One that is no
//!   champion may stand taller than any does: the Tower's dummy grows with its health;
//! - a fielded unit that has lost health: a fight before anyone has crossed the middle, or its
//!   survivors still on their hexes;
//! - the bench's bars hidden: a planning board draws a bar over every benched unit and a fight
//!   hides them all, so champions on the bench with no bar over any mean a fight. Little legends
//!   and item anvils stand there too, and never have one;
//! - another player's units in a round fought against a player. A PvE round's monsters wait on
//!   the far half through planning, so red bars alone mean nothing: they mean a fight only when
//!   the round, as the stage lane last saw it, is a PvP one. Without a fresh round a board with
//!   red bars is neither read nor dropped ([`Phase::Unsure`]). Stage 1 is all PvE, so in a match's
//!   first minutes, until a round past stage 1 is read, the lane reading none means stage 1.
//!
//! A fight's survivors can also stand unhurt on their hexes once it's over. So once a fight is
//! seen, the board is read again only when at least as many units stand on it as before the
//! fight: the next round has begun and brought back the fallen ([`Phase::Held`] until then).
//! Fields can't change during a fight, so the next round's board starts just as the last one
//! ended.
//!
//! A tooltip over a planning board hides the units under it. The board is still read, and marked
//! ([`BoardRead::covered`]): the game state doesn't take units missing from one for gone.
//!
//! The player's own nameplate, which their little legend carries about, hides a unit's bar now and
//! then ([`plate`]). The unit is read as still there, but isn't looked at: only its bar is known.

pub mod bars;
mod bench;
pub mod grid;
pub mod instruments;
pub mod panel;
pub mod plate;

use buddy_planner::is_dummy;
use image::RgbaImage;
use serde::{Deserialize, Serialize};

use crate::cut::{Cut, Region};
use crate::layout::Px;
use crate::pipeline::Pipeline;
use crate::pixel::luma;
use crate::rules::LAST_ROUND;
use crate::sight::{Glances, Sight};
use crate::state::{BoardRead, BoardUnit, GameState, Place, Reading, RoundSeen, Spot, Stage};
use bars::{BarColor, BarFill, FillFinder};
use bench::Bench;

/// Where things stand, in reference units: y from the window's top, x from its centre. Fitted to
/// the bars of ~3,000 units on planning boards in four 3440×1440 Set 19 recordings.
mod geometry {
    use std::sync::OnceLock;

    /// Feet y of the player's hex rows, 0 nearest the middle of the board.
    pub const ROW_Y: [f32; 4] = [575.0, 680.0, 785.0, 902.0];
    pub const COLUMNS: usize = 7;
    /// x of the middle hex of the even rows (0 and 2); the odd rows sit half a hex to its right.
    pub const MIDDLE_X: f32 = -80.0;
    /// The hexes' pitch in the front row, and how much it grows with each row nearer the
    /// camera.
    pub const PITCH: f32 = 160.0;
    pub const PITCH_GROWTH: f32 = 5.5;

    /// x of hex `c` (0 to 6, left to right) of row `r`.
    pub fn hex_x(r: usize, c: usize) -> f32 {
        let half = if r % 2 == 1 { 0.5 } else { 0.0 };
        MIDDLE_X + (PITCH + PITCH_GROWTH * r as f32) * (c as f32 - 3.0 + half)
    }
    /// Feet y of the bench, as its units' bars put them.
    pub const BENCH_Y: f32 = 1080.0;
    /// The bench's slots, and the x of the first (leftmost) and the pitch between them, as
    /// benched units' bars put them in most arenas ([`super::bench`] knows the others).
    pub const BENCH_SLOTS: usize = 9;
    pub const BENCH_X0: f32 = -748.0;
    pub const BENCH_PITCH: f32 = 163.0;

    /// x of bench slot `k` (0 to 8, left to right).
    pub fn bench_x(k: usize) -> f32 {
        BENCH.get_or_init(|| BENCH_X0) + BENCH_PITCH * k as f32
    }
    /// [`BENCH_X0`], unless [`super::use_bench`] gave another.
    pub static BENCH: OnceLock<f32> = OnceLock::new();
    /// Where a benched unit's model stands around its slot's x: half its width, and its top and
    /// bottom (feet differ by up to 60 from arena to arena).
    pub const BENCH_BODY_HALF_W: f32 = 40.0;
    pub const BENCH_BODY_TOP: f32 = 985.0;
    pub const BENCH_BODY_BOTTOM: f32 = 1070.0;
    /// A slot whose mean edge strength (luma steps to the left and above, per pixel, at 1440
    /// tall) reaches this has a model on it: empty slots measure 0 to 5 on plain floor, models
    /// 5 to 15.
    pub const BUSY_EDGES: f32 = 8.0;
    /// How many busy slots with no bench bar in sight mean the bench's bars are hidden: one unit
    /// standing there without its bar is enough.
    pub const BENCH_HIDDEN_SLOTS: usize = 1;
    /// A slot with this share of its pixels in a panel's shade is under one, whose text would
    /// pass for a model.
    pub const SLOT_COVERED: f32 = 0.25;
    /// From the top of a health bar down to where its unit stands.
    pub const BAR_TO_FEET: f32 = 125.0;
    /// A bar whose feet are below this is a bench unit's. The nearest row's reach 945; the bench's
    /// mostly start at 1020, but at 960 for the tallest at three stars (Sona, Dr. Mundo).
    pub const BENCH_FROM: f32 = 953.0;
    /// Where the player's half meets the far half: halfway between the front row and the row
    /// beyond it.
    pub const MIDLINE: f32 = ROW_Y[0] - (ROW_Y[1] - ROW_Y[0]) / 2.0;
    /// How far past the middle another player's unit must be to count as having crossed it.
    pub const ENEMY_CROSSED_BY: f32 = 20.0;
    /// How far past it one of the player's units must be: further, as a tall model's bar rides
    /// up to ~85 above where a unit its size would carry it, and a front-row unit's feet seem to
    /// stand that much nearer the middle.
    pub const ALLY_CROSSED_BY: f32 = 80.0;
    /// How far a fielded unit's feet, as its bar puts them, may sit from its hex's centre and
    /// still stand on it: across (90% of units sit within 18), and up and down, where a tall
    /// model's bar puts its feet well above its hex and a short one's up to 70 below.
    pub const ON_HEX_X: f32 = 35.0;
    pub const ON_HEX_ABOVE: f32 = 110.0;
    pub const ON_HEX_BELOW: f32 = 75.0;
    /// The one unit that may stand taller is the Training Dummy that grows with its health (the
    /// Tower's): how far above its hex its bar may put its feet, and how near across it must be.
    pub const TALL_ABOVE: f32 = 230.0;
    pub const TALL_X: f32 = 40.0;
    /// How like a dummy it must look, as a cosine.
    pub const LIKE_A_DUMMY: f32 = 0.5;
    /// The sizes to look for it at, by the plain dummy's.
    pub const TALL_TIMES: [f32; 5] = [1.25, 1.5, 1.75, 2.0, 2.3];
    /// The body box around a bar's centre: half its width, and how far above the bar's top and
    /// below it it reaches.
    pub const BODY_HALF_W: f32 = 80.0;
    pub const BODY_ABOVE: f32 = 10.0;
    pub const BODY_BELOW: f32 = 165.0;
    /// The whole bar's width, emblem to frame end.
    pub const BAR_WIDTH: f32 = 116.0;
    /// From a fill's left end back to its emblem's left edge.
    pub const EMBLEM: f32 = 30.0;
    /// The least height of a green fill read without a star: the player's bars' fills are 5 or
    /// 6 tall, and a thinner one with no emblem before it is green scenery (a carousel's).
    pub const ALLY_FILL_MIN_H: f32 = 4.0;
    /// A frame darker than this on average is a loading or transition screen: they dim the arena
    /// to 20 or 30, where planning boards measure 70 and up.
    pub const DARK_LUMA: f32 = 45.0;
}

/// How long after a fight was last seen the board can be read again whatever stands on it: the
/// fallen are back sooner, unless units were sold during it or a drag passed for one.
const FIGHT_HOLD_MS: u64 = 10_000;

/// How long after the player's units are first seen in a match stage 1 may still be on: its
/// rounds take under four minutes. Past it, no round read means none known, so a stage lane that
/// can't read the round bar at all doesn't pass a match's fights off as stage 1's monsters.
pub const STAGE_1_MS: u64 = 360_000;

/// How far apart a board cut and the stage lane's newest cut may be captured for the round it
/// saw to count for the board: the lane takes every frame it isn't busy with, so it is never far
/// behind while it can read the round.
pub const ROUND_FRESH_MS: u64 = 5_000;

/// Whether the round on is fought against monsters or another player, as far as the board knows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RoundKind {
    /// Stage 1 and each stage's seventh round: monsters, which stand on the far half through
    /// planning.
    Pve,
    /// Every other round: another player's units come only with the fight.
    Pvp,
    /// No fresh round to go by.
    Unknown,
}

impl RoundKind {
    /// The kind of a round as read.
    pub fn of(stage: Stage) -> Self {
        if stage.stage <= 1 || stage.round == LAST_ROUND {
            Self::Pve
        } else {
            Self::Pvp
        }
    }

    /// The kind of round on at `t_ms`, by the round the stage lane last saw: unknown unless it
    /// saw it within [`ROUND_FRESH_MS`]. The lane reading none (the bar covered, or the match's
    /// opening before the bar shows) means stage 1 while it may still be on (`maybe_stage_1`),
    /// and nothing after.
    pub fn at(seen: Option<RoundSeen>, maybe_stage_1: bool, t_ms: u64) -> Self {
        match seen {
            Some(r) if r.t_ms.abs_diff(t_ms) <= ROUND_FRESH_MS => match r.stage {
                Some(stage) => Self::of(stage),
                None if maybe_stage_1 => Self::Pve,
                None => Self::Unknown,
            },
            _ => Self::Unknown,
        }
    }
}

/// Reads every board from here on with the first bench slot at `x0`, in reference units from the
/// window's centre: for a recording made before a patch moved the bench. Call it before anything is
/// read. Says whether it was in time.
pub fn use_bench(x0: f32) -> bool {
    geometry::BENCH.set(x0).is_ok()
}

/// What the board pipeline made of a cut.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    /// The planning board, read.
    Planning,
    /// The planning board by the cut alone, held back after a fight until the fallen are back.
    Held,
    /// Not the planning board, for this reason.
    Not(NotPlanning),
    /// The planning board only if the round is fought against monsters, and the round isn't
    /// known: neither read nor dropped.
    Unsure,
}

impl Phase {
    /// The phase as one word, for the dataset's sample of boards not read.
    pub fn name(&self) -> &'static str {
        match self {
            Phase::Planning => "planning",
            Phase::Held => "held",
            Phase::Unsure => "unsure",
            Phase::Not(why) => why.name(),
        }
    }
}

/// Why a cut doesn't show the planning board.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NotPlanning {
    /// A loading or transition screen.
    Dark,
    /// No unit of the player's in sight.
    NoUnits,
    /// A unit has crossed the middle.
    Fighting,
    /// A fielded unit stands off its hex.
    OffHex,
    /// A fielded unit has lost health: every unit is at full health while the player plans.
    Hurt,
    /// Units stand on the bench with no bar over any: a fight hides the bench's bars.
    BenchHidden,
    /// Another player's units in a round fought against a player: the fight has begun.
    PvpFight,
}

impl NotPlanning {
    pub fn name(&self) -> &'static str {
        match self {
            NotPlanning::Dark => "dark",
            NotPlanning::NoUnits => "no_units",
            NotPlanning::Fighting => "fighting",
            NotPlanning::OffHex => "off_hex",
            NotPlanning::Hurt => "hurt",
            NotPlanning::BenchHidden => "bench_hidden",
            NotPlanning::PvpFight => "pvp_fight",
        }
    }

    /// Whether it means a fight is on, which holds back the reads after it.
    fn is_fight(&self) -> bool {
        matches!(
            self,
            NotPlanning::Fighting
                | NotPlanning::Hurt
                | NotPlanning::BenchHidden
                | NotPlanning::PvpFight
        )
    }
}

/// What one cut shows by itself, before the round or anything remembered is weighed.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Evidence {
    /// The frame is dimmed: a loading or transition screen. Nothing else is looked at.
    pub dark: bool,
    /// Another player's unit is on the player's half, or one of the player's on the far half.
    pub crossed: bool,
    /// Another player's units (red bars) are in sight.
    pub enemies: bool,
    /// The player's units in sight, fielded and benched.
    pub ours: usize,
    /// A fielded unit stands off its hex.
    pub off_hex: bool,
    /// A fielded unit has lost health.
    pub hurt: bool,
    /// Benched units with their bars in sight.
    pub bench_bars: usize,
    /// Bench slots that look occupied by their pixels; counted only with no bench bar in sight.
    pub busy_bench: usize,
}

/// The phase a cut with this evidence shows in a round of this kind: the one place the board
/// pipeline decides whether it sees the planning board.
pub fn classify(e: &Evidence, round: RoundKind) -> Phase {
    use NotPlanning::*;
    let not = if e.dark {
        Some(Dark)
    } else if e.crossed {
        Some(Fighting)
    } else if e.ours == 0 {
        Some(NoUnits)
    } else if e.off_hex {
        Some(OffHex)
    } else if e.hurt {
        Some(Hurt)
    } else if e.bench_bars == 0 && e.busy_bench >= geometry::BENCH_HIDDEN_SLOTS {
        Some(BenchHidden)
    } else if e.enemies && round == RoundKind::Pvp {
        Some(PvpFight)
    } else {
        None
    };
    match not {
        Some(why) => Phase::Not(why),
        None if e.enemies && round == RoundKind::Unknown => Phase::Unsure,
        None => Phase::Planning,
    }
}

#[derive(Default)]
pub struct BoardPipeline {
    /// How many units stood on the board in the last board read.
    fielded: usize,
    /// The units of the last board read, not looked at, and the size of its frame.
    last: Vec<BoardUnit>,
    last_size: (u32, u32),
    /// When the fight that holds back reads was last seen, Unix ms.
    fight_ms: Option<u64>,
    /// The round as the stage lane last saw it, from the state before each read.
    round: Option<RoundSeen>,
    /// Whether a round past stage 1 has been read this match.
    stage_seen: bool,
    /// When the player's units were first seen this match, Unix ms.
    units_since: Option<u64>,
    finder: FillFinder,
    bench: Bench,
    glances: Glances,
}

impl BoardPipeline {
    /// The kind of round on at `t_ms`, as the state last showed it ([`RoundKind::at`]).
    pub fn round_at(&self, t_ms: u64) -> RoundKind {
        let young = self
            .units_since
            .is_none_or(|since| t_ms.saturating_sub(since) <= STAGE_1_MS);
        RoundKind::at(self.round, !self.stage_seen && young, t_ms)
    }

    /// The planning board in a cut, or `None`, and the phase it shows: as [`inspect`], but holding
    /// back what a fight leaves behind too (see the module docs). The phase is decided first, and
    /// only a planning board changes what the pipeline remembers.
    pub fn read_in(&mut self, cut: &Cut, round: RoundKind) -> (Option<BoardRead>, Phase) {
        let t_ms = cut.meta.t_ms;
        let mut observed = observe(cut, &mut self.finder, &self.bench);
        if observed.evidence.ours > 0 {
            self.units_since.get_or_insert(t_ms);
        }
        let phase = classify(&observed.evidence, round);
        match phase {
            Phase::Planning => {}
            Phase::Not(why) if why.is_fight() => {
                self.fight_ms = Some(t_ms);
                return (None, phase);
            }
            _ => return (None, phase),
        }
        if self.bench.seen(std::mem::take(&mut observed.benched), t_ms) {
            // The last board's slots were told by the bench's old place.
            self.last.clear();
            observed = observe(cut, &mut self.finder, &self.bench);
        }
        let hidden = self.under_a_plate(cut, &observed.units);
        let fielded = observed
            .units
            .iter()
            .chain(&hidden)
            .filter(|u| u.place == Place::Board)
            .count();
        if let Some(fight_ms) = self.fight_ms {
            let back = fielded >= self.fielded;
            if !back && t_ms.saturating_sub(fight_ms) < FIGHT_HOLD_MS {
                return (None, Phase::Held);
            }
            self.fight_ms = None;
        }
        // Units under a panel are still there to come back after the fight, and so are units all
        // gone at once: they leave for a fight a moment before it shows.
        if fielded > self.fielded || (!observed.covered && fielded > 0) {
            self.fielded = fielded;
        }
        self.last.clone_from(&observed.units);
        self.last.extend_from_slice(&hidden);
        self.last_size = (cut.meta.frame_width, cut.meta.frame_height);
        let mut board = observed.board(cut, &mut self.glances);
        board.units.extend(hidden);
        in_order(&mut board.units);
        (Some(board), phase)
    }

    /// The units of the last board that aren't among these because the player's nameplate lies over
    /// their bars: they stand where they did. Not when one like them has come elsewhere, as it may
    /// be the one, moved or starred up.
    fn under_a_plate(&self, cut: &Cut, units: &[BoardUnit]) -> Vec<BoardUnit> {
        // In a window of another size their bars were elsewhere.
        if self.last_size != (cut.meta.frame_width, cut.meta.frame_height) {
            return Vec::new();
        }
        let _span = buddy_perf::span("board.plate");
        let came: Vec<&BoardUnit> = units
            .iter()
            .filter(|u| {
                let is_it = |l: &BoardUnit| l.spot == u.spot && l.star == u.star;
                !self.last.iter().any(is_it)
            })
            .collect();
        let gone = self.last.iter().filter(|l| {
            let is_it = |u: &&BoardUnit| u.star == l.star || u.star == l.star.map(|s| s + 1);
            !units.iter().any(|u| u.spot == l.spot) && !came.iter().any(is_it)
        });
        let s = cut.screen().scale;
        let hidden = gone.filter(|l| {
            let bar = Px {
                x: l.bar.x.saturating_sub(cut.meta.x),
                y: l.bar.y.saturating_sub(cut.meta.y),
                ..l.bar
            };
            plate::covers(&cut.image, bar, s)
        });
        hidden.cloned().collect()
    }
}

impl Pipeline for BoardPipeline {
    fn region(&self) -> Region {
        Region::Board
    }

    fn see(&mut self, state: &GameState) {
        self.round = state.round_seen();
        if self
            .round
            .is_some_and(|r| r.stage.is_some_and(|s| s.stage > 1))
        {
            self.stage_seen = true;
        }
    }

    fn read(&mut self, cut: &Cut) -> Reading {
        let round = self.round_at(cut.meta.t_ms);
        let (board, phase) = self.read_in(cut, round);
        Reading::Board {
            board,
            phase,
            round,
        }
    }

    fn reset(&mut self) {
        *self = Self::default();
    }
}

/// A bar seen in a cut, placed in the frame.
struct Seen {
    fill: BarFill,
    /// Where its unit stands, reference units: x from the window's centre, y from its top.
    feet: (f32, f32),
}

/// What a fill says about where its unit stands, in reference units.
fn seen(cut: &Cut, fill: BarFill, s: f32) -> Seen {
    let cx = cut.meta.frame_width as f32 / 2.0;
    let x = (cut.meta.x as f32 + (fill.x0 + fill.x1) as f32 / 2.0 - cx) / s;
    let y = (cut.meta.y + fill.y0) as f32 / s + geometry::BAR_TO_FEET;
    Seen { fill, feet: (x, y) }
}

/// What a cut shows: the evidence its phase is decided on, and the player's units in it.
struct Observed {
    evidence: Evidence,
    covered: bool,
    dragging: bool,
    in_hand: Option<usize>,
    /// Board first, then bench; each top to bottom, left to right.
    units: Vec<BoardUnit>,
    /// Where the benched ones' bars are across, reference units.
    benched: Vec<f32>,
    /// The bar of the one unit taller than any champion, and how many times its usual size it is.
    tall: Option<(Px, f32)>,
}

impl Observed {
    /// The board read, once the cut is known to show one: only now is each unit looked at.
    fn board(mut self, cut: &Cut, glances: &mut Glances) -> BoardRead {
        let _span = buddy_perf::span("board.sight");
        for unit in &mut self.units {
            let tall = self.tall.filter(|(bar, _)| *bar == unit.bar);
            let look = glances.look(cut, unit.bar, tall.map_or(1.0, |(_, t)| t));
            unit.unit_id = look.champion().map(str::to_owned);
            unit.look = Some(look);
        }
        glances.end_board();
        BoardRead {
            t_ms: cut.meta.t_ms,
            enemies: self.evidence.enemies,
            covered: self.covered,
            dragging: self.dragging,
            in_hand: self.in_hand,
            units: self.units,
            instruments: instruments::find(cut),
        }
    }
}

/// The player's own units' bars, by their place among all.
fn ours(all: &[Seen]) -> impl Iterator<Item = (usize, &Seen)> {
    let all = all.iter().enumerate();
    all.filter(|(_, b)| b.fill.color == BarColor::Ally)
}

/// Looks a cut over: every bar in it placed, and what the frame says by itself.
fn observe(cut: &Cut, finder: &mut FillFinder, bench: &Bench) -> Observed {
    let s = cut.screen().scale;
    if mean_luma(&cut.image) < geometry::DARK_LUMA {
        return Observed {
            evidence: Evidence {
                dark: true,
                ..Evidence::default()
            },
            covered: false,
            dragging: false,
            in_hand: None,
            units: Vec::new(),
            benched: Vec::new(),
            tall: None,
        };
    }
    let fills = {
        let _span = buddy_perf::span("board.bars");
        finder.find(&cut.image, s)
    };
    let all: Vec<Seen> = fills
        .into_iter()
        .filter(|f| plausible(&cut.image, f, s))
        .map(|f| seen(cut, f, s))
        .collect();
    let tall = ours(&all).find_map(|(i, b)| {
        let under = under_a_tall_one(b.feet).filter(|_| !spot(b.feet, bench).1)?;
        let bar = bar_box(cut, &b.fill, s);
        Some((i, under, bar, dummy_of(cut, bar)?))
    });
    let dragging = grid::is_drawn(cut);
    let on_its_hex = |(i, b): &(usize, &Seen)| {
        let tall = tall.is_some_and(|(at, ..)| at == *i);
        tall || spot(b.feet, bench).1
    };
    let mut strays = ours(&all).filter(|b| !on_its_hex(b)).map(|(i, _)| i);
    let stray = match (strays.next(), strays.next()) {
        (Some(i), None) if dragging => Some(i),
        _ => None,
    };
    let mut e = Evidence {
        crossed: crossed(&all, [tall.map(|(i, ..)| i), stray]),
        enemies: all.iter().any(|b| b.fill.color == BarColor::Enemy),
        ..Evidence::default()
    };
    let mut units: Vec<BoardUnit> = Vec::new();
    let mut benched = Vec::new();
    for (i, b) in ours(&all) {
        let (mut spot, mut on) = spot(b.feet, bench);
        if let Some((_, under, ..)) = tall.filter(|(at, ..)| *at == i) {
            (spot, on) = (under, true);
        }
        let bar = bar_box(cut, &b.fill, s);
        let place = spot.place();
        match place {
            Place::Board => {
                e.off_hex |= !on && stray != Some(i);
                e.hurt |= bars::is_hurt(&cut.image, &b.fill, s);
            }
            Place::Bench => {
                e.bench_bars += 1;
                benched.push(b.feet.0);
            }
        }
        units.push(BoardUnit {
            place,
            spot,
            star: bars::read_star(&cut.image, &b.fill, s),
            unit_id: None,
            look: None,
            body: body_box(cut, bar, s),
            bar,
        });
    }
    e.ours = units.len();
    if e.bench_bars == 0 && e.ours > 0 {
        e.busy_bench = busy_bench_slots(cut, s, bench);
    }
    in_order(&mut units);
    Observed {
        evidence: e,
        covered: !units.is_empty() && {
            let _span = buddy_perf::span("board.covers");
            panel::covers(&cut.image, s)
        },
        dragging,
        in_hand: dragging.then(|| held_over(cut, &units)).flatten(),
        units,
        benched,
        tall: tall.map(|(.., bar, times)| (bar, times)),
    }
}

/// The one of a cut's units that's surely held over another on the same spot.
fn held_over(cut: &Cut, units: &[BoardUnit]) -> Option<usize> {
    let mut pairs = units.iter().enumerate().flat_map(|(i, upper)| {
        let lower = units.iter().filter(|l| l.spot == upper.spot);
        let lower = lower.filter(|l| l.bar.y > upper.bar.y);
        lower.map(move |lower| (i, upper.bar, lower.bar))
    });
    let (i, upper, lower) = pairs.next()?;
    grid::is_upper(cut, upper, lower).then_some(i)
}

/// Board first, then bench; each top to bottom, left to right.
fn in_order(units: &mut [BoardUnit]) {
    units.sort_by_key(|u| (u.place, u.bar.y / 8, u.bar.x));
}

/// The planning board in a cut, or the phase it shows instead, in a round of this kind: one cut
/// alone, nothing remembered from the cuts before it.
pub fn inspect(cut: &Cut, round: RoundKind) -> Result<BoardRead, Phase> {
    let observed = observe(cut, &mut FillFinder::default(), &Bench::default());
    match classify(&observed.evidence, round) {
        Phase::Planning => Ok(observed.board(cut, &mut Glances::default())),
        phase => Err(phase),
    }
}

/// The player's units in a cut, whatever else it shows: for taking pictures of units, where the reader
/// itself would leave the board alone.
pub fn units_in(cut: &Cut) -> Vec<BoardUnit> {
    let observed = observe(cut, &mut FillFinder::default(), &Bench::default());
    observed.board(cut, &mut Glances::default()).units
}

/// Whether a fill can be a unit's bar: another player's always (the bar finder checks them
/// harder), the player's own when a star emblem stands before it, or when it's as thick as theirs
/// and as vivid. Bright green floor behind something dark looks like a bar, but is paler.
fn plausible(img: &RgbaImage, f: &BarFill, s: f32) -> bool {
    f.color == BarColor::Enemy
        || (f.height() as f32 >= geometry::ALLY_FILL_MIN_H * s && !bars::is_pale(img, f))
        || bars::read_star(img, f, s).is_some()
}

/// A unit has crossed the middle: another player's on the player's half, or one of the
/// player's on the far half, while another player's units are in sight. Not the one unit taller than
/// any champion, which never leaves its hex, nor the one in the player's hand (`but`, their places
/// among them).
fn crossed(all: &[Seen], but: [Option<usize>; 2]) -> bool {
    use geometry::{ALLY_CROSSED_BY, ENEMY_CROSSED_BY, MIDLINE};
    let enemies = all.iter().any(|b| b.fill.color == BarColor::Enemy);
    enemies
        && all.iter().enumerate().any(|(i, b)| match b.fill.color {
            BarColor::Enemy => b.feet.1 > MIDLINE + ENEMY_CROSSED_BY,
            BarColor::Ally => !but.contains(&Some(i)) && b.feet.1 < MIDLINE - ALLY_CROSSED_BY,
        })
}

/// How many bench slots hold a champion by their pixels, counted no further than
/// [`geometry::BENCH_HIDDEN_SLOTS`]: a model is busy with edges where an empty slot's floor is plain
/// ([`geometry::BUSY_EDGES`]), and sight knows a champion's from a little legend's or an item
/// anvil's, which have no bar at any time. Slots under a panel say nothing.
fn busy_bench_slots(cut: &Cut, s: f32, bench: &Bench) -> usize {
    use geometry::*;
    let sight = Sight::shared();
    let cx = cut.meta.frame_width as f32 / 2.0;
    let px = |x: f32| (x * s + cx - cut.meta.x as f32).max(0.0) as u32;
    let py = |y: f32| (y * s - cut.meta.y as f32).max(0.0) as u32;
    (0..BENCH_SLOTS)
        .filter(|&k| {
            let x = bench.x(k);
            let (x0, x1) = (px(x - BENCH_BODY_HALF_W), px(x + BENCH_BODY_HALF_W));
            let (y0, y1) = (py(BENCH_BODY_TOP), py(BENCH_BODY_BOTTOM));
            // Edges grow denser per pixel as the frame shrinks.
            edge_strength(&cut.image, x0, y0, x1, y1) * s >= BUSY_EDGES
                && panel::share((&cut.image).into(), x0, y0, x1, y1) < SLOT_COVERED
                && sight.shows_a_champion(&sight.look(cut, bench_bar(x, cut, s)))
        })
        .take(BENCH_HIDDEN_SLOTS)
        .count()
}

/// Where the bar of a unit on the bench slot at `x` would be, in frame pixels.
fn bench_bar(x: f32, cut: &Cut, s: f32) -> Px {
    use geometry::*;
    let left = x - BAR_WIDTH / 2.0;
    Px {
        x: (cut.meta.frame_width as f32 / 2.0 + left * s) as u32,
        y: ((BENCH_Y - BAR_TO_FEET) * s) as u32,
        w: (BAR_WIDTH * s) as u32,
        h: (9.0 * s) as u32,
    }
}

/// Mean luma step to the left and above, per pixel, over a box of the image (clipped to it).
fn edge_strength(img: &RgbaImage, x0: u32, y0: u32, x1: u32, y1: u32) -> f32 {
    let at = |x: u32, y: u32| luma(img.get_pixel(x, y));
    let (x1, y1) = (x1.min(img.width()), y1.min(img.height()));
    let (mut sum, mut n) = (0.0f32, 0u32);
    for y in y0.max(1)..y1 {
        for x in x0.max(1)..x1 {
            let l = at(x, y);
            sum += (l - at(x - 1, y)).abs() + (l - at(x, y - 1)).abs();
            n += 1;
        }
    }
    if n == 0 { 0.0 } else { sum / n as f32 }
}

/// The spot nearest where a unit stands, and whether it stands on it (a benched one always does).
/// Neighbouring rows' hexes sit half a hex apart sideways, so how far across a unit is off tells
/// its row where a tall or short model's bar would not.
fn spot((x, y): (f32, f32), bench: &Bench) -> (Spot, bool) {
    use geometry::*;
    let near = |n: usize, d: &dyn Fn(usize) -> f32| {
        (0..n)
            .min_by(|&a, &b| d(a).total_cmp(&d(b)))
            .unwrap_or_default()
    };
    if y >= BENCH_FROM {
        return (Spot::Bench(bench.slot(x)), true);
    }
    // Rows a unit's feet could be in come first, then the hex nearest across.
    let off = |i: usize| {
        let (r, c) = (i / COLUMNS, i % COLUMNS);
        let dy = y - ROW_Y[r];
        let above_or_below = (-ON_HEX_ABOVE - dy).max(dy - ON_HEX_BELOW).max(0.0);
        (above_or_below, (x - hex_x(r, c)).abs())
    };
    let hex = near(ROW_Y.len() * COLUMNS, &|i| {
        let (rows, across) = off(i);
        rows * 10.0 + across
    });
    let (rows, across) = off(hex);
    let at = Spot::Hex {
        row: (hex / COLUMNS) as u8,
        column: (hex % COLUMNS) as u8,
    };
    (at, rows == 0.0 && across <= ON_HEX_X)
}

/// The hex a unit stands on that is too tall for [`spot`] to find it: the nearest row whose hex is
/// right under it. In the back rows that may be the row two before its own, whose hexes are in line
/// with it: no matter, as a dummy's hex says nothing to anyone.
fn under_a_tall_one((x, y): (f32, f32)) -> Option<Spot> {
    use geometry::*;
    let hexes = (0..ROW_Y.len()).flat_map(|r| (0..COLUMNS).map(move |c| (r, c)));
    let under = |&(r, c): &(usize, usize)| {
        let above = ROW_Y[r] - y;
        (ON_HEX_ABOVE..=TALL_ABOVE).contains(&above) && (x - hex_x(r, c)).abs() <= TALL_X
    };
    let (r, c) = hexes.into_iter().find(under)?;
    Some(Spot::Hex {
        row: r as u8,
        column: c as u8,
    })
}

/// How many times its usual size the dummy under a bar is, if one is there.
fn dummy_of(cut: &Cut, bar: Px) -> Option<f32> {
    let sight = Sight::shared();
    let like = |times: f32| {
        let look = sight.look_wider(cut, bar, times);
        let near: Vec<f32> = look.near.iter().map(|n| f32::from(*n) / 127.0).collect();
        let nearest = sight
            .champions(&near)
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .filter(|(id, near)| is_dummy(id) && *near >= geometry::LIKE_A_DUMMY);
        Some((nearest?.1, times))
    };
    let looks = geometry::TALL_TIMES.into_iter().filter_map(like);
    looks
        .max_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, times)| times)
}

/// The whole bar, emblem to frame end, in frame pixels.
fn bar_box(cut: &Cut, fill: &BarFill, s: f32) -> Px {
    let left = (fill.x0 as f32 - geometry::EMBLEM * s).max(0.0) as u32;
    let right = bars::frame_right(&cut.image, fill, s);
    let top = fill.y0.saturating_sub((2.0 * s) as u32);
    Px {
        x: cut.meta.x + left,
        y: cut.meta.y + top,
        w: right.saturating_sub(left) + 1,
        h: fill.height() + (4.0 * s) as u32,
    }
}

/// Where the unit's model is drawn, around and below its bar, in frame pixels, clipped to the
/// cut.
fn body_box(cut: &Cut, bar: Px, s: f32) -> Px {
    use geometry::{BODY_ABOVE, BODY_BELOW, BODY_HALF_W};
    let cx = bar.x as f32 + bar.w as f32 / 2.0;
    let (x0, x1) = (cx - BODY_HALF_W * s, cx + BODY_HALF_W * s);
    let (y0, y1) = (bar.y as f32 - BODY_ABOVE * s, bar.y as f32 + BODY_BELOW * s);
    let (cx0, cy0) = (cut.meta.x as f32, cut.meta.y as f32);
    let (cx1, cy1) = (
        cx0 + cut.image.width() as f32,
        cy0 + cut.image.height() as f32,
    );
    let (x0, y0) = (x0.clamp(cx0, cx1), y0.clamp(cy0, cy1));
    let (x1, y1) = (x1.clamp(cx0, cx1), y1.clamp(cy0, cy1));
    Px {
        x: x0 as u32,
        y: y0 as u32,
        w: (x1 - x0) as u32,
        h: (y1 - y0) as u32,
    }
}

/// Mean luminance over a sparse grid of the image.
fn mean_luma(img: &RgbaImage) -> f32 {
    let (w, h) = img.dimensions();
    let (mut sum, mut n) = (0.0f32, 0.0f32);
    for y in (0..h).step_by(16) {
        for x in (0..w).step_by(16) {
            sum += luma(img.get_pixel(x, y));
            n += 1.0;
        }
    }
    if n == 0.0 { 0.0 } else { sum / n }
}

#[cfg(test)]
mod tests {
    use super::bars::paint;
    use super::*;
    use crate::cut::CutMeta;
    use crate::layout::Screen;
    use crate::state::Field;

    /// A 3440×1440 frame's board cut with the player's units standing at these hexes (row,
    /// column) and on these bench slots, each `(spot, star, full)`.
    fn board(fielded: &[((usize, usize), u8, bool)], benched: &[(usize, u8)]) -> Cut {
        let px = Region::Board.px(&Screen::new(3440, 1440));
        let image = RgbaImage::from_pixel(px.w, px.h, paint::FLOOR);
        let mut cut = Cut {
            image,
            meta: CutMeta {
                region: Region::Board,
                t_ms: 0,
                frame_width: 3440,
                frame_height: 1440,
                hud_dx: 0.0,
                x: px.x,
                y: px.y,
            },
        };
        for &((r, c), star, full) in fielded {
            put(
                &mut cut,
                geometry::hex_x(r, c),
                geometry::ROW_Y[r],
                star,
                full,
                true,
            );
        }
        for &(slot, star) in benched {
            put(
                &mut cut,
                geometry::bench_x(slot),
                geometry::BENCH_Y,
                star,
                true,
                true,
            );
        }
        cut
    }

    /// Paints a bar whose unit stands at `x`, `feet` (reference units).
    fn put(cut: &mut Cut, x: f32, feet: f32, star: u8, full: bool, ally: bool) {
        let cx = (1720.0 + x) as u32 - cut.meta.x;
        let top = (feet - geometry::BAR_TO_FEET) as u32 - cut.meta.y;
        let fill = if full { 82 } else { 30 };
        paint::bar(&mut cut.image, cx - 41, top, star, fill, ally);
    }

    /// Another player's unit (a PvE round's monster) waiting on the far half.
    fn with_monster(mut cut: Cut) -> Cut {
        put(&mut cut, -214.0, 470.0, 1, true, false);
        cut
    }

    /// Puts what a picture in `sight` (`buddy_cases`) shows below its bar on bench slot `k`, with no bar.
    fn model_on_bench(cut: &mut Cut, k: usize, sight: &std::path::Path, who: &str) {
        let bar = bench_bar(geometry::bench_x(k), cut, 1.0);
        model_under(cut, bar, sight, who, 1.0);
    }

    /// Puts what a picture in `sight` shows below its bar under this one, this many times its size.
    fn model_under(cut: &mut Cut, bar: Px, sight: &std::path::Path, who: &str, times: f32) {
        let model = image::open(sight.join(format!("{who}.png")))
            .unwrap()
            .to_rgba8();
        // As `sight::portrait` cuts one: two pixels a cell, the first 26 above the bar's top.
        let size = |v: u32| (v as f32 * times) as u32;
        let x = bar.x + bar.w / 2 - size(model.width()) - cut.meta.x;
        let y = bar.y - size(26) - cut.meta.y;
        // From under its own bar, which would read as another unit's.
        let below = size(26 + 12);
        let side = size(208);
        for (dx, dy) in (0..side).flat_map(|x| (below..side).map(move |y| (x, y))) {
            if y + dy < cut.image.height() {
                let of = |v: u32| ((v as f32 / times) as u32 / 2).min(103);
                let pixel = *model.get_pixel(of(dx), of(dy));
                cut.image.put_pixel(x + dx, y + dy, pixel);
            }
        }
    }

    /// Paints a busy pattern on bench slot `k`.
    fn noise_on_bench(cut: &mut Cut, k: usize) {
        let x = (1720.0 + geometry::bench_x(k)) as u32 - cut.meta.x;
        let y = geometry::BENCH_BODY_TOP as u32 - cut.meta.y;
        for (dx, dy) in (0..70).flat_map(|dx| (0..80).map(move |dy| (dx, dy))) {
            let v = if (dx / 2 + dy / 2) % 2 == 0 { 30 } else { 200 };
            let pixel = image::Rgba([v, v / 2, v / 3, 255]);
            cut.image.put_pixel(x - 35 + dx, y + dy, pixel);
        }
    }

    fn at(mut cut: Cut, t_ms: u64) -> Cut {
        cut.meta.t_ms = t_ms;
        cut
    }

    fn round(stage: Option<(u8, u8)>, t_ms: u64) -> Option<RoundSeen> {
        Some(RoundSeen {
            stage: stage.map(|(stage, round)| Stage { stage, round }),
            t_ms,
        })
    }

    /// [`super::spot`], in an arena with its bench in the usual place.
    fn spot(feet: (f32, f32)) -> (Spot, bool) {
        super::spot(feet, &Bench::default())
    }

    #[test]
    fn every_hex_is_its_own_spot_and_the_floor_around_the_board_is_none() {
        for r in 0..4 {
            for c in 0..geometry::COLUMNS {
                let hex = Spot::Hex {
                    row: r as u8,
                    column: c as u8,
                };
                // However tall or short its model.
                // Below 953 the bench begins.
                for dy in [-100.0, 0.0, if r == 3 { 45.0 } else { 70.0 }] {
                    let feet = (geometry::hex_x(r, c) + 15.0, geometry::ROW_Y[r] + dy);
                    assert_eq!(spot(feet), (hex, true), "{dy}");
                }
            }
            assert!(!spot((-750.0, geometry::ROW_Y[r])).1, "left of row {r}");
            assert!(!spot((650.0, geometry::ROW_Y[r])).1, "right of row {r}");
        }
        // Between two hexes of the middle row, too far from the rows above and below.
        let between = (geometry::hex_x(1, 3) + 40.0, geometry::ROW_Y[1]);
        assert!(!spot(between).1);
        // Across the middle, where the other player's units stand.
        assert!(!spot((geometry::hex_x(0, 3), geometry::MIDLINE - 120.0)).1);
        for k in 0..geometry::BENCH_SLOTS {
            let feet = (geometry::bench_x(k) - 20.0, geometry::BENCH_Y);
            assert_eq!(spot(feet), (Spot::Bench(k as u8), true));
        }
    }

    #[test]
    fn one_unit_may_stand_taller_than_any_champion() {
        let Some(sight) = buddy_cases::dir("sight") else {
            return;
        };
        let with_tall = |feet: &[f32], who: &str| {
            let mut cut = board(&[((0, 5), 1, true)], &[]);
            for (c, above) in feet.iter().enumerate() {
                let x = geometry::hex_x(1, c + 1);
                let feet = geometry::ROW_Y[1] - above;
                let bar = Px {
                    x: (1720.0 + x - 71.0) as u32,
                    y: (feet - geometry::BAR_TO_FEET) as u32 - 2,
                    w: geometry::BAR_WIDTH as u32,
                    h: 9,
                };
                model_under(&mut cut, bar, &sight, who, (1.0 + above / 200.0).max(1.0));
                put(&mut cut, x, feet, 1, true, true);
            }
            // The monsters of a PvE round wait on the far half.
            let b = inspect(&with_monster(cut), RoundKind::Pve)?;
            assert_eq!(b.units.len(), feet.len() + 1);
            let tall = b.units.iter().map(|u| u.spot.to_string());
            Ok::<_, Phase>(tall.filter(|s| s != "A6").collect::<Vec<_>>().join(" "))
        };
        let dummy = |feet: &[f32]| with_tall(feet, "DA_TrainingDummy");
        assert_eq!(dummy(&[60.0]).as_deref(), Ok("B2"));
        assert_eq!(dummy(&[160.0]).as_deref(), Ok("B2"));
        assert_eq!(dummy(&[225.0]).as_deref(), Ok("B2"));
        // A champion there is a survivor, standing where the fight left it, and so is one of two.
        assert!(with_tall(&[120.0], "DA_Taric19").is_err());
        assert!(dummy(&[160.0, 150.0]).is_err());
    }

    #[test]
    fn a_planning_board_reads_its_units_places_and_stars() {
        let cut = board(
            &[((0, 3), 2, true), ((1, 0), 1, true), ((3, 6), 3, true)],
            &[(0, 1), (8, 2)],
        );
        let b = inspect(&cut, RoundKind::Unknown).expect("a planning board");
        let got: Vec<(String, Option<u8>)> = (b.units.iter())
            .map(|u| (u.spot.to_string(), u.star))
            .collect();
        assert_eq!(
            got,
            [
                ("A4", Some(2)),
                ("B1", Some(1)),
                ("D7", Some(3)),
                ("bench1", Some(1)),
                ("bench9", Some(2)),
            ]
            .map(|(spot, star)| (spot.to_string(), star))
        );
        assert!(!b.enemies);
        for u in &b.units {
            assert!(u.body.y >= u.bar.y.saturating_sub(10) && u.body.h > u.bar.h);
        }
    }

    #[test]
    fn a_unit_in_the_hand_is_no_survivor_of_a_fight() {
        // Between the hexes on the way up, then beyond the middle.
        for feet in [geometry::ROW_Y[1], geometry::MIDLINE - 120.0] {
            let mut cut = with_monster(board(&[((0, 5), 1, true)], &[(0, 1)]));
            let x = geometry::hex_x(1, 3) + 40.0;
            put(&mut cut, x, feet, 1, true, true);
            assert!(inspect(&cut, RoundKind::Pve).is_err());
            grid::paint::hexes(&mut cut);
            let read = inspect(&cut, RoundKind::Pve).expect("a planning board");
            assert!(read.dragging);
            assert_eq!((read.units.len(), read.in_hand), (3, None));
            // There's one hand.
            put(&mut cut, geometry::hex_x(1, 1) + 40.0, feet, 1, true, true);
            assert!(inspect(&cut, RoundKind::Pve).is_err());
        }
        let still = inspect(&board(&[((0, 5), 1, true)], &[]), RoundKind::Pve);
        assert!(!still.expect("a planning board").dragging);
    }

    #[test]
    fn the_outline_tells_which_of_two_is_in_the_hand() {
        let upper = |begins: f32| {
            let mut cut = board(&[((2, 2), 1, true)], &[]);
            let (x, feet) = (geometry::hex_x(2, 2) + 20.0, geometry::ROW_Y[2] - 40.0);
            put(&mut cut, x, feet, 1, true, true);
            grid::paint::hexes(&mut cut);
            let outlined = Px {
                x: (1720.0 + x - 40.0) as u32,
                y: (feet - geometry::BAR_TO_FEET + begins) as u32,
                w: 80,
                h: 110,
            };
            grid::paint::outline(&mut cut, outlined);
            let read = inspect(&cut, RoundKind::Unknown).expect("a planning board");
            let in_hand = read.in_hand.map(|u| read.units[u].bar.y);
            let highest = read.units.iter().map(|u| u.bar.y).min();
            assert_eq!(read.units.len(), 2);
            assert!(in_hand.is_none() || in_hand == highest);
            in_hand.is_some()
        };
        assert!(upper(20.0));
        assert!(!upper(60.0), "it may be the lower one's");
    }

    #[test]
    fn nothing_on_the_board_or_a_hurt_unit_is_no_planning_board() {
        let not = |why| Err(Phase::Not(why));
        let empty = inspect(&board(&[], &[]), RoundKind::Pvp).map(|_| ());
        assert_eq!(empty, not(NotPlanning::NoUnits));
        let hurt = board(&[((0, 3), 2, true), ((1, 2), 1, false)], &[]);
        assert_eq!(
            inspect(&hurt, RoundKind::Pvp).map(|_| ()),
            not(NotPlanning::Hurt)
        );
    }

    #[test]
    fn a_dimmed_frame_is_dark_though_its_bars_shine() {
        let mut cut = board(&[], &[(1, 1), (2, 1), (3, 1)]);
        for p in cut.image.pixels_mut() {
            if p.0 == paint::FLOOR.0 {
                p.0 = [25, 22, 30, 255];
            }
        }
        assert_eq!(
            inspect(&cut, RoundKind::Pvp).map(|_| ()),
            Err(Phase::Not(NotPlanning::Dark))
        );
    }

    #[test]
    fn a_thin_green_fill_with_no_emblem_is_scenery() {
        let mut cut = board(&[], &[]);
        // A carousel's green: 3 tall, nothing bright before it, the dark frame above.
        let (x, y) = (800, 300);
        paint::rect(
            &mut cut.image,
            x - 4,
            y - 3,
            x + 30,
            y - 1,
            image::Rgba([18, 24, 40, 255]),
        );
        paint::rect(
            &mut cut.image,
            x,
            y,
            x + 24,
            y + 2,
            image::Rgba([40, 205, 45, 255]),
        );
        assert_eq!(
            inspect(&cut, RoundKind::Pvp).map(|_| ()),
            Err(Phase::Not(NotPlanning::NoUnits))
        );
    }

    #[test]
    fn models_on_the_bench_with_no_bar_over_them_mean_a_fight() {
        let Some(sight) = buddy_cases::dir("sight") else {
            return;
        };
        let mut cut = board(&[((0, 3), 2, true), ((1, 0), 1, true)], &[]);
        assert!(inspect(&cut, RoundKind::Pvp).is_ok(), "an empty bench");
        // A little legend sits there, or an item anvil.
        let mut other = cut.clone();
        noise_on_bench(&mut other, 4);
        assert!(inspect(&other, RoundKind::Pvp).is_ok(), "no champion");
        model_on_bench(&mut cut, 4, &sight, "DA_Leona19");
        assert_eq!(
            inspect(&cut, RoundKind::Pvp).map(|_| ()),
            Err(Phase::Not(NotPlanning::BenchHidden))
        );
        // A panel over the slot: whatever it covers says nothing.
        let mut panel = cut.clone();
        let x = (1720.0 + geometry::bench_x(4)) as u32 - cut.meta.x;
        let y = geometry::BENCH_BODY_TOP as u32 - cut.meta.y;
        for (dx, dy) in (0..80).flat_map(|dx| (0..60).map(move |dy| (dx, dy))) {
            panel
                .image
                .put_pixel(x - 40 + dx, y + dy, image::Rgba([8, 18, 22, 255]));
        }
        assert!(inspect(&panel, RoundKind::Pvp).is_ok(), "under a panel");
        // The same model with a bar over it: the bench is shown, so planning.
        put(
            &mut cut,
            geometry::bench_x(4),
            geometry::BENCH_Y,
            1,
            true,
            true,
        );
        assert!(inspect(&cut, RoundKind::Pvp).is_ok());
    }

    #[test]
    fn the_phase_is_decided_from_the_evidence_and_the_round() {
        use NotPlanning::*;
        let planning = Evidence {
            ours: 5,
            bench_bars: 2,
            ..Evidence::default()
        };
        let with = |f: fn(&mut Evidence)| {
            let mut e = planning;
            f(&mut e);
            e
        };
        let every = [RoundKind::Pve, RoundKind::Pvp, RoundKind::Unknown];
        for round in every {
            assert_eq!(classify(&planning, round), Phase::Planning, "{round:?}");
            let cases: [(Evidence, NotPlanning); 6] = [
                (with(|e| e.dark = true), Dark),
                (with(|e| (e.crossed, e.enemies) = (true, true)), Fighting),
                (with(|e| (e.ours, e.bench_bars) = (0, 0)), NoUnits),
                (with(|e| e.off_hex = true), OffHex),
                (with(|e| e.hurt = true), Hurt),
                (with(|e| (e.bench_bars, e.busy_bench) = (0, 1)), BenchHidden),
            ];
            for (e, why) in cases {
                assert_eq!(classify(&e, round), Phase::Not(why), "{round:?} {e:?}");
            }
        }
        // A busy slot beside a bench bar is only a tall model or an item: still planning.
        let shown = with(|e| (e.bench_bars, e.busy_bench) = (1, 1));
        assert_eq!(classify(&shown, RoundKind::Pvp), Phase::Planning);
        // Red bars: a PvE round's monsters, a PvP round's fight, or neither read nor dropped.
        let red = with(|e| e.enemies = true);
        assert_eq!(classify(&red, RoundKind::Pve), Phase::Planning);
        assert_eq!(classify(&red, RoundKind::Pvp), Phase::Not(PvpFight));
        assert_eq!(classify(&red, RoundKind::Unknown), Phase::Unsure);
        // Whatever the round, the cut's own evidence comes first.
        let red_hurt = with(|e| (e.enemies, e.hurt) = (true, true));
        assert_eq!(classify(&red_hurt, RoundKind::Unknown), Phase::Not(Hurt));
    }

    #[test]
    fn the_round_counts_only_while_fresh_and_stage_1_shows_none() {
        use RoundKind::*;
        let t = 100_000;
        assert_eq!(RoundKind::at(round(Some((3, 2)), t - 1_000), false, t), Pvp);
        assert_eq!(RoundKind::at(round(Some((3, 7)), t + 1_000), false, t), Pve);
        assert_eq!(RoundKind::at(round(Some((1, 3)), t), false, t), Pve);
        let stale = t - ROUND_FRESH_MS - 1;
        assert_eq!(RoundKind::at(round(Some((3, 7)), stale), true, t), Unknown);
        assert_eq!(RoundKind::at(None, true, t), Unknown);
        // No round read: stage 1 while it may be on, else unknown.
        assert_eq!(RoundKind::at(round(None, t), true, t), Pve);
        assert_eq!(RoundKind::at(round(None, t), false, t), Unknown);
        assert_eq!(RoundKind::at(round(None, stale), true, t), Unknown);
    }

    #[test]
    fn red_bars_are_read_by_the_round_the_state_shows() {
        let monsters = || with_monster(board(&[((0, 3), 2, true), ((3, 6), 1, true)], &[]));
        let state = |stage: Option<(u8, u8)>, seen_ms: u64| {
            let mut s = GameState::default();
            let stage = stage.map(|(stage, round)| Field::new("", Some(Stage { stage, round })));
            s.apply(Reading::Stage { stage }, seen_ms);
            s.lanes.entry("stage").or_default().seen_ms = seen_ms;
            s
        };
        let read = |p: &mut BoardPipeline, t: u64| match p.read(&at(monsters(), t)) {
            Reading::Board { board, phase, .. } => (board.is_some(), phase),
            r => panic!("{r:?}"),
        };
        let mut p = BoardPipeline::default();
        // Stage 1: no round read yet this match.
        p.see(&state(None, 1_000));
        assert_eq!(read(&mut p, 1_500), (true, Phase::Planning));
        // A stage 1 round read, then the bar covered: still stage 1.
        p.see(&state(Some((1, 3)), 1_600));
        assert_eq!(read(&mut p, 1_700), (true, Phase::Planning));
        p.see(&state(None, 1_800));
        assert_eq!(read(&mut p, 1_900), (true, Phase::Planning));
        p.see(&state(Some((3, 7)), 2_000));
        assert_eq!(read(&mut p, 2_500), (true, Phase::Planning));
        p.see(&state(Some((4, 1)), 3_000));
        assert_eq!(
            read(&mut p, 3_500),
            (false, Phase::Not(NotPlanning::PvpFight))
        );
        // The round bar covered after a round was read: neither read nor dropped.
        p.see(&state(None, 4_000));
        assert_eq!(read(&mut p, 4_500), (false, Phase::Unsure));
        // A new match is stage 1 again, but only for its first minutes: a lane that never reads
        // the round bar doesn't make the whole match stage 1.
        p.new_match();
        p.see(&state(None, 5_000));
        assert_eq!(read(&mut p, 5_500).1, Phase::Planning);
        let late = 5_500 + STAGE_1_MS + 1;
        p.see(&state(None, late));
        assert_eq!(read(&mut p, late).1, Phase::Unsure);
    }

    #[test]
    fn a_board_not_read_leaves_the_pipeline_as_it_was() {
        let full = [((0, 3), 2, true), ((1, 0), 1, true), ((3, 6), 3, true)];
        let mut p = BoardPipeline::default();
        assert!(
            p.read_in(&at(board(&full, &[]), 0), RoundKind::Pvp)
                .0
                .is_some()
        );
        // Red bars in an unknown round: not a fight, nothing held, nothing counted.
        let unsure = with_monster(board(&full[..1], &[]));
        assert_eq!(
            p.read_in(&at(unsure, 1_000), RoundKind::Unknown),
            (None, Phase::Unsure)
        );
        assert_eq!((p.fielded, p.fight_ms), (3, None));
    }

    #[test]
    fn a_unit_whose_bar_is_under_the_players_nameplate_is_still_there() {
        let hidden = (1, 2);
        let others = [((0, 3), 2, true), ((3, 6), 1, true)];
        let all = [others[0], others[1], (hidden, 2, true)];
        let plated = |mut cut: Cut| {
            let x = (1720.0 + geometry::hex_x(1, 2)) as u32 - cut.meta.x;
            let y = (geometry::ROW_Y[1] - geometry::BAR_TO_FEET) as u32 - cut.meta.y;
            plate::paint::plate(&mut cut.image, x - 80, y - 12, 1.0);
            cut
        };
        let spots = |p: &mut BoardPipeline, cut: Cut| {
            let units = p.read_in(&cut, RoundKind::Pvp).0.unwrap().units;
            units.iter().map(|u| u.spot).collect::<Vec<_>>()
        };
        let mut p = BoardPipeline::default();
        let before = spots(&mut p, board(&all, &[]));
        assert_eq!(before.len(), 3);
        // For as long as it's there, and not looked at.
        for _ in 0..2 {
            let cut = plated(board(&others, &[]));
            let units = p.read_in(&cut, RoundKind::Pvp).0.unwrap().units;
            assert_eq!(units.iter().map(|u| u.spot).collect::<Vec<_>>(), before);
            let looked: Vec<bool> = units.iter().map(|u| u.look.is_some()).collect();
            assert_eq!(looked.iter().filter(|&&l| !l).count(), 1);
        }
        assert_eq!(p.fielded, 3);
        // One like it on the bench may be it.
        let benched = plated(board(&others, &[(4, 2)]));
        assert!(!spots(&mut p, benched).contains(&before[1]));
        // Nor is it where it was in a window of another size.
        spots(&mut p, board(&all, &[]));
        p.last_size = (1920, 1080);
        assert_eq!(spots(&mut p, plated(board(&others, &[]))).len(), 2);
        // With nothing over it, it's gone.
        assert_eq!(spots(&mut p, board(&all, &[])).len(), 3);
        assert_eq!(spots(&mut p, board(&others, &[])).len(), 2);
    }

    #[test]
    fn after_a_fight_the_board_waits_for_its_fallen_to_come_back() {
        let full = [((0, 3), 2, true), ((1, 0), 1, true), ((3, 6), 3, true)];
        let read = |p: &mut BoardPipeline, cut: Cut, t: u64| p.read_in(&at(cut, t), RoundKind::Pvp);
        let mut p = BoardPipeline::default();
        assert!(read(&mut p, board(&full, &[(0, 1)]), 1_000).0.is_some());
        let fight = board(&[((0, 3), 2, false), ((3, 6), 3, true)], &[]);
        assert!(read(&mut p, fight, 10_000).0.is_none());
        // One survivor, unhurt and on its hex: not the board.
        let survivor = board(&[((3, 6), 3, true)], &[]);
        assert_eq!(read(&mut p, survivor.clone(), 15_000), (None, Phase::Held));
        // The next round brings everyone back.
        assert!(read(&mut p, board(&full, &[(0, 1)]), 16_000).0.is_some());
        // And then the board may shrink again, as units are benched or sold.
        assert!(read(&mut p, survivor.clone(), 17_000).0.is_some());

        // A fight seen by mistake holds the board only so long.
        let mut p = BoardPipeline::default();
        assert!(read(&mut p, board(&full, &[]), 0).0.is_some());
        assert!(
            read(&mut p, board(&[((0, 3), 2, false)], &[]), 1_000)
                .0
                .is_none()
        );
        assert!(read(&mut p, survivor, 1_000 + FIGHT_HOLD_MS).0.is_some());
    }
}
