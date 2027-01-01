//! The network itself: the file it's kept in, and running it over a picture.

use serde::Deserialize;

use super::layers::{Dense, Depthwise, add, fused, windows};
use super::{SIDE, Sight, Toward};

/// The convolutions a picture goes through, and the layer that makes a direction of what's left. Half of
/// the blocks, and the first layer, halve the picture's sides.
pub(super) struct Net {
    first: Dense,
    blocks: Vec<Block>,
    last: Dense,
}

/// A depthwise and a pointwise convolution, a ReLU after both.
struct Block {
    depth: Depthwise,
    point: Dense,
}

/// How the file begins, before its weights.
#[derive(Deserialize)]
struct Header {
    /// Channels after each stage.
    widths: [usize; 4],
    /// Numbers in a sign.
    sign: usize,
    /// What each direction is of, in order ([`Toward::read`]).
    names: Vec<String>,
}

impl Toward {
    /// A unit id; one after a "?" is too thinly known to name, and a "?" alone is of no champion
    /// there is. "" is nothing there.
    pub(super) fn read(name: String) -> Self {
        match name.strip_prefix('?') {
            Some("") => Toward::Other,
            Some(id) => Toward::Thin(id.to_owned()),
            None if name.is_empty() => Toward::Nothing,
            None => Toward::Champion(name),
        }
    }
}

impl Sight {
    /// A header's length (u32), the header as JSON, then every weight as a half float; all
    /// little-endian.
    pub(super) fn parse(file: &[u8]) -> Result<Sight, String> {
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
        let first = Dense::new(&take(27 * a)?, &take(a)?);
        let mut blocks = Vec::new();
        for (from, to) in [(a, b), (b, c), (c, d)] {
            for (stride, from) in [(2, from), (1, to)] {
                blocks.push(Block {
                    depth: Depthwise {
                        stride,
                        weights: take(9 * from)?,
                        bias: take(from)?,
                    },
                    point: Dense::new(&take(from * to)?, &take(to)?),
                });
            }
        }
        let last = Dense::new(&take(4 * d * h.sign)?, &take(h.sign)?);
        let sight = Sight {
            net: Net {
                first,
                blocks,
                last,
            },
            directions: take(h.names.len() * h.sign)?,
            toward: h.names.into_iter().map(Toward::read).collect(),
        };
        match weights.next() {
            Some(_) => Err("too many weights".into()),
            None => Ok(sight),
        }
    }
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

fused! {
    /// The direction the network points for a picture, as fast as the CPU allows.
    pub(super) fn run(net: &Net, picture: &[f32]) -> Vec<f32> = run_as
}

#[inline(always)]
fn run_as<const FUSED: bool>(net: &Net, picture: &[f32]) -> Vec<f32> {
    let mut x = net.first.run::<FUSED>(&windows(picture, SIDE), true);
    let mut side = SIDE.div_ceil(2);
    for b in &net.blocks {
        let y = b.depth.run::<FUSED>(&x, side);
        side = side.div_ceil(b.depth.stride);
        x = b.point.run::<FUSED>(&y, true);
    }
    // The mean over the whole picture, five cells a side by now, and over its upper, middle and lower
    // parts.
    let channels = x.len() / (side * side);
    let mut pooled = Vec::with_capacity(4 * channels);
    for rows in [0..side, 0..2, 1..4, 3..side] {
        let part = &x[rows.start * side * channels..rows.end * side * channels];
        let mut mean = vec![0.0; channels];
        for cell in part.chunks_exact(channels) {
            add(&mut mean, cell);
        }
        let cells = (rows.len() * side) as f32;
        pooled.extend(mean.iter().map(|m| m / cells));
    }
    net.last.run::<FUSED>(&pooled, false)
}

#[cfg(test)]
impl Net {
    /// One that nothing is run through.
    pub fn empty() -> Net {
        Net {
            first: Dense::new(&[], &[0.0]),
            blocks: Vec::new(),
            last: Dense::new(&[], &[0.0]),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sight::SHIPPED;

    #[test]
    fn half_floats_read_right() {
        let read = [0x0000, 0x3c00, 0xc000, 0x3555, 0x0001].map(half);
        assert_eq!(read[..3], [0.0, 1.0, -2.0]);
        assert!((read[3] - 1.0 / 3.0).abs() < 1e-3);
        assert_eq!(read[4], 2f32.powi(-24));
    }

    #[test]
    fn a_file_cut_short_or_too_long_is_refused() {
        assert!(Sight::parse(&SHIPPED[..SHIPPED.len() - 2]).is_err());
        assert!(Sight::parse(&[SHIPPED, &[0, 0]].concat()).is_err());
        assert!(Sight::parse(&SHIPPED[..3]).is_err());
    }
}
