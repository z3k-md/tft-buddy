//! Masks of ink and their connected components: how the pipelines that find glyphs by their
//! pixels split a crop's ink into blobs. What a blob is (a digit, an icon, art running off the
//! cut) stays with each pipeline.

use crate::layout::Px;

/// Which neighbours join two pixels of ink into one component.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Connect {
    /// The four beside, above and below.
    Four,
    /// Those and the four diagonals.
    Eight,
}

/// A connected run of ink in a `w`×`h` grid laid out row by row.
#[derive(Debug, Clone, PartialEq)]
pub struct Component {
    /// Its pixels' indices in the grid, in no particular order.
    pub pixels: Vec<usize>,
    /// The box around them.
    pub at: Px,
    /// It touches the grid's edge.
    pub edge: bool,
}

/// The connected components of the pixels of a `w`×`h` grid (row by row) for which `ink(i)`
/// holds, in the order of their first pixel.
pub fn components(w: u32, h: u32, connect: Connect, ink: impl Fn(usize) -> bool) -> Vec<Component> {
    // The ink not in a component yet, with a blank margin so that every pixel has eight
    // neighbours.
    let (width, across) = (w as usize, w as usize + 2);
    let mut left = vec![false; across * (h as usize + 2)];
    for (y, row) in left.chunks_mut(across).skip(1).take(h as usize).enumerate() {
        for (x, at) in row[1..=width].iter_mut().enumerate() {
            *at = ink(y * width + x);
        }
    }
    let row = across as isize;
    let around = [-1, 1, -row, row, -row - 1, 1 - row, row - 1, row + 1];
    let around = match connect {
        Connect::Four => &around[..4],
        Connect::Eight => &around,
    };

    let mut out = Vec::new();
    let mut stack = Vec::new();
    for start in 0..left.len() {
        if !std::mem::take(&mut left[start]) {
            continue;
        }
        stack.push(start);
        let mut pixels = Vec::new();
        let (mut x0, mut y0, mut x1, mut y1) = (w, h, 0, 0);
        while let Some(at) = stack.pop() {
            let (x, y) = (at % across - 1, at / across - 1);
            pixels.push(y * width + x);
            let (x, y) = (x as u32, y as u32);
            (x0, y0) = (x0.min(x), y0.min(y));
            (x1, y1) = (x1.max(x + 1), y1.max(y + 1));
            for step in around {
                let next = at.wrapping_add_signed(*step);
                if std::mem::take(&mut left[next]) {
                    stack.push(next);
                }
            }
        }
        out.push(Component {
            pixels,
            at: Px::span(x0, y0, x1, y1),
            edge: x0 == 0 || y0 == 0 || x1 == w || y1 == h,
        });
    }
    out
}

/// The box around some components. `None` around none.
pub fn bounds<'a>(components: impl IntoIterator<Item = &'a Component>) -> Option<Px> {
    components.into_iter().map(|c| c.at).reduce(Px::union)
}

/// A box with `room` more on every side, as far as a `w`×`h` grid goes.
pub fn with_room(r: Px, room: u32, w: u32, h: u32) -> Px {
    Px::span(
        r.x.saturating_sub(room),
        r.y.saturating_sub(room),
        (r.right() + room).min(w),
        (r.bottom() + room).min(h),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::grid;

    #[test]
    fn diagonals_join_only_with_eight_neighbours() {
        let (ink, w, h) = grid(&["....", ".#..", "..#.", "...."]);
        assert_eq!(components(w, h, Connect::Four, |i| ink[i]).len(), 2);
        let eight = components(w, h, Connect::Eight, |i| ink[i]);
        assert_eq!(eight.len(), 1);
        assert_eq!(eight[0].at, Px::span(1, 1, 3, 3));
        assert!(!eight[0].edge);
    }

    #[test]
    fn bounds_hold_every_component_and_room_stops_at_the_edge() {
        let (ink, w, h) = grid(&["...#", ".#..", ".#..", "...."]);
        let cs = components(w, h, Connect::Four, |i| ink[i]);
        let px = |x, y, w, h| Px { x, y, w, h };
        assert_eq!(bounds(&cs), Some(px(1, 0, 3, 3)));
        assert_eq!(bounds(&cs[1..]), Some(px(1, 1, 1, 2)));
        assert_eq!(bounds(&[]), None);
        assert_eq!(with_room(px(1, 1, 1, 2), 1, w, h), px(0, 0, 3, 4));
        assert_eq!(with_room(px(1, 1, 1, 2), 9, w, h), px(0, 0, 4, 4));
    }

    #[test]
    fn a_component_on_the_border_touches_the_edge() {
        let (ink, w, h) = grid(&["##..", "....", "..#."]);
        let cs = components(w, h, Connect::Four, |i| ink[i]);
        assert_eq!(cs.len(), 2);
        assert!(cs[0].edge && cs[1].edge);
        let mut px = cs[0].pixels.clone();
        px.sort_unstable();
        assert_eq!(px, vec![0, 1]);
    }
}
