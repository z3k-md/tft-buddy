//! The XP toward the next level, "2/6", right of the level over the shop.
//!
//! The OS engine has two habits with this text: it reads the game font's thin slash as a "1"
//! ("416" for 4/6), and it often reads a short line ("0/2") as nothing at all. So the cut is
//! contrast-stretched (a dimmed screen still reads), its glyphs are found by their pixels, and
//! the slash among them by its slant: a reading without a slash gets one where the glyphs on its
//! line say it stands, and counts once another read agrees (the next is of that line cut out).
//! A line that still won't read is read again at other sizes, then laid out twice side by
//! side, which the engine takes for a line long enough to read, and last as a row of three.

use std::iter;
use std::sync::Arc;

use buddy_vision::ocr::TextReader;
use image::{Rgba, RgbaImage};

use crate::cut::{Cut, Region, crop};
use crate::layout::Px;
use crate::mask::{Component, Connect, components};
use crate::pipeline::Pipeline;
use crate::pixel::{Levels, Stretch, brightest};
use crate::state::{Reading, Xp};
use crate::text;

/// The sizes the cut is read at, in order, until one reads as XP.
const SCALES: [f32; 3] = [3.0, 2.0, 4.0];

pub struct XpPipeline {
    pub ocr: Arc<dyn TextReader>,
}

impl Pipeline for XpPipeline {
    fn region(&self) -> Region {
        Region::Xp
    }

    fn read(&mut self, cut: &Cut) -> Reading {
        let ocr = self.ocr.as_ref();
        let (image, ink) = stretch(&cut.image);
        let glyphs = Glyphs::find(&ink, image.width(), image.height());
        let (image, ink) = (&image, &ink);
        let line_of = |g: &Glyphs| crop(image, g.line);
        let first = iter::once_with(|| text::read_text(ocr, image, SCALES[0]));
        // Without a slash in the cut there is no XP to find: no more reads are spent on it.
        let more = glyphs.iter().flat_map(|g| {
            // The slash's line alone, clear of anything else in the cut.
            let line = iter::once_with(move || text::read_text(ocr, &line_of(g), SCALES[0]));
            let rescaled = SCALES[1..]
                .iter()
                .map(move |&s| text::read_text(ocr, image, s));
            let doubled = iter::once_with(move || twice(image, ink))
                .flatten()
                .flat_map(move |(twice, first)| {
                    SCALES
                        .iter()
                        .map(move |&s| text::text_in(&text::read(ocr, &twice, s), first))
                });
            // The line three times over, wide apart: the first copy that reads.
            let tripled = [SCALES[1], SCALES[0]].into_iter().map(move |s| {
                let row = text::tile(&line_of(g), 3, g.line.h * 5 / 3);
                let words = text::read(ocr, &row, s);
                words.into_iter().next().map_or(String::new(), |w| w.text)
            });
            line.chain(rescaled).chain(doubled).chain(tripled)
        });
        // XP read only by putting the slash back, each waiting for another read to agree: a
        // stray mark read as a digit puts the slash in the wrong place.
        let mut restored: Vec<Xp> = Vec::new();
        let reads = first.chain(more).map(|raw| {
            let value = match parse(&raw, glyphs.as_ref()) {
                (Some(v), true) if !restored.contains(&v) => {
                    restored.push(v);
                    None
                }
                (value, _) => value,
            };
            (raw, value)
        });
        Reading::Xp {
            xp: text::first_value(reads, text::first_seen),
        }
    }
}

/// A reading made XP: the slash restored where the glyphs put it, then split and checked. The
/// flag says the slash was put back.
fn parse(raw: &str, glyphs: Option<&Glyphs>) -> (Option<Xp>, bool) {
    let mut s: String = raw.chars().filter(|c| !c.is_whitespace()).collect();
    let missing = glyphs.filter(|_| !s.contains('/'));
    if let Some(g) = missing {
        let mut chars: Vec<char> = s.chars().collect();
        if chars.len() == g.before + 1 + g.after {
            // The slash read as a digit or letter.
            chars[g.before] = '/';
        } else if chars.len() == g.before + g.after {
            // The slash read as nothing.
            chars.insert(g.before, '/');
        }
        s = chars.into_iter().collect();
    }
    let xp = text::fraction(&s)
        .filter(|(cur, need)| cur < need && *need <= 100)
        .map(|(current, needed)| Xp { current, needed });
    (xp, missing.is_some())
}

/// The cut with its contrast stretched, so the text runs from the background's level to full
/// white whatever the screen's brightness, and the mask of its ink.
fn stretch(image: &RgbaImage) -> (RgbaImage, Vec<bool>) {
    let bright: Vec<u8> = image.pixels().map(brightest).collect();
    let Some(levels) = Levels::new(bright.iter().copied()) else {
        return (image.clone(), Vec::new());
    };
    // The text covers well under half the cut, and a stray bright pixel or two shouldn't set
    // the top.
    let s = Stretch::new(
        levels.median() as f32,
        levels.from_top(levels.len() / 200) as f32,
    );
    let level: Vec<f32> = bright.iter().map(|&b| s.unit(b as f32)).collect();
    let out = RgbaImage::from_fn(image.width(), image.height(), |x, y| {
        let v = (255.0 * level[(y * image.width() + x) as usize]) as u8;
        Rgba([v, v, v, 255])
    });
    let ink = level.iter().map(|&l| l > 0.5).collect();
    (out, ink)
}

/// Where the slash stands among the glyphs: how many come before it and after, and the line
/// they make, with a little room around it.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Glyphs {
    before: usize,
    after: usize,
    line: Px,
}

/// Whether a glyph in a mask `w` wide is a slash: as tall as the text, a thin stroke on every row,
/// leaning right as it rises.
fn is_slash(c: &Component, w: u32, text_h: u32) -> bool {
    if c.h() < 4 || c.h() * 4 < text_h * 3 {
        return false;
    }
    // Each row's leftmost and rightmost ink: being connected, it has some on every row.
    let mut rows = vec![(u32::MAX, 0); c.h() as usize];
    for &i in &c.pixels {
        let (x, y) = (i as u32 % w, i as u32 / w);
        let (l, r) = &mut rows[(y - c.y0) as usize];
        (*l, *r) = ((*l).min(x), (*r).max(x));
    }
    let thin = (text_h / 4).max(2);
    if rows.iter().any(|&(l, r)| r - l + 1 > thin) {
        return false;
    }
    // The stroke's centre against its row: a slash's centre moves left going down.
    let n = rows.len() as f32;
    let pts: Vec<(f32, f32)> = (c.y0..)
        .zip(&rows)
        .map(|(y, &(l, r))| (y as f32, (l + r) as f32 / 2.0))
        .collect();
    let my = pts.iter().map(|p| p.0).sum::<f32>() / n;
    let mx = pts.iter().map(|p| p.1).sum::<f32>() / n;
    let cov: f32 = pts.iter().map(|p| (p.0 - my) * (p.1 - mx)).sum();
    let var: f32 = pts.iter().map(|p| (p.0 - my) * (p.0 - my)).sum();
    var > 0.0 && cov / var < -0.15
}

impl Glyphs {
    /// The glyphs in an ink mask, if exactly one of them is a slash with glyphs either side.
    /// Ink running off the cut's edge is something else's (a panel's border, another line), and
    /// only glyphs on the slash's line count.
    fn find(ink: &[bool], w: u32, h: u32) -> Option<Glyphs> {
        let mut blobs = components(w, h, Connect::Eight, |i| ink[i]);
        blobs.retain(|b| !b.edge);
        let text_h = blobs.iter().map(Component::h).max()?;
        // Specks and the odd broken stroke aren't glyphs.
        let glyphs: Vec<&Component> = blobs.iter().filter(|b| b.h() * 2 >= text_h).collect();
        let mut slashes = glyphs.iter().filter(|b| is_slash(b, w, text_h));
        let slash = slashes.next()?;
        if slashes.next().is_some() {
            return None;
        }
        let slack = (slash.h() / 4).max(1);
        let line: Vec<&&Component> = glyphs
            .iter()
            .filter(|b| b.y1.abs_diff(slash.y1) <= slack)
            .collect();
        // Twice where a glyph's middle is.
        let middle = |b: &Component| b.x0 + b.x1;
        let at = middle(slash);
        let before = line.iter().filter(|b| middle(b) < at).count();
        let after = line.iter().filter(|b| middle(b) > at).count();
        let pad = slash.h() / 4;
        let x0 = line.iter().map(|b| b.x0).min()?.saturating_sub(pad);
        let y0 = line.iter().map(|b| b.y0).min()?.saturating_sub(pad);
        let x1 = (line.iter().map(|b| b.x1).max()? + pad).min(w - 1);
        let y1 = (line.iter().map(|b| b.y1).max()? + pad).min(h - 1);
        let line = Px {
            x: x0,
            y: y0,
            w: x1 - x0 + 1,
            h: y1 - y0 + 1,
        };
        (before > 0 && after > 0).then_some(Glyphs {
            before,
            after,
            line,
        })
    }
}

/// The cut's inked columns laid out twice with a gap between, and where the first copy sits.
fn twice(image: &RgbaImage, ink: &[bool]) -> Option<(RgbaImage, Px)> {
    let (w, h) = image.dimensions();
    let inked = |x: u32| (0..h).any(|y| ink[(y * w + x) as usize]);
    let x0 = (0..w).find(|&x| inked(x))?;
    let x1 = (0..w).rev().find(|&x| inked(x))?;
    let pad = h / 4;
    let (x0, x1) = (x0.saturating_sub(pad), (x1 + pad).min(w - 1));
    let iw = x1 - x0 + 1;
    let gap = h;
    let columns = Px {
        x: x0,
        y: 0,
        w: iw,
        h,
    };
    let inked = crop(image, columns);
    let out = text::tile(&inked, 2, gap);
    let first = Px {
        x: 0,
        y: 0,
        w: iw + gap / 2,
        h,
    };
    Some((out, first))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn xp(current: u32, needed: u32) -> Option<Xp> {
        Some(Xp { current, needed })
    }

    const AROUND: Glyphs = Glyphs {
        before: 1,
        after: 1,
        line: Px {
            x: 0,
            y: 0,
            w: 0,
            h: 0,
        },
    };

    fn parse(raw: &str, glyphs: Option<&Glyphs>) -> Option<Xp> {
        super::parse(raw, glyphs).0
    }

    fn around(g: Option<Glyphs>) -> Option<(usize, usize)> {
        g.map(|g| (g.before, g.after))
    }

    #[test]
    fn a_slash_read_as_a_one_is_put_back() {
        assert_eq!(parse("416", Some(&AROUND)), xp(4, 6));
        let wide = Glyphs { after: 2, ..AROUND };
        assert_eq!(parse("4110", Some(&wide)), xp(4, 10));
        assert_eq!(parse("4 10", Some(&wide)), xp(4, 10));
    }

    #[test]
    fn a_reading_that_already_has_its_slash_stands() {
        assert_eq!(parse("1 0/68", None), xp(10, 68));
        assert_eq!(parse("2/6", Some(&AROUND)), xp(2, 6));
    }

    #[test]
    fn no_glyphs_no_guessing() {
        assert_eq!(parse("416", None), None);
        assert_eq!(parse("55", Some(&AROUND)), None);
        assert_eq!(parse("6/4", Some(&AROUND)), None);
    }

    /// A mask from rows of `#` and `.`, set in a blank pixel's margin.
    fn mask(rows: &[&str]) -> (Vec<bool>, u32, u32) {
        let w = rows[0].len() as u32 + 2;
        let blank = vec![false; w as usize];
        let ink = std::iter::once(blank.clone())
            .chain(rows.iter().map(|r| {
                let mut row = vec![false];
                row.extend(r.chars().map(|c| c == '#'));
                row.push(false);
                row
            }))
            .chain(std::iter::once(blank))
            .flatten()
            .collect();
        (ink, w, rows.len() as u32 + 2)
    }

    #[test]
    fn the_slash_is_found_by_its_lean() {
        let (ink, w, h) = mask(&[
            "........#......#..",
            ".##....##.....##..",
            "#..#...#.......#..",
            "#..#...#.......#..",
            "#..#..#........#..",
            "#..#..#........#..",
            ".##..#.........#..",
            ".....#........###.",
        ]);
        assert_eq!(around(Glyphs::find(&ink, w, h)), Some((1, 1)));
    }

    #[test]
    fn only_glyphs_on_the_slash_line_count() {
        // "0/1" with a mark above the line, like a stray bit of a panel.
        let rows = [
            "..........##......",
            "..........##......",
            "........#.##...#..",
            ".##....##.##..##..",
            "#..#...#.......#..",
            "#..#...#.......#..",
            "#..#..#........#..",
            "#..#..#........#..",
            ".##..#.........#..",
            ".....#........###.",
        ];
        let (mut ink, w, h) = mask(&rows);
        assert_eq!(around(Glyphs::find(&ink, w, h)), Some((1, 1)));
        // A bar running off the cut's edge isn't a glyph, though it's as tall as one.
        for y in 0..8 {
            ink[(y * w + w - 1) as usize] = true;
        }
        assert_eq!(around(Glyphs::find(&ink, w, h)), Some((1, 1)));
    }

    #[test]
    fn a_slash_put_back_says_so() {
        assert_eq!(super::parse("416", Some(&AROUND)), (xp(4, 6), true));
        assert_eq!(super::parse("4/6", Some(&AROUND)), (xp(4, 6), false));
    }

    #[test]
    fn a_one_standing_straight_is_no_slash() {
        let (ink, w, h) = mask(&[
            "..#.....#.",
            ".##....##.",
            "..#...#.#.",
            "..#.....#.",
            "..#.....#.",
            "..#.....#.",
            "..#.....#.",
            ".###...###",
        ]);
        assert_eq!(Glyphs::find(&ink, w, h), None);
    }
}
