//! Masks of ink and their connected components: how the pipelines that find glyphs by their
//! pixels split a crop's ink into blobs. What a blob is (a digit, an icon, art running off the
//! cut) stays with each pipeline.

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
    /// Its bounds, inclusive.
    pub x0: u32,
    pub y0: u32,
    pub x1: u32,
    pub y1: u32,
    /// It touches the grid's edge.
    pub edge: bool,
}

impl Component {
    pub fn w(&self) -> u32 {
        self.x1 - self.x0 + 1
    }

    pub fn h(&self) -> u32 {
        self.y1 - self.y0 + 1
    }
}

/// The connected components of the pixels of a `w`×`h` grid (row by row) for which `ink(i)`
/// holds, in the order of their first pixel.
pub fn components(w: u32, h: u32, connect: Connect, ink: impl Fn(usize) -> bool) -> Vec<Component> {
    let (wu, hu) = (w as usize, h as usize);
    let mut seen = vec![false; wu * hu];
    let mut out = Vec::new();
    let mut stack = Vec::new();
    for start in 0..wu * hu {
        if seen[start] || !ink(start) {
            continue;
        }
        seen[start] = true;
        stack.push(start);
        let mut c = Component {
            pixels: Vec::new(),
            x0: u32::MAX,
            y0: u32::MAX,
            x1: 0,
            y1: 0,
            edge: false,
        };
        while let Some(i) = stack.pop() {
            c.pixels.push(i);
            let (x, y) = (i % wu, i / wu);
            c.edge |= x == 0 || y == 0 || x == wu - 1 || y == hu - 1;
            (c.x0, c.y0) = (c.x0.min(x as u32), c.y0.min(y as u32));
            (c.x1, c.y1) = (c.x1.max(x as u32), c.y1.max(y as u32));
            let (left, right, up, down) = (x > 0, x + 1 < wu, y > 0, y + 1 < hu);
            let mut visit = |j: usize| {
                if !seen[j] && ink(j) {
                    seen[j] = true;
                    stack.push(j);
                }
            };
            if left {
                visit(i - 1);
            }
            if right {
                visit(i + 1);
            }
            if up {
                visit(i - wu);
            }
            if down {
                visit(i + wu);
            }
            if connect == Connect::Eight {
                if up && left {
                    visit(i - wu - 1);
                }
                if up && right {
                    visit(i - wu + 1);
                }
                if down && left {
                    visit(i + wu - 1);
                }
                if down && right {
                    visit(i + wu + 1);
                }
            }
        }
        out.push(c);
    }
    out
}

/// The box around some components, inclusive: `(x0, y0, x1, y1)`. `None` around none.
pub fn bounds<'a>(
    components: impl IntoIterator<Item = &'a Component>,
) -> Option<(u32, u32, u32, u32)> {
    components
        .into_iter()
        .map(|c| (c.x0, c.y0, c.x1, c.y1))
        .reduce(|a, b| (a.0.min(b.0), a.1.min(b.1), a.2.max(b.2), a.3.max(b.3)))
}

/// Which of `components` each pixel of their `len`-pixel grid belongs to, by index, if any.
pub fn labels(components: &[Component], len: usize) -> Vec<Option<usize>> {
    let mut label = vec![None; len];
    for (id, c) in components.iter().enumerate() {
        c.pixels.iter().for_each(|&i| label[i] = Some(id));
    }
    label
}

#[cfg(test)]
mod tests {
    use super::*;

    fn grid(rows: &[&str]) -> (Vec<bool>, u32, u32) {
        let ink = rows.concat().chars().map(|c| c == '#').collect();
        (ink, rows[0].len() as u32, rows.len() as u32)
    }

    #[test]
    fn diagonals_join_only_with_eight_neighbours() {
        let (ink, w, h) = grid(&["....", ".#..", "..#.", "...."]);
        assert_eq!(components(w, h, Connect::Four, |i| ink[i]).len(), 2);
        let eight = components(w, h, Connect::Eight, |i| ink[i]);
        assert_eq!(eight.len(), 1);
        let c = &eight[0];
        assert_eq!((c.x0, c.y0, c.x1, c.y1, c.w(), c.h()), (1, 1, 2, 2, 2, 2));
        assert!(!c.edge);
    }

    #[test]
    fn bounds_hold_every_component() {
        let (ink, w, h) = grid(&["...#", ".#..", ".#..", "...."]);
        let cs = components(w, h, Connect::Four, |i| ink[i]);
        assert_eq!(bounds(&cs), Some((1, 0, 3, 2)));
        assert_eq!(bounds(&cs[1..]), Some((1, 1, 1, 2)));
        assert_eq!(bounds(&[]), None);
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
