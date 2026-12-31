//! The arithmetic of the network: what it costs is nearly all here.
//!
//! Its speed hangs on how the loops are written, so time a change to them. Sums that are passed in
//! and out whole stay in the CPU's registers; those written to in place don't. And a closure isn't built
//! for the faster CPU: a fused multiply-add in one is a call to a slow function.

/// How many of a layer's sums are worked out side by side, for how many pixels: as many as the
/// CPU's registers hold.
const WIDE: usize = 16;
const TALL: usize = 6;

/// `a * b + c`, rounded once where the CPU does it in one step (`FUSED`), which is twice as fast.
#[inline(always)]
fn fuse<const FUSED: bool>(a: f32, b: f32, c: f32) -> f32 {
    if FUSED { a.mul_add(b, c) } else { a * b + c }
}

/// `sums` with each of `w` times `by` added. Whole arrays in and out keep the sums in the CPU's
/// registers: written to in place, they go through memory at each step, at half the speed.
#[inline(always)]
fn add_scaled<const FUSED: bool>(mut sums: [f32; WIDE], w: &[f32; WIDE], by: f32) -> [f32; WIDE] {
    for i in 0..WIDE {
        sums[i] = fuse::<FUSED>(by, w[i], sums[i]);
    }
    sums
}

/// The same with each of `w` times its own of `by`.
#[inline(always)]
fn add_products<const FUSED: bool>(
    mut sums: [f32; WIDE],
    w: &[f32; WIDE],
    by: &[f32; WIDE],
) -> [f32; WIDE] {
    for i in 0..WIDE {
        sums[i] = fuse::<FUSED>(by[i], w[i], sums[i]);
    }
    sums
}

/// Defines a function built for any CPU, and for those with AVX2 and fused multiply-adds. Its body
/// is given `FUSED`. The two round differently, in the last digit.
macro_rules! fused {
    ($(#[$meta:meta])* $vis:vis fn $name:ident($($arg:ident: $type:ty),* $(,)?) $(-> $out:ty)? = $body:ident) => {
        $(#[$meta])*
        $vis fn $name($($arg: $type),*) $(-> $out)? {
            #[cfg(target_arch = "x86_64")]
            {
                #[target_feature(enable = "avx2,fma")]
                fn quick($($arg: $type),*) $(-> $out)? {
                    $body::<true>($($arg),*)
                }
                if is_x86_feature_detected!("avx2") && is_x86_feature_detected!("fma") {
                    // SAFETY: the CPU has what it's built for.
                    return unsafe { quick($($arg),*) };
                }
            }
            $body::<{ cfg!(target_arch = "aarch64") }>($($arg),*)
        }
    };
}
pub(super) use fused;

/// Weights from every input to every output, and a bias each.
pub(super) struct Dense {
    from: usize,
    to: usize,
    /// [`WIDE`] outputs at a time, padded with zeros: each input's weights to them, in order.
    panels: Vec<[f32; WIDE]>,
    bias: Vec<[f32; WIDE]>,
}

impl Dense {
    /// `weights` are `[from][to]`.
    pub fn new(weights: &[f32], bias: &[f32]) -> Dense {
        let to = bias.len();
        let from = weights.len() / to;
        let padded = |v: &[f32]| std::array::from_fn(|i| v.get(i).copied().unwrap_or(0.0));
        let starts = (0..to).step_by(WIDE);
        let part = |row: &[f32], at: usize| padded(&row[at..to.min(at + WIDE)]);
        Dense {
            from,
            to,
            panels: starts
                .clone()
                .flat_map(|at| weights.chunks_exact(to).map(move |row| part(row, at)))
                .collect(),
            bias: starts.map(|at| part(bias, at)).collect(),
        }
    }

    /// The outputs of each row of `from` inputs, on top of what's in `skipped`; none under 0 if
    /// `floor`.
    #[inline(always)]
    pub fn run<const FUSED: bool>(
        &self,
        x: &[f32],
        skipped: Option<&[f32]>,
        floor: bool,
    ) -> Vec<f32> {
        let rows = x.len() / self.from;
        let mut out = vec![0.0; rows * self.to];
        if let Some(skipped) = skipped {
            out.copy_from_slice(skipped);
        }
        let panels = self.panels.chunks_exact(self.from).zip(&self.bias);
        for (k, (weights, bias)) in panels.enumerate() {
            let at = k * WIDE;
            let mut row = 0;
            while row + TALL <= rows {
                let sums = tall::<FUSED>(weights, bias, &x[row * self.from..]);
                for sums in &sums {
                    self.store(&mut out, row, at, sums, floor);
                    row += 1;
                }
            }
            while row < rows {
                let mut sums = *bias;
                for (w, by) in weights.iter().zip(&x[row * self.from..]) {
                    sums = add_scaled::<FUSED>(sums, w, *by);
                }
                self.store(&mut out, row, at, &sums, floor);
                row += 1;
            }
        }
        out
    }

    /// Adds a row's sums to its outputs from `at` on.
    #[inline(always)]
    fn store(&self, out: &mut [f32], row: usize, at: usize, sums: &[f32; WIDE], floor: bool) {
        let out = &mut out[row * self.to..][..self.to][at..];
        let least = if floor { 0.0 } else { f32::MIN };
        if let Some(out) = out.first_chunk_mut::<WIDE>() {
            for i in 0..WIDE {
                out[i] = (out[i] + sums[i]).max(least);
            }
        } else {
            for (out, sum) in out.iter_mut().zip(sums) {
                *out = (*out + sum).max(least);
            }
        }
    }
}

/// [`WIDE`] sums for each of [`TALL`] rows of inputs. A name for each row's: in one array, the
/// compiler keeps them in memory.
#[inline(always)]
fn tall<const FUSED: bool>(
    weights: &[[f32; WIDE]],
    bias: &[f32; WIDE],
    x: &[f32],
) -> [[f32; WIDE]; TALL] {
    let n = weights.len();
    let (x0, x) = x.split_at(n);
    let (x1, x) = x.split_at(n);
    let (x2, x) = x.split_at(n);
    let (x3, x) = x.split_at(n);
    let (x4, x) = x.split_at(n);
    let x5 = &x[..n];
    let (mut a, mut b, mut c) = (*bias, *bias, *bias);
    let (mut d, mut e, mut f) = (*bias, *bias, *bias);
    for i in 0..n {
        let w = &weights[i];
        a = add_scaled::<FUSED>(a, w, x0[i]);
        b = add_scaled::<FUSED>(b, w, x1[i]);
        c = add_scaled::<FUSED>(c, w, x2[i]);
        d = add_scaled::<FUSED>(d, w, x3[i]);
        e = add_scaled::<FUSED>(e, w, x4[i]);
        f = add_scaled::<FUSED>(f, w, x5[i]);
    }
    [a, b, c, d, e, f]
}

/// A convolution of each channel by itself.
pub(super) struct Depthwise {
    /// How many pixels wide and high its window is: odd.
    pub window: usize,
    pub stride: usize,
    /// `[window × window][channels]`, by rows.
    pub weights: Vec<f32>,
    pub bias: Vec<f32>,
}

impl Depthwise {
    /// Over a picture `side` pixels wide and high, black beyond it; nothing comes out under 0.
    #[inline(always)]
    pub fn run<const FUSED: bool>(&self, x: &[f32], side: usize) -> Vec<f32> {
        let n = self.bias.len();
        let edge = self.window / 2;
        let out_side = side.div_ceil(self.stride);
        let mut out = vec![0.0; out_side * out_side * n];
        // The pixels under the window, and their weights.
        let mut under: Vec<(&[f32], &[f32])> = Vec::with_capacity(self.window * self.window);
        for (cell, out) in out.chunks_exact_mut(n).enumerate() {
            let (row, column) = (cell / out_side, cell % out_side);
            under.clear();
            for (k, w) in self.weights.chunks_exact(n).enumerate() {
                let y = row * self.stride + k / self.window;
                let x_at = column * self.stride + k % self.window;
                let inside = edge..side + edge;
                if inside.contains(&y) && inside.contains(&x_at) {
                    let at = ((y - edge) * side + x_at - edge) * n;
                    under.push((&x[at..at + n], w));
                }
            }
            let (blocks, last) = out.as_chunks_mut::<WIDE>();
            let whole = blocks.len() * WIDE;
            for (k, block) in blocks.iter_mut().enumerate() {
                let mut sums = self.bias.as_chunks::<WIDE>().0[k];
                for (x, w) in &under {
                    let (x, w) = (x.as_chunks::<WIDE>().0, w.as_chunks::<WIDE>().0);
                    sums = add_products::<FUSED>(sums, &w[k], &x[k]);
                }
                for i in 0..WIDE {
                    block[i] = sums[i].max(0.0);
                }
            }
            for (i, out) in (whole..n).zip(last) {
                let mut sum = self.bias[i];
                for (x, w) in &under {
                    sum = fuse::<FUSED>(x[i], w[i], sum);
                }
                *out = sum.max(0.0);
            }
        }
        out
    }
}

/// The colours under a 3×3 window at every other pixel of a picture, a row of 27 for each: what the
/// first layer takes. Black beyond the picture.
#[inline(always)]
pub(super) fn windows(picture: &[f32], side: usize) -> Vec<f32> {
    let out_side = side.div_ceil(2);
    let mut out = vec![0.0; out_side * out_side * 27];
    for (cell, out) in out.as_chunks_mut::<27>().0.iter_mut().enumerate() {
        let (row, column) = (cell / out_side * 2, cell % out_side * 2);
        // The window's columns inside the picture.
        let (left, right) = (column.max(1), (column + 3).min(side + 1));
        for (k, line) in out.as_chunks_mut::<9>().0.iter_mut().enumerate() {
            let y = row + k;
            if (1..=side).contains(&y) {
                let from = ((y - 1) * side + left - 1) * 3;
                let into = (left - column) * 3;
                let long = (right - left) * 3;
                line[into..into + long].copy_from_slice(&picture[from..from + long]);
            }
        }
    }
    out
}

/// Adds each of `x` to its own of `sum`.
pub(super) fn add(sum: &mut [f32], x: &[f32]) {
    for (s, x) in sum.iter_mut().zip(x) {
        *s += x;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Numbers that look random, the same each time.
    fn some(n: usize) -> Vec<f32> {
        let next = |x: &mut u32| {
            *x = x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            Some((*x >> 16) as f32 / 32_768.0 - 1.0)
        };
        std::iter::repeat_n((), n)
            .scan(7, |x, ()| next(x))
            .collect()
    }

    fn near(a: &[f32], b: &[f32]) {
        assert_eq!(a.len(), b.len());
        for (a, b) in a.iter().zip(b) {
            assert!((a - b).abs() < 1e-3, "{a} isn't {b}");
        }
    }

    #[test]
    fn a_dense_layer_adds_up_every_input() {
        for (from, to, rows) in [(27, 48, 13), (5, 21, 6), (3, 7, 1)] {
            let (w, bias, x) = (some(from * to), some(to), some(from * rows));
            let plain = |floor: bool| -> Vec<f32> {
                let sum = |r: usize, t: usize| {
                    let all = (0..from).map(|f| x[r * from + f] * w[f * to + t]);
                    all.sum::<f32>() + bias[t]
                };
                let all = (0..rows * to).map(|i| sum(i / to, i % to));
                all.map(|v| if floor { v.max(0.0) } else { v }).collect()
            };
            let layer = Dense::new(&w, &bias);
            near(&layer.run::<false>(&x, None, false), &plain(false));
            near(&layer.run::<true>(&x, None, true), &plain(true));
            let more = vec![1.0; rows * to];
            let on_top: Vec<f32> = plain(false).iter().map(|v| v + 1.0).collect();
            near(&layer.run::<true>(&x, Some(&more), false), &on_top);
        }
    }

    #[test]
    fn a_window_sees_black_beyond_the_picture() {
        let (side, n) = (7, 19);
        for (window, stride) in [(3, 1), (3, 2), (5, 1)] {
            let (w, bias, x) = (some(window * window * n), some(n), some(side * side * n));
            let edge = window as i32 / 2;
            let at = |row: i32, column: i32, c: usize| {
                let inside = 0..side as i32;
                let there = inside.contains(&row) && inside.contains(&column);
                if there {
                    x[(row as usize * side + column as usize) * n + c]
                } else {
                    0.0
                }
            };
            let out_side = side.div_ceil(stride);
            let mut plain = Vec::new();
            for i in 0..out_side * out_side * n {
                let (cell, c) = (i / n, i % n);
                let (row, column) = (cell / out_side * stride, cell % out_side * stride);
                let sum: f32 = (0..window * window)
                    .map(|k| {
                        let (dy, dx) = ((k / window) as i32 - edge, (k % window) as i32 - edge);
                        w[k * n + c] * at(row as i32 + dy, column as i32 + dx, c)
                    })
                    .sum();
                plain.push((sum + bias[c]).max(0.0));
            }
            let layer = Depthwise {
                window,
                stride,
                weights: w,
                bias,
            };
            near(&layer.run::<true>(&x, side), &plain);
            near(&layer.run::<false>(&x, side), &plain);
        }
    }
}
