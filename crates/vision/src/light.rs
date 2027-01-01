//! How bright pixels are, and how many are how bright.

/// Rec. 601 luma: 0.299 R + 0.587 G + 0.114 B.
#[inline(always)]
pub fn luma(p: &[u8; 4]) -> f32 {
    0.299 * p[0] as f32 + 0.587 * p[1] as f32 + 0.114 * p[2] as f32
}

/// A channel's value or a luma rounded to a whole level, halves up, as `f32::round` does it: that
/// is a call on the CPUs we build for, and this is a few plain instructions.
#[inline(always)]
pub fn level(v: f32) -> u8 {
    // Past this a float has no room for a fraction: adding it rounds, halves to the even level,
    // and leaves the level in the lowest bits.
    const WHOLE: f32 = 8_388_608.0;
    let v = v.clamp(0.0, 255.0);
    let sum = v + WHOLE;
    let halfway_down = v - (sum - WHOLE) >= 0.5;
    (sum.to_bits() as u8).wrapping_add(u8::from(halfway_down))
}

/// How many pixels are at each brightness.
pub type Histogram = [u32; 256];

pub fn histogram(levels: &[u8]) -> Histogram {
    let mut hist = [0; 256];
    levels.iter().for_each(|&l| hist[usize::from(l)] += 1);
    hist
}

/// The brightness that `share` of a histogram's `n` pixels are at or under: 0.5 for the median.
pub fn level_at(hist: &Histogram, n: usize, share: f32) -> u8 {
    let want = (n as f32 * share).ceil() as u32;
    let mut seen = 0;
    hist.iter()
        .position(|&c| {
            seen += c;
            seen >= want
        })
        .unwrap_or(255) as u8
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_level_has_its_share_of_the_pixels_at_or_under_it() {
        let hist = |levels: &[u8]| (histogram(levels), levels.len());
        let (five, n) = hist(&[10, 20, 30, 40, 255]);
        let shares = [0.1, 0.2, 0.5, 0.8, 0.97];
        let levels = shares.map(|share| level_at(&five, n, share));
        assert_eq!(levels, [10, 10, 30, 40, 255]);
        let (even, n) = hist(&[10, 20, 30, 40]);
        assert_eq!(level_at(&even, n, 0.5), 20, "the lower middle one");
        assert_eq!(level_at(&[0; 256], 0, 0.5), 0, "nothing");
    }

    #[test]
    fn a_level_is_the_nearest_whole_one() {
        for eighths in 0..=255 * 8 {
            let v = eighths as f32 / 8.0;
            for v in [v.next_down(), v, v.next_up()] {
                assert_eq!(level(v), v.round().clamp(0.0, 255.0) as u8, "{v}");
            }
        }
    }
}
