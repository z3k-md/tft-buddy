//! What one cut of the board shows by itself: the player's units, each found by its green health bar
//! ([`bars`]) and placed on the spot under it, and whether they stand as on a planning board.
//!
//! Two units may stand off their hexes on one. The one in the player's hand does, while the hexes
//! are outlined ([`grid`]). The Tower's Training Dummy only seems to: it grows with its health, and
//! its bar with it.

use buddy_set::is_dummy;
use image::RgbaImage;

use super::bars::{self, BarColor, BarFill, FillFinder};
use super::bench::{self, Bench};
use super::phase::{NotPlanning, Phase, RoundKind};
use super::{grid, hexes, instruments};
use crate::cut::Cut;
use crate::layout::Px;
use crate::panel;
use crate::pixel::luma;
use crate::sight::{Glances, Sight};
use crate::state::{BoardRead, BoardUnit, Place, Spot};

/// A frame darker than this on average is a loading or transition screen: they dim the arena to 20
/// or 30, where planning boards measure 70 and up.
const DARK_LUMA: f32 = 45.0;
/// The least height of a green fill read without a star, reference units: the player's bars' fills
/// are 5 or 6 tall, and a thinner one with no emblem before it is green scenery (a carousel's).
const FILL_MIN_H: f32 = 4.0;

/// How far past the middle another player's unit must be to count as having crossed it.
const ENEMY_CROSSED_BY: f32 = 20.0;
/// How far past it one of the player's units must be: further, as a tall model's bar rides up to ~85
/// above where a unit its size would carry it, and a front-row unit's feet seem to stand that much
/// nearer the middle.
const ALLY_CROSSED_BY: f32 = 80.0;

/// The body box around a bar's centre, reference units: half its width, and how far above the bar's
/// top and below it it reaches.
const BODY_HALF_W: f32 = 80.0;
const BODY_ABOVE: f32 = 10.0;
const BODY_BELOW: f32 = 165.0;

/// How like a dummy a unit taller than any champion must look, as a cosine, and the sizes to look
/// for one at, by the plain dummy's.
const LIKE_A_DUMMY: f32 = 0.5;
const TALL_TIMES: [f32; 5] = [1.25, 1.5, 1.75, 2.0, 2.3];

/// What a cut shows.
pub struct Observed {
    /// The board, its units and instruments not looked at yet, the units in no order.
    board: BoardRead,
    /// Why the cut can't be a planning board's, whatever the round.
    not_planning: Option<NotPlanning>,
    /// Where the benched units' bars are across, reference units.
    pub benched: Vec<f32>,
    /// The bar of the one unit taller than any champion, and how many times its usual size it is.
    tall: Option<(Px, f32)>,
}

impl Observed {
    pub fn units(&self) -> &[BoardUnit] {
        &self.board.units
    }

    pub fn is_covered(&self) -> bool {
        self.board.covered
    }

    /// The phase the cut shows in a round of this kind. A PvE round's monsters wait on the far half
    /// through planning, so red bars mean a fight only in a PvP one.
    pub fn phase(&self, round: RoundKind) -> Phase {
        match (self.not_planning, round) {
            (Some(why), _) => Phase::Not(why),
            (None, RoundKind::Pvp) if self.board.enemies => Phase::Not(NotPlanning::PvpFight),
            (None, RoundKind::Unknown) if self.board.enemies => Phase::Unsure,
            (None, _) => Phase::Planning,
        }
    }

    /// The board with each unit looked at: most of what a board costs to read, so only once the cut
    /// is known to show one. The `hidden` ones are on it too, but there's nothing of them to look at.
    pub fn read(mut self, cut: &Cut, hidden: Vec<BoardUnit>, glances: &mut Glances) -> BoardRead {
        let _span = buddy_perf::span("board.sight");
        for unit in &mut self.board.units {
            let tall = self.tall.filter(|(bar, _)| *bar == unit.bar);
            let look = glances.look(cut, unit.bar, tall.map_or(1.0, |(_, times)| times));
            unit.unit_id = look.champion().map(str::to_owned);
            unit.look = Some(look);
        }
        glances.end_board();
        self.board.units.extend(hidden);
        in_order(&mut self.board.units);
        if self.board.dragging {
            self.board.in_hand = held_over(cut, &self.board.units);
        }
        self.board.instruments = instruments::find(cut);
        self.board
    }
}

pub fn observe(cut: &Cut, finder: &mut FillFinder, bench: &Bench) -> Observed {
    let mut board = BoardRead {
        t_ms: cut.meta.t_ms,
        enemies: false,
        covered: false,
        dragging: false,
        in_hand: None,
        units: Vec::new(),
        instruments: None,
    };
    if mean_luma(&cut.image) < DARK_LUMA {
        return Observed {
            board,
            not_planning: Some(NotPlanning::Dark),
            benched: Vec::new(),
            tall: None,
        };
    }
    let s = cut.screen().scale;
    let fills = {
        let _span = buddy_perf::span("board.bars");
        finder.find(&cut.image, s)
    };
    let (enemies, ours): (Vec<BarFill>, Vec<BarFill>) =
        fills.into_iter().partition(|f| f.color == BarColor::Enemy);
    board.enemies = !enemies.is_empty();
    board.dragging = grid::is_drawn(cut);
    let ours = ours.into_iter().filter(|f| is_a_bar(&cut.image, f, s));
    let ours = stood(cut, ours, bench, board.dragging);

    let not_planning = not_planning(cut, &enemies, &ours, bench);
    let benched = ours.iter().filter(|u| u.spot.place() == Place::Bench);
    let benched = benched.map(|u| u.feet.0).collect();
    let tall = ours.iter().find_map(|u| match u.stands {
        Stands::Tall(times) => Some((u.bar, times)),
        _ => None,
    });
    board.units = ours.iter().map(|u| u.read(cut)).collect();
    board.covered = !board.units.is_empty() && {
        let _span = buddy_perf::span("board.covers");
        panel::covers(&cut.image, s)
    };
    Observed {
        board,
        not_planning,
        benched,
        tall,
    }
}

/// Board first, then bench; each top to bottom, left to right.
fn in_order(units: &mut [BoardUnit]) {
    units.sort_by_key(|u| (u.place, u.bar.y / 8, u.bar.x));
}

/// One of the player's units, by its bar.
struct Unit {
    fill: BarFill,
    /// The whole bar, in frame pixels.
    bar: Px,
    feet: (f32, f32),
    spot: Spot,
    stands: Stands,
}

/// How a unit stands on the spot nearest to it.
#[derive(Clone, Copy, PartialEq)]
enum Stands {
    On,
    /// On it, this many times its usual size.
    Tall(f32),
    /// Over it, in the player's hand.
    Held,
    Off,
}

impl Unit {
    fn is_off(&self) -> bool {
        self.stands == Stands::Off
    }

    fn read(&self, cut: &Cut) -> BoardUnit {
        BoardUnit {
            place: self.spot.place(),
            spot: self.spot,
            star: bars::read_star(&cut.image, &self.fill, cut.screen().scale),
            unit_id: None,
            look: None,
            bar: self.bar,
            body: body_box(cut, self.bar),
        }
    }
}

/// The player's units by their bars, each as it stands.
fn stood(
    cut: &Cut,
    ours: impl Iterator<Item = BarFill>,
    bench: &Bench,
    dragging: bool,
) -> Vec<Unit> {
    let unit = |fill: BarFill| {
        let feet = feet(cut, &fill);
        let (spot, on) = if feet.1 >= bench::FEET_FROM {
            (Spot::Bench(bench.slot(feet.0)), true)
        } else {
            hexes::nearest(feet)
        };
        Unit {
            bar: bars::whole(cut, &fill),
            fill,
            feet,
            spot,
            stands: if on { Stands::On } else { Stands::Off },
        }
    };
    let mut units: Vec<Unit> = ours.map(unit).collect();
    for unit in units.iter_mut().filter(|u| u.is_off()) {
        if let Some(spot) = hexes::under_a_tall_one(unit.feet)
            && let Some(times) = dummy_at(cut, unit.bar)
        {
            (unit.spot, unit.stands) = (spot, Stands::Tall(times));
            break;
        }
    }
    let mut off = units.iter_mut().filter(|u| u.is_off());
    if let (true, Some(held), None) = (dragging, off.next(), off.next()) {
        held.stands = Stands::Held;
    }
    units
}

/// Where the unit under a bar stands, reference units: x from the window's centre, y from its top.
fn feet(cut: &Cut, fill: &BarFill) -> (f32, f32) {
    let screen = cut.screen();
    let middle = cut.meta.x as f32 + (fill.x0 + fill.x1) as f32 / 2.0;
    let top = (cut.meta.y + fill.y0) as f32;
    (
        (middle - screen.centre_x()) / screen.scale,
        top / screen.scale + bars::TO_FEET,
    )
}

/// Why these units aren't a planning board's, if they can't be.
fn not_planning(
    cut: &Cut,
    enemies: &[BarFill],
    ours: &[Unit],
    bench: &Bench,
) -> Option<NotPlanning> {
    let enemy_crossed = |f: &BarFill| feet(cut, f).1 > hexes::MIDLINE + ENEMY_CROSSED_BY;
    let ally_crossed = |u: &Unit| u.is_off() && u.feet.1 < hexes::MIDLINE - ALLY_CROSSED_BY;
    let is_hurt = |u: &Unit| bars::is_hurt(&cut.image, &u.fill, cut.screen().scale);
    let (fielded, benched): (Vec<&Unit>, Vec<&Unit>) =
        ours.iter().partition(|u| u.spot.place() == Place::Board);
    if enemies.iter().any(enemy_crossed) || !enemies.is_empty() && ours.iter().any(ally_crossed) {
        Some(NotPlanning::Fighting)
    } else if ours.is_empty() {
        Some(NotPlanning::NoUnits)
    } else if ours.iter().any(Unit::is_off) {
        Some(NotPlanning::OffHex)
    } else if fielded.into_iter().any(is_hurt) {
        Some(NotPlanning::Hurt)
    } else if benched.is_empty() && bench.holds_a_champion(cut) {
        Some(NotPlanning::BenchHidden)
    } else {
        None
    }
}

/// Whether a green fill is one of the player's units' bars: a star emblem stands before it, or it's
/// as thick as theirs and as vivid. Bright green floor behind something dark looks like a bar, but is
/// paler.
fn is_a_bar(img: &RgbaImage, f: &BarFill, s: f32) -> bool {
    f.height() as f32 >= FILL_MIN_H * s && !bars::is_pale(img, f)
        || bars::read_star(img, f, s).is_some()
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

/// How many times its usual size the dummy under a bar is, if one is there.
fn dummy_at(cut: &Cut, bar: Px) -> Option<f32> {
    let sight = Sight::shared();
    let like = |times: f32| {
        let look = sight.look(cut, bar, times);
        let (id, near) = sight.nearest_champion(&look)?;
        (is_dummy(id) && near >= LIKE_A_DUMMY).then_some((near, times))
    };
    let looks = TALL_TIMES.into_iter().filter_map(like);
    looks
        .max_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, times)| times)
}

/// Where the unit's model is drawn, around and below its bar, in frame pixels, clipped to the
/// cut.
fn body_box(cut: &Cut, bar: Px) -> Px {
    let s = cut.screen().scale;
    let middle = bar.x as f32 + bar.w as f32 / 2.0;
    let (left, top) = (cut.meta.x as f32, cut.meta.y as f32);
    let x = |x: f32| x.clamp(left, left + cut.image.width() as f32);
    let y = |y: f32| y.clamp(top, top + cut.image.height() as f32);
    let (x0, x1) = (x(middle - BODY_HALF_W * s), x(middle + BODY_HALF_W * s));
    let (y0, y1) = (
        y(bar.y as f32 - BODY_ABOVE * s),
        y(bar.y as f32 + BODY_BELOW * s),
    );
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
