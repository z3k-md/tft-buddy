//! Which champion a unit is, by its picture alone: a small convolutional network over the pixels
//! under its health bar.
//!
//! It turns the picture into a [`Sign`], a direction in a space where every picture of one
//! champion points the same way, whatever arena it stands in, and names the champion whose own
//! direction is nearest. A picture of no unit (a tooltip over it, or the bare floor a unit left as a
//! fight began) has a direction of its own, which says [`Says::Nothing`]. And a unit that isn't near
//! any one champion's direction is a [`Says::Stranger`]: a champion it doesn't know, or one it can't
//! make out. So is one it knows too thinly to be trusted with: that champion keeps its own
//! direction, so that its pictures don't pass for a lookalike's, but gives no name. A wrong name is
//! much worse than none.
//!
//! The network is `sight.bin`, about 1.5 MB. It runs on the CPU in plain Rust, about 2.3 ms a unit.

use std::sync::OnceLock;

use buddy_vision::wide;
use image::{RgbImage, RgbaImage};
use serde::Deserialize;

use crate::cut::Cut;
use crate::layout::Px;

/// The picture's sides, in network pixels: each covers 2×2 pixels of a 1440-tall window.
const SIDE: usize = 80;
const CELL: f32 = 2.0;
/// From the bar's top down to the picture's.
const BELOW_BAR: f32 = 8.0;
/// Cells a [`portrait`] has beyond the picture on each side: training moves the picture about.
const EDGE: usize = 12;
/// The same above it: the bar itself shows.
const ABOVE: usize = 17;

/// The sides of a [`portrait`].
pub const PORTRAIT: u32 = (SIDE + 2 * EDGE) as u32;

/// How far apart black and white are to the network.
const CONTRAST: f32 = 4.0;

/// How sure sight must be for a name, from one look and from [`ENOUGH`] or more: how near the
/// champion's direction the picture points, as a cosine, and how much nearer than to the next one's,
/// added up.
const SURE_AT_ONCE: f32 = 0.9;
const SURE: f32 = 0.75;
/// Looks by which the bar is down to [`SURE`].
const ENOUGH: f32 = 3.0;
/// However near, it must be this much nearer than the next.
const CLEAR: f32 = 0.1;

/// Before the unit id, in the network's file, of a champion too thinly known to name; alone, a
/// direction for no champion there is.
const THIN: &str = "?";

/// What a unit looks like: a unit-length direction, in 127ths.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sign(Vec<i8>);

impl Sign {
    fn of(v: &[f32]) -> Sign {
        let length = v.iter().map(|x| x * x).sum::<f32>().sqrt().max(1e-6);
        Sign(
            v.iter()
                .map(|x| (x / length * 127.0).round() as i8)
                .collect(),
        )
    }

    /// A sign along one axis of its own, for tests.
    #[cfg(test)]
    pub(crate) fn along(axis: usize) -> Sign {
        Sign((0..16).map(|i| if i == axis { 127 } else { 0 }).collect())
    }

    /// The same, leaning toward another axis: not quite half like it, for tests.
    #[cfg(test)]
    pub(crate) fn leaning(axis: usize, toward: usize) -> Sign {
        let mut sign = Sign::along(axis);
        sign.0[toward] = 64;
        sign
    }

    /// The direction's numbers, in 127ths.
    pub fn numbers(&self) -> &[i8] {
        &self.0
    }

    /// The cosine between two signs: 1 for the same picture.
    pub fn likeness(&self, other: &Sign) -> f32 {
        let dot = |a: &[i8], b: &[i8]| -> f32 {
            let sum: i32 = a.iter().zip(b).map(|(&a, &b)| a as i32 * b as i32).sum();
            sum as f32
        };
        let lengths = dot(&self.0, &self.0) * dot(&other.0, &other.0);
        dot(&self.0, &other.0) / lengths.sqrt().max(1.0)
    }
}

/// What a picture says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Says {
    /// This champion, by unit id.
    Champion(String),
    /// A unit, but not one it can name.
    Stranger,
    /// No unit: something lies over it, or it isn't there.
    Nothing,
}

/// One look at a unit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Look {
    pub sign: Sign,
    /// How near it is to each direction the network knows, a cosine in 127ths. The mean over a few
    /// looks says more than any of them ([`Sight::settle`]).
    pub near: Vec<i8>,
    /// What it says by itself.
    pub says: Says,
    /// Whether the unit is larger than any should be ([`Sight::look_wider`]).
    pub giant: bool,
}

impl Look {
    pub fn champion(&self) -> Option<&str> {
        match &self.says {
            Says::Champion(id) => Some(id),
            _ => None,
        }
    }
}

/// How the network's file begins, before its weights.
#[derive(Deserialize)]
struct Header {
    /// Channels after each stage.
    widths: [usize; 4],
    /// The blocks after the first convolution. Without them, two for each later stage.
    blocks: Option<Vec<Shape>>,
    /// Numbers in a sign.
    sign: usize,
    /// The unit id each direction names, in order; "" for nothing there, one that begins with
    /// [`THIN`] for a direction that gives no name.
    names: Vec<String>,
}

#[derive(Deserialize)]
struct Shape {
    to: usize,
    stride: usize,
    /// How many pixels wide and high its depthwise window is: odd.
    window: usize,
    /// Whether what goes in is added to what comes out, before the last ReLU.
    skip: bool,
}

/// A depthwise and a pointwise convolution, each with its bias, a ReLU after both.
struct Block {
    from: usize,
    to: usize,
    stride: usize,
    window: usize,
    skip: bool,
    /// `[window × window][from]`, by rows.
    depth: Vec<f32>,
    depth_bias: Vec<f32>,
    /// `[from][to]`.
    point: Vec<f32>,
    point_bias: Vec<f32>,
}

/// The network and the champions it knows.
pub struct Sight {
    /// `[9 × 3][widths[0]]`: the 3×3 window by rows, by colour.
    first: Vec<f32>,
    first_bias: Vec<f32>,
    blocks: Vec<Block>,
    /// `[4 × widths[3]][sign]`.
    last: Vec<f32>,
    last_bias: Vec<f32>,
    /// `[names][sign]`, each unit-length.
    directions: Vec<f32>,
    names: Vec<String>,
}

static SHARED: OnceLock<Sight> = OnceLock::new();

/// Looks at every unit from here on with the network in `file`, for the benchmark: one that never
/// saw the match it's scored on. Call it before anything is looked at. Says whether it was in time.
pub fn use_network(file: &[u8]) -> Result<bool, String> {
    Ok(SHARED.set(Sight::parse(file)?).is_ok())
}

impl Sight {
    /// The network the app ships, unless [`use_network`] gave another.
    pub fn shared() -> &'static Sight {
        SHARED
            .get_or_init(|| Sight::parse(include_bytes!("sight.bin")).expect("sight.bin is whole"))
    }

    /// How near a look toward one champion, or no one, is to each direction, for tests.
    #[cfg(test)]
    pub(crate) fn toward(&self, champion: Option<(&str, f32)>) -> Vec<i8> {
        let near = |n: &String| match champion {
            Some((id, how)) if id == n => (how * 127.0) as i8,
            _ => 0,
        };
        self.names.iter().map(near).collect()
    }

    /// The champions it can name, by unit id.
    pub fn knows(&self) -> impl Iterator<Item = &str> {
        self.names
            .iter()
            .map(String::as_str)
            .filter(|n| gives_name(n))
    }

    /// How near each champion it was taught is, by unit id, the thinly known ones too: `near` is a
    /// look's or the mean of a few. In no order.
    pub fn champions(&self, near: &[f32]) -> impl Iterator<Item = (&str, f32)> {
        let all = self.names.iter().zip(near);
        all.filter_map(|(name, near)| Some((champion(name)?, *near)))
    }

    /// A header's length (u32), the header as JSON, then every weight as a half float; all
    /// little-endian.
    fn parse(file: &[u8]) -> Result<Sight, String> {
        let (length, rest) = file.split_first_chunk::<4>().ok_or("no header")?;
        let length = u32::from_le_bytes(*length) as usize;
        let (header, weights) = rest.split_at_checked(length).ok_or("a short header")?;
        let h: Header = serde_json::from_slice(header).map_err(|e| e.to_string())?;
        let mut weights = weights
            .as_chunks::<2>()
            .0
            .iter()
            .map(|b| half(u16::from_le_bytes(*b)));
        let mut take = |n: usize| -> Result<Vec<f32>, String> {
            let v: Vec<f32> = weights.by_ref().take(n).collect();
            (v.len() == n).then_some(v).ok_or("too few weights".into())
        };
        let [a, b, c, d] = h.widths;
        let first = take(27 * a)?;
        let first_bias = take(a)?;
        let plain = |to, stride| Shape {
            to,
            stride,
            window: 3,
            skip: false,
        };
        let shapes = h.blocks.unwrap_or_else(|| {
            let stages = [b, c, d].map(|to| [plain(to, 2), plain(to, 1)]);
            stages.into_iter().flatten().collect()
        });
        let mut blocks: Vec<Block> = Vec::new();
        for shape in shapes {
            let Shape {
                to,
                stride,
                window,
                skip,
            } = shape;
            let from = blocks.last().map_or(a, |b| b.to);
            if window % 2 == 0 || window < 3 || stride == 0 || (skip && (from != to || stride != 1))
            {
                return Err("a block that can't be".into());
            }
            blocks.push(Block {
                from,
                to,
                stride,
                window,
                skip,
                depth: take(window * window * from)?,
                depth_bias: take(from)?,
                point: take(from * to)?,
                point_bias: take(to)?,
            });
        }
        if blocks.last().map(|b| b.to) != Some(d) {
            return Err("blocks that don't end at the last width".into());
        }
        let sight = Sight {
            first,
            first_bias,
            blocks,
            last: take(4 * d * h.sign)?,
            last_bias: take(h.sign)?,
            directions: take(h.names.len() * h.sign)?,
            names: h.names,
        };
        match weights.next() {
            Some(_) => Err("too many weights".into()),
            None => Ok(sight),
        }
    }

    /// Looks at the unit whose health bar is at `bar`, in frame pixels.
    pub fn look(&self, cut: &Cut, bar: Px) -> Look {
        self.look_wider(cut, bar, 1.0)
    }

    /// The same through a picture this many times wider and taller, in which a unit that much larger than
    /// it should be looks its usual size.
    pub fn look_wider(&self, cut: &Cut, bar: Px, times: f32) -> Look {
        Look {
            giant: times > 1.0,
            ..self.judge(&run(self, &picture(cut, bar, times)))
        }
    }

    /// The same from the unit's saved [`portrait`].
    pub fn look_at(&self, portrait: &RgbImage) -> Look {
        self.judge(&run(self, &inside(portrait)))
    }

    fn judge(&self, v: &[f32]) -> Look {
        let length = v.iter().map(|x| x * x).sum::<f32>().sqrt().max(1e-6);
        let near: Vec<f32> = self
            .directions
            .chunks_exact(v.len())
            .map(|d| v.iter().zip(d).map(|(a, b)| a * b).sum::<f32>() / length)
            .collect();
        let nearest = nearest(&near).map(|(i, _, _)| &*self.names[i]);
        let says = match self.settle(&near, 1.0) {
            _ if nearest == Some("") => Says::Nothing,
            Some(name) => Says::Champion(name.to_owned()),
            None => Says::Stranger,
        };
        Look {
            sign: Sign::of(v),
            near: near.iter().map(|n| (n * 127.0).round() as i8).collect(),
            says,
            giant: false,
        }
    }

    /// Who a unit is, by how near its looks were to each direction, on average, and how many there
    /// were: the more, the less sure each must be. `None` for one it can't name.
    pub fn settle(&self, near: &[f32], looks: f32) -> Option<&str> {
        let (i, near, clear) = nearest(near)?;
        let name = &*self.names[i];
        let spent = ((looks - 1.0) / (ENOUGH - 1.0)).clamp(0.0, 1.0);
        let sure = SURE_AT_ONCE + (SURE - SURE_AT_ONCE) * spent;
        let named = gives_name(name) && clear >= CLEAR && near + clear >= sure;
        named.then_some(name)
    }

    /// Whether a look shows a champion, whoever it is: far less than naming one takes.
    pub fn shows_a_champion(&self, look: &Look) -> bool {
        let near: Vec<f32> = look.near.iter().map(|n| f32::from(*n) / 127.0).collect();
        nearest(&near)
            .is_some_and(|(i, _, clear)| champion(&self.names[i]).is_some() && clear >= CLEAR)
    }

    /// Whether more looks like those so far would name a unit they can't yet.
    pub fn unsettled(&self, near: &[f32], looks: f32) -> bool {
        looks < ENOUGH && self.settle(near, looks).is_none() && self.settle(near, ENOUGH).is_some()
    }

    /// The network over a picture: the direction it points.
    #[inline(always)]
    fn run(&self, picture: &[f32]) -> Vec<f32> {
        let mut side = SIDE;
        let mut x = first(picture, &self.first, &self.first_bias, side);
        side = side.div_ceil(2);
        for b in &self.blocks {
            let y = b.depthwise(&x, side);
            side = side.div_ceil(b.stride);
            x = b.pointwise(&y, b.skip.then_some(&x));
        }
        // The mean over the whole picture, and over its upper, middle and lower three fifths...
        let d = self.blocks.last().map_or(0, |b| b.to);
        let rows = [0..side, 0..2, 1..4, 3..side];
        let mut pooled = Vec::with_capacity(4 * d);
        for r in rows {
            let part = &x[r.start * side * d..r.end * side * d];
            let mut mean = vec![0.0; d];
            for cell in part.chunks_exact(d) {
                add(&mut mean, cell);
            }
            let cells = (r.len() * side) as f32;
            pooled.extend(mean.iter().map(|m| m / cells));
        }
        let mut out = self.last_bias.clone();
        for (x, w) in pooled.iter().zip(self.last.chunks_exact(out.len())) {
            add_scaled(&mut out, w, *x);
        }
        out
    }
}

/// The last look at each unit that named it by itself. One that still looks the same where it stood
/// needs no other for a while: the network is most of what a board costs to read.
#[derive(Default)]
pub struct Glances(Vec<Glance>);

struct Glance {
    bar: Px,
    coarse: Vec<f32>,
    look: Look,
    t_ms: u64,
    /// Whether the board being read has its unit.
    there: bool,
}

/// How long a look does for a unit that hasn't changed, ms.
const LASTS_MS: u64 = 3_000;
/// How far a picture may be from the one looked at, each a mean over [`COARSE`] cells a side, of
/// 255. A second apart, six in ten pictures of a unit left standing are nearer, and of 126 put where
/// another had stood none came nearer than 5.
const SAME: f32 = 4.0;
const COARSE: usize = 10;

impl Glances {
    /// Looks at the unit whose bar is at `bar` in a cut captured at `t_ms`, through a picture
    /// `times` its usual size ([`Sight::look_wider`]).
    pub fn look(&mut self, cut: &Cut, bar: Px, times: f32) -> Look {
        let look = self.look_in(&picture(cut, bar, times), bar, cut.meta.t_ms);
        Look {
            giant: times > 1.0,
            ..look
        }
    }

    /// The same from the unit's saved [`portrait`].
    pub fn look_at(&mut self, portrait: &RgbImage, bar: Px, t_ms: u64) -> Look {
        self.look_in(&inside(portrait), bar, t_ms)
    }

    /// Forgets the units the board just read hadn't got. Call it after each.
    pub fn end_board(&mut self) {
        self.0.retain_mut(|g| std::mem::take(&mut g.there));
    }

    fn look_in(&mut self, picture: &[f32], bar: Px, t_ms: u64) -> Look {
        let coarse = coarse(picture);
        let last = self.0.iter_mut().find(|g| g.bar == bar);
        if let Some(g) = last
            && t_ms.saturating_sub(g.t_ms) < LASTS_MS
            && apart(&g.coarse, &coarse) < SAME
        {
            g.there = true;
            buddy_perf::count("sight.same", "");
            return g.look.clone();
        }
        let sight = Sight::shared();
        let look = sight.judge(&run(sight, picture));
        self.0.retain(|g| g.bar != bar);
        if look.champion().is_some() {
            self.0.push(Glance {
                bar,
                coarse,
                look: look.clone(),
                t_ms,
                there: true,
            });
        }
        look
    }
}

/// The means of a picture's colours over [`COARSE`] cells a side.
fn coarse(picture: &[f32]) -> Vec<f32> {
    let across = SIDE / COARSE;
    let mut sums = vec![0.0; across * across * 3];
    for (i, colour) in picture.as_chunks::<3>().0.iter().enumerate() {
        let at = i / SIDE / COARSE * across + i % SIDE / COARSE;
        add(&mut sums[at * 3..at * 3 + 3], colour);
    }
    let cells = (COARSE * COARSE) as f32;
    sums.iter().map(|sum| sum / cells).collect()
}

/// How far apart two coarse pictures are on average, of 255.
fn apart(a: &[f32], b: &[f32]) -> f32 {
    let sum: f32 = a.iter().zip(b).map(|(a, b)| (a - b).abs()).sum();
    sum / a.len() as f32 / CONTRAST * 255.0
}

wide! {
    /// [`Sight::run`], as wide as the CPU allows.
    fn run(sight: &Sight, picture: &[f32]) -> Vec<f32> {
        sight.run(picture)
    }
}

/// The champion a direction is of, whether or not it gives its name.
fn champion(name: &str) -> Option<&str> {
    let id = name.strip_prefix(THIN).unwrap_or(name);
    (!id.is_empty()).then_some(id)
}

/// Whether a direction gives a name.
fn gives_name(name: &str) -> bool {
    !name.is_empty() && !name.starts_with(THIN)
}

/// The nearest direction, how near it is, and how much nearer than the next.
fn nearest(near: &[f32]) -> Option<(usize, f32, f32)> {
    let (i, &best) = near.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1))?;
    let others = near.iter().enumerate().filter(|(j, _)| *j != i);
    let next = others.map(|(_, n)| *n).fold(-1.0, f32::max);
    Some((i, best, best - next))
}

impl Block {
    /// The convolution of each channel by itself.
    #[inline(always)]
    fn depthwise(&self, x: &[f32], side: usize) -> Vec<f32> {
        let n = self.from;
        let edge = self.window / 2;
        let out_side = side.div_ceil(self.stride);
        let mut out = Vec::with_capacity(out_side * out_side * n);
        for cell in 0..out_side * out_side {
            let (row, column) = (cell / out_side, cell % out_side);
            let start = out.len();
            out.extend_from_slice(&self.depth_bias);
            let sum = &mut out[start..];
            let x0 = column * self.stride;
            for (k, w) in self.depth.chunks_exact(self.window * n).enumerate() {
                let y = row * self.stride + k;
                if !(edge..side + edge).contains(&y) {
                    continue;
                }
                let line = &x[(y - edge) * side * n..(y - edge + 1) * side * n];
                if x0 >= edge && x0 + edge < side {
                    // All of them are inside, as nearly everywhere: in one go.
                    add_row(sum, w, &line[(x0 - edge) * n..(x0 + edge + 1) * n]);
                    continue;
                }
                for (x, w) in (x0..).zip(w.chunks_exact(n)) {
                    if (edge..side + edge).contains(&x) {
                        add_product(sum, w, &line[(x - edge) * n..(x - edge + 1) * n]);
                    }
                }
            }
            floor_at_0(sum);
        }
        out
    }

    /// Each pixel's channels mixed into new ones, on top of what `skipped` the block.
    #[inline(always)]
    fn pointwise(&self, x: &[f32], skipped: Option<&Vec<f32>>) -> Vec<f32> {
        let mut out = Vec::with_capacity(x.len() / self.from * self.to);
        let mut on = Vec::with_capacity(self.from);
        for cell in x.chunks_exact(self.from) {
            let start = out.len();
            out.extend_from_slice(&self.point_bias);
            let sum = &mut out[start..];
            if let Some(skipped) = skipped {
                add(sum, &skipped[start..start + self.to]);
            }
            // A third of the channels or so are off in any one place.
            on.clear();
            let channels = cell.iter().zip(self.point.chunks_exact(self.to));
            on.extend(channels.filter(|(x, _)| **x != 0.0).map(|(x, w)| (*x, w)));
            mix(sum, &on);
            floor_at_0(sum);
        }
        out
    }
}

/// The first convolution, over the picture's colours, at every other pixel.
#[inline(always)]
fn first(picture: &[f32], weights: &[f32], bias: &[f32], side: usize) -> Vec<f32> {
    let n = bias.len();
    let out_side = side.div_ceil(2);
    let mut out = Vec::with_capacity(out_side * out_side * n);
    for cell in 0..out_side * out_side {
        let (row, column) = (cell / out_side, cell % out_side);
        let start = out.len();
        out.extend_from_slice(bias);
        let sum = &mut out[start..];
        // Each line's colours under the window, and their weights.
        let from = column * 2;
        let (left, right) = (from.max(1), (from + 2).min(side));
        for k in 0..3 {
            let y = row * 2 + k;
            if !(1..=side).contains(&y) {
                continue;
            }
            let line = (y - 1) * side;
            let values = &picture[(line + left - 1) * 3..(line + right) * 3];
            let weights = &weights[(k * 3 + left - from) * 3 * n..];
            add_all(sum, weights, values);
        }
        floor_at_0(sum);
    }
    out
}

#[inline(always)]
fn add_scaled(sum: &mut [f32], w: &[f32], by: f32) {
    for (s, w) in sum.iter_mut().zip(w) {
        *s += w * by;
    }
}

/// How many sums [`mix`] works on at a time: few enough to stay in the CPU's registers.
const HELD: usize = 16;

/// Adds each channel's weights by its value, four channels at a time. This dominates the
/// network's cost, so the sums stay in registers through all the channels.
#[inline(always)]
fn mix(sum: &mut [f32], on: &[(f32, &[f32])]) {
    let (fours, rest) = on.as_chunks::<4>();
    let (blocks, last) = sum.as_chunks_mut::<HELD>();
    let whole = blocks.len() * HELD;
    for (k, block) in blocks.iter_mut().enumerate() {
        let part = |w: &'_ [f32]| -> [f32; HELD] { w.as_chunks::<HELD>().0[k] };
        let mut held = *block;
        for [(a, u), (b, v), (c, w), (d, x)] in fours {
            let (u, v, w, x) = (part(u), part(v), part(w), part(x));
            for i in 0..HELD {
                held[i] += a * u[i] + b * v[i] + c * w[i] + d * x[i];
            }
        }
        for (a, u) in rest {
            let u = part(u);
            for i in 0..HELD {
                held[i] += a * u[i];
            }
        }
        *block = held;
    }
    for (i, sum) in (whole..).zip(last) {
        for [(a, u), (b, v), (c, w), (d, x)] in fours {
            *sum += a * u[i] + b * v[i] + c * w[i] + d * x[i];
        }
        for (a, u) in rest {
            *sum += a * u[i];
        }
    }
}

/// Adds a row of a window to each sum: every pixel's weights by its values, three pixels at a time.
#[inline(always)]
fn add_row(sum: &mut [f32], weights: &[f32], values: &[f32]) {
    let n = sum.len();
    let (weights, more) = weights.split_at(3 * n);
    let (values, others) = values.split_at(3 * n);
    for (w, x) in more.chunks_exact(n).zip(others.chunks_exact(n)) {
        add_product(sum, w, x);
    }
    let (u, rest) = weights.split_at(n);
    let (v, w) = rest.split_at(n);
    let (x, rest) = values.split_at(n);
    let (y, z) = rest.split_at(n);
    let (w, z) = (&w[..n], &z[..n]);
    for i in 0..n {
        sum[i] = sum[i] + u[i] * x[i] + v[i] * y[i] + w[i] * z[i];
    }
}

#[inline(always)]
fn add_product(sum: &mut [f32], w: &[f32], x: &[f32]) {
    for ((s, w), x) in sum.iter_mut().zip(w).zip(x) {
        *s += w * x;
    }
}

/// Adds each value's weights by it, one after the other, holding the sums in registers.
#[inline(always)]
fn add_all(sum: &mut [f32], weights: &[f32], values: &[f32]) {
    const HELD: usize = 24;
    let n = sum.len();
    let (blocks, last) = sum.as_chunks_mut::<HELD>();
    let whole = blocks.len() * HELD;
    for (k, block) in blocks.iter_mut().enumerate() {
        let mut held = *block;
        for (v, w) in values.iter().zip(weights.chunks_exact(n)) {
            let w = &w.as_chunks::<HELD>().0[k];
            for i in 0..HELD {
                held[i] += w[i] * v;
            }
        }
        *block = held;
    }
    for (v, w) in values.iter().zip(weights.chunks_exact(n)) {
        add_scaled(last, &w[whole..], *v);
    }
}

fn add(sum: &mut [f32], x: &[f32]) {
    for (s, x) in sum.iter_mut().zip(x) {
        *s += x;
    }
}

#[inline(always)]
fn floor_at_0(x: &mut [f32]) {
    for x in x {
        *x = x.max(0.0);
    }
}

/// The picture the network takes of the unit under a bar: [`SIDE`] cells a side, red, green and
/// blue, each the mean of the frame's pixels under it, from -2 to 2. Black where the cut ends. Its cells
/// are `times` their usual size.
fn picture(cut: &Cut, bar: Px, times: f32) -> Vec<f32> {
    let cells = cells(cut, bar, times, 0, 0);
    cells.into_iter().map(scaled).collect()
}

/// A cell's colour as the network takes it, from one between 0 and 1.
fn scaled(v: f32) -> f32 {
    (v - 0.5) * CONTRAST
}

/// The picture the network takes, out of a saved [`portrait`].
fn inside(portrait: &RgbImage) -> Vec<f32> {
    let side = SIDE as u32;
    let inside = image::imageops::crop_imm(portrait, EDGE as u32, ABOVE as u32, side, side);
    let bytes = inside.to_image().into_raw();
    bytes
        .iter()
        .map(|v| scaled(f32::from(*v) / 255.0))
        .collect()
}

/// The same picture with [`EDGE`] more cells on every side, to train on: more above, fewer below.
pub fn portrait(cut: &Cut, bar: Px) -> RgbImage {
    let cells = cells(cut, bar, 1.0, EDGE, ABOVE);
    let bytes = cells.iter().map(|v| (v * 255.0).round() as u8).collect();
    RgbImage::from_raw(PORTRAIT, PORTRAIT, bytes).expect("three bytes a cell")
}

/// [`SIDE`] cells and `edge` more on either side, `above` of those over it, from 0 to 1.
fn cells(cut: &Cut, bar: Px, times: f32, edge: usize, above: usize) -> Vec<f32> {
    let s = cut.screen().scale * times;
    let img: &RgbaImage = &cut.image;
    let side = SIDE + 2 * edge;
    let margin = edge as f32 * CELL * s;
    let x0 = bar.x as f32 + (bar.w / 2) as f32
        - cut.meta.x as f32
        - SIDE as f32 * CELL / 2.0 * s
        - margin;
    let y0 = bar.y as f32 - cut.meta.y as f32 + BELOW_BAR * s - above as f32 * CELL * s;
    // Each cell's pixels along one side: from, to.
    let spans = |start: f32| -> Vec<(i32, i32)> {
        let at = |i: usize| (start + i as f32 * CELL * s).round() as i32;
        (0..side)
            .map(|i| (at(i), at(i + 1).max(at(i) + 1)))
            .collect()
    };
    let (columns, rows) = (spans(x0), spans(y0));
    let (w, h) = (img.width() as i32, img.height() as i32);
    let raw = img.as_raw();
    let mut out = Vec::with_capacity(side * side * 3);
    for &(top, bottom) in &rows {
        for &(left, right) in &columns {
            let mut sum = [0u32; 3];
            for y in top.max(0)..bottom.min(h) {
                for x in left.max(0)..right.min(w) {
                    let at = ((y * w + x) * 4) as usize;
                    for (sum, &v) in sum.iter_mut().zip(&raw[at..at + 3]) {
                        *sum += u32::from(v);
                    }
                }
            }
            let of = ((bottom - top) * (right - left)) as f32 * 255.0;
            out.extend(sum.map(|v| v as f32 / of));
        }
    }
    out
}

/// A half-precision float. The weights hold no infinities.
fn half(bits: u16) -> f32 {
    let sign = if bits & 0x8000 == 0 { 1.0 } else { -1.0 };
    let (exponent, fraction) = (
        i32::from(bits >> 10 & 0x1f),
        f32::from(bits & 0x3ff) / 1024.0,
    );
    let size = match exponent {
        0 => fraction * 2f32.powi(-14),
        e => (1.0 + fraction) * 2f32.powi(e - 15),
    };
    sign * size
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn half_floats_read_right() {
        let read = [0x0000, 0x3c00, 0xc000, 0x3555, 0x0001].map(half);
        assert_eq!(read[..3], [0.0, 1.0, -2.0]);
        assert!((read[3] - 1.0 / 3.0).abs() < 1e-3);
        assert_eq!(read[4], 2f32.powi(-24));
    }

    #[test]
    fn the_shipped_network_names_champions_of_the_catalog() {
        let catalog = buddy_planner::Catalog::bundled();
        let known: Vec<&str> = Sight::shared().knows().collect();
        assert!(known.len() > 50);
        for id in known {
            let named = catalog.units.iter().any(|u| u.id == id)
                || catalog.summons.iter().any(|s| s.id == id)
                || buddy_planner::is_dummy(id);
            assert!(named, "{id} is no one in the catalog");
        }
    }

    /// What the network says of a [`portrait`].
    fn says(portrait: &RgbImage) -> Says {
        let inner = |from: usize| from as u32..(from + SIDE) as u32;
        let cells = inner(ABOVE).flat_map(|y| inner(EDGE).map(move |x| (x, y)));
        let picture: Vec<f32> = cells
            .flat_map(|(x, y)| portrait.get_pixel(x, y).0)
            .map(|v| (f32::from(v) / 255.0 - 0.5) * 4.0)
            .collect();
        let sight = Sight::shared();
        sight.judge(&sight.run(&picture)).says
    }

    /// `sight` (`buddy_cases`) holds pictures from matches the network wasn't trained on, each checked by
    /// eye: `<unit id>.png` for one it names right, and `unnamed-<why>.png` for one that must get no
    /// name. A newly trained network must still get them right.
    #[test]
    fn it_knows_units_from_matches_it_never_saw() {
        let Some(folder) = buddy_cases::dir("sight") else {
            return;
        };
        let mut seen = 0;
        for file in std::fs::read_dir(folder).unwrap() {
            let path = file.unwrap().path();
            let who = path.file_stem().unwrap().to_str().unwrap().to_owned();
            let says = says(&image::open(&path).unwrap().to_rgb8());
            if who.starts_with("unnamed") {
                assert!(!matches!(says, Says::Champion(_)), "{who}: {says:?}");
            } else {
                assert_eq!(says, Says::Champion(who));
            }
            seen += 1;
        }
        assert!(seen > 10);
    }

    #[test]
    fn a_file_cut_short_or_too_long_is_refused() {
        let whole = include_bytes!("sight.bin");
        assert!(Sight::parse(&whole[..whole.len() - 2]).is_err());
        assert!(Sight::parse(&[&whole[..], &[0, 0]].concat()).is_err());
        assert!(Sight::parse(&whole[..3]).is_err());
    }

    /// Two champions, a champion too thinly known to name, and nothing, each along an axis of its own.
    fn axes() -> Sight {
        let mut directions = vec![0.0; 16];
        for i in 0..4 {
            directions[i * 5] = 1.0;
        }
        let names = ["DA_Jinx19", "DA_Lux19", "?DA_Smeech19", ""];
        Sight {
            first: Vec::new(),
            first_bias: Vec::new(),
            blocks: Vec::new(),
            last: Vec::new(),
            last_bias: Vec::new(),
            directions,
            names: names.map(String::from).to_vec(),
        }
    }

    fn judge(v: &[f32]) -> Says {
        axes().judge(v).says
    }

    #[test]
    fn a_name_needs_to_be_near_and_clear_of_the_next() {
        assert_eq!(
            judge(&[2.0, 0.1, 0.0, 0.0]),
            Says::Champion("DA_Jinx19".into())
        );
        assert_eq!(judge(&[1.0, 0.9, 0.0, 0.0]), Says::Stranger);
        assert_eq!(judge(&[-0.9, -1.0, -1.0, -1.0]), Says::Stranger);
        assert_eq!(judge(&[0.1, 0.0, 0.0, 1.0]), Says::Nothing);
    }

    #[test]
    fn the_more_looks_the_less_sure_each_must_be() {
        let (sight, near) = (axes(), [0.6, 0.4, 0.0, 0.0]);
        assert_eq!(sight.settle(&near, 1.0), None);
        assert!(sight.unsettled(&near, 1.0), "more looks like it would do");
        assert_eq!(sight.settle(&near, ENOUGH), Some("DA_Jinx19"));
        // Never one as near the next champion, or too far from any.
        for near in [[0.8, 0.75, 0.0, 0.0], [0.4, 0.2, 0.0, 0.0]] {
            assert_eq!(sight.settle(&near, 60.0), None);
            assert!(!sight.unsettled(&near, 1.0));
        }
    }

    #[test]
    fn a_unit_left_standing_keeps_its_last_look_for_a_while() {
        let grey = |v: f32| vec![scaled(v); SIDE * SIDE * 3];
        let (bar, elsewhere) = (
            Px::default(),
            Px {
                x: 9,
                ..Px::default()
            },
        );
        let named = Look {
            sign: Sign::along(0),
            near: Vec::new(),
            says: Says::Champion("DA_Jinx19".into()),
            giant: false,
        };
        // Whether a look at `t_ms` is still the one from 1,000 ms.
        let kept = |v: f32, bar: Px, t_ms: u64| {
            let mut glances = Glances(vec![Glance {
                bar: Px::default(),
                coarse: coarse(&grey(0.5)),
                look: named.clone(),
                t_ms: 1_000,
                there: false,
            }]);
            glances.look_in(&grey(v), bar, t_ms) == named
        };
        assert!(kept(0.51, bar, 1_300));
        assert!(!kept(0.55, bar, 1_300), "it changed");
        assert!(!kept(0.5, elsewhere, 1_300), "it moved");
        assert!(!kept(0.5, bar, 1_000 + LASTS_MS), "it was long ago");
    }

    #[test]
    fn a_champion_too_thinly_known_is_a_stranger_not_its_lookalike() {
        assert_eq!(judge(&[0.1, 0.0, 1.0, 0.0]), Says::Stranger);
        // How near it is still says who it may be.
        let sight = axes();
        let near: Vec<_> = sight.champions(&[0.1, 0.0, 0.9, 0.3]).collect();
        assert_eq!(
            near,
            [("DA_Jinx19", 0.1), ("DA_Lux19", 0.0), ("DA_Smeech19", 0.9)]
        );
    }
}
