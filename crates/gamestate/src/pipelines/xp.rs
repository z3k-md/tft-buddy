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
use crate::mask::{Component, Connect, bounds, components, with_room};
use crate::numbers;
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
        let (image, ink) = stretch(&cut.image);
        let line = Line::find(&ink, image.width(), image.height());
        let first = iter::once_with(|| text::read_text(self.ocr.as_ref(), &image, SCALES[0]));
        // Without a slash in the cut there is no XP to find: no more reads are spent on it.
        let more = line.iter().flat_map(|l| self.read_again(&image, &ink, l));
        // XP read only by putting the slash back, each waiting for another read to agree: a
        // stray mark read as a digit puts the slash in the wrong place.
        let mut restored: Vec<Xp> = Vec::new();
        let reads = first.chain(more).map(|raw| {
            let value = parse(&raw, line.as_ref()).and_then(|(xp, slash)| {
                let sure = slash == Slash::Read || restored.contains(&xp);
                restored.push(xp);
                sure.then_some(xp)
            });
            (raw, value)
        });
        Reading::Xp {
            xp: text::first_value(reads, text::first_seen),
        }
    }
}

impl XpPipeline {
    /// The reads after the first of a cut with a slash in it, each made as it's asked for.
    fn read_again<'a>(
        &'a self,
        image: &'a RgbaImage,
        ink: &[bool],
        line: &Line,
    ) -> impl Iterator<Item = String> + 'a {
        let ocr = self.ocr.as_ref();
        let [size, smaller, larger] = SCALES;
        // The slash's line alone, clear of anything else in the cut.
        let alone = crop(image, line.at);
        let (twice, copy) = twice(image, ink);
        let thrice = text::tile(&alone, 3, 5.0 / 3.0);
        let alone = iter::once_with(move || text::read_text(ocr, &alone, size));
        let rescaled = [smaller, larger]
            .into_iter()
            .map(move |scale| text::read_text(ocr, image, scale));
        let doubled = SCALES
            .into_iter()
            .map(move |scale| text::text_in(&text::read(ocr, &twice, scale), copy));
        // The first copy that reads.
        let tripled = [smaller, size].into_iter().map(move |scale| {
            let words = text::read(ocr, &thrice, scale);
            words.into_iter().next().map_or(String::new(), |w| w.text)
        });
        alone.chain(rescaled).chain(doubled).chain(tripled)
    }
}

/// Where the slash in a reading came from.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Slash {
    Read,
    /// Put where the glyphs have it.
    PutBack,
}

/// The XP in a reading, its slash put back if it has none.
fn parse(raw: &str, line: Option<&Line>) -> Option<(Xp, Slash)> {
    let mut chars: Vec<char> = raw.chars().filter(|c| !c.is_whitespace()).collect();
    let slash = if chars.contains(&'/') {
        Slash::Read
    } else {
        let Line { before, after, .. } = *line?;
        if chars.len() == before + 1 + after {
            // The slash read as a digit or letter.
            chars[before] = '/';
        } else if chars.len() == before + after {
            // The slash read as nothing.
            chars.insert(before, '/');
        }
        Slash::PutBack
    };
    let (current, needed) = numbers::fraction(&chars.iter().collect::<String>())?;
    (current < needed && needed <= 100).then_some((Xp { current, needed }, slash))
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

/// The line of glyphs the slash is on.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Line {
    /// How many come before the slash, and after it.
    before: usize,
    after: usize,
    /// Where they all are, with a little room around them.
    at: Px,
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

impl Line {
    /// The glyphs in an ink mask, if exactly one of them is a slash with glyphs either side.
    /// Ink running off the cut's edge is something else's (a panel's border, another line), and
    /// only glyphs on the slash's line count.
    fn find(ink: &[bool], w: u32, h: u32) -> Option<Line> {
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
        let line: Vec<&Component> = glyphs
            .iter()
            .copied()
            .filter(|b| b.y1.abs_diff(slash.y1) <= slack)
            .collect();
        // Twice where a glyph's middle is.
        let middle = |b: &Component| b.x0 + b.x1;
        let before = line.iter().filter(|b| middle(b) < middle(slash)).count();
        let after = line.iter().filter(|b| middle(b) > middle(slash)).count();
        let at = with_room(bounds(line)?, slash.h() / 4, w, h);
        (before > 0 && after > 0).then_some(Line { before, after, at })
    }
}

/// The cut's inked columns laid out twice with a gap between, and where the first copy sits.
fn twice(image: &RgbaImage, ink: &[bool]) -> (RgbaImage, Px) {
    let (w, h) = image.dimensions();
    let inked = |x: u32| (0..h).any(|y| ink[(y * w + x) as usize]);
    let left = (0..w).find(|&x| inked(x)).unwrap_or(0);
    let right = (0..w).rfind(|&x| inked(x)).map_or(w, |x| x + 1);
    let columns = Px {
        x: left,
        y: 0,
        w: right - left,
        h,
    };
    let columns = with_room(columns, h / 4, w, h);
    let once = crop(image, columns);
    let first = Px {
        x: 0,
        y: 0,
        w: columns.w + h / 2,
        h,
    };
    (text::tile(&once, 2, 1.0), first)
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use buddy_vision::VisionError;
    use buddy_vision::ocr::OcrLine;

    use super::*;
    use crate::cut::CutMeta;
    use crate::testing::{grid, one_word};

    fn xp(current: u32, needed: u32) -> Option<Xp> {
        Some(Xp { current, needed })
    }

    const AROUND: Line = Line {
        before: 1,
        after: 1,
        at: Px {
            x: 0,
            y: 0,
            w: 0,
            h: 0,
        },
    };

    fn parse(raw: &str, line: Option<&Line>) -> Option<Xp> {
        Some(super::parse(raw, line)?.0)
    }

    fn around(line: Option<Line>) -> Option<(usize, usize)> {
        line.map(|l| (l.before, l.after))
    }

    #[test]
    fn a_slash_read_as_a_one_is_put_back() {
        assert_eq!(parse("416", Some(&AROUND)), xp(4, 6));
        let wide = Line { after: 2, ..AROUND };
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

    /// A mask drawn in rows, set in a blank pixel's margin.
    fn mask(rows: &[&str]) -> (Vec<bool>, u32, u32) {
        let blank = ".".repeat(rows[0].len() + 2);
        let mut margined = vec![blank.clone()];
        margined.extend(rows.iter().map(|r| format!(".{r}.")));
        margined.push(blank);
        grid(&margined.iter().map(String::as_str).collect::<Vec<_>>())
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
        assert_eq!(around(Line::find(&ink, w, h)), Some((1, 1)));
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
        assert_eq!(around(Line::find(&ink, w, h)), Some((1, 1)));
        // A bar running off the cut's edge isn't a glyph, though it's as tall as one.
        for y in 0..8 {
            ink[(y * w + w - 1) as usize] = true;
        }
        assert_eq!(around(Line::find(&ink, w, h)), Some((1, 1)));
    }

    /// An engine that reads one text after another, and says no more.
    struct Reads(Mutex<Vec<&'static str>>);

    impl TextReader for Reads {
        fn read(&self, image: &RgbaImage) -> Result<Vec<OcrLine>, VisionError> {
            let next = self.0.lock().unwrap().pop().unwrap_or_default();
            Ok(one_word(next, image))
        }
    }

    #[test]
    fn a_slash_put_back_waits_for_another_read_to_agree() {
        let (ink, w, h) = mask(&[
            ".##.....#..###.",
            "#..#....#..#...",
            "#..#...#...#...",
            "#..#...#...###.",
            "#..#..#....#.#.",
            "#..#..#....#.#.",
            "#..#.#.....#.#.",
            ".##..#.....###.",
        ]);
        let image = RgbaImage::from_fn(w, h, |x, y| {
            let v = if ink[(y * w + x) as usize] { 250 } else { 20 };
            Rgba([v, v, v, 255])
        });
        let read = |reads: &[&'static str]| {
            let reads = reads.iter().rev().copied().collect();
            let ocr = Arc::new(Reads(Mutex::new(reads)));
            let meta = CutMeta {
                region: Region::Xp,
                t_ms: 0,
                frame_width: 3440,
                frame_height: 1440,
                hud_dx: 0.0,
                x: 0,
                y: 0,
            };
            let image = image.clone();
            match (XpPipeline { ocr }).read(&Cut { image, meta }) {
                Reading::Xp { xp } => xp.and_then(|f| f.value),
                other => panic!("{other:?}"),
            }
        };
        assert_eq!(read(&["0/6"]), xp(0, 6));
        assert_eq!(read(&["016"]), None);
        assert_eq!(read(&["016", "018", "016"]), xp(0, 6));
        assert_eq!(read(&["016", "018", "0/8"]), xp(0, 8));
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
        assert_eq!(Line::find(&ink, w, h), None);
    }
}
