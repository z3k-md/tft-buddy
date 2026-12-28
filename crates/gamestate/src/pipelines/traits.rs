//! The trait list down the left edge: which traits the player's board has, and how many
//! champions of each.
//!
//! A row is an active trait, its count in a box of its own left of the name, or one that's only
//! started, its count under the name before a slash ("1 / 3"). K/DA counts stars, not champions.
//! Nine rows fit; a badge under them says how many more traits there are.
//!
//! The list is drawn in the window's own pixels with one font, so most of it is read by its
//! pictures: a count by its digits' ([`Digits`]), and a name by the picture it had when the OS
//! engine last read it ([`Names`]). The engine is asked once for each name, and its answer must
//! be a trait of the set, a slip or two forgiven.
//!
//! A tooltip often lies over some rows. One whose name or count can't be read is kept as unread
//! ([`TraitRow::name`]): the rows around it say nothing about it, and a list with one isn't the
//! whole list.

use std::sync::{Arc, LazyLock};

use buddy_vision::ocr::TextReader;
use image::{Rgba, RgbaImage};

use crate::cut::{Cut, Region};
use crate::layout::{TRAIT_FIRST_Y, TRAIT_PITCH, TRAIT_ROWS, TRAITS};
use crate::mask::{Component, Connect, components};
use crate::pipeline::Pipeline;
use crate::pipelines::board::panel;
use crate::pixel::{Levels, darkest};
use crate::set;
use crate::state::{Reading, TraitRow, TraitsRead};
use crate::text;

// Where things are in a row, reference units: x from the cut's left edge, y from the row's
// middle.

/// A name's letters, top to bottom, and where the names of started and of active traits begin.
const NAME_Y: (i32, i32) = (-24, 5);
const NAME_X: (i32, i32) = (70, 102);
/// How wide a name can be, and the least room after one: words stand closer.
const NAME_W: i32 = 200;
const NAME_GAP: i32 = 16;
/// How much of it every name's dark plate reaches at least.
const PLATE_W: i32 = 50;
/// An active trait's count.
const COUNT_X: (i32, i32) = (67, 96);
const COUNT_Y: (i32, i32) = (-13, 13);
/// Between it and the name, where a started trait's name has letters.
const BETWEEN_X: (i32, i32) = (97, 102);
/// A started trait's count: the first digit under its name.
const STARTED_X: (i32, i32) = (70, 84);
const STARTED_Y: (i32, i32) = (8, 26);
/// The number in the badge, from the middle of the row that would come next.
const MORE_X: (i32, i32) = (12, 34);
const MORE_Y: (i32, i32) = (-20, 4);
/// The badge, and the least share of it in its shade, which is the tooltips'.
const BADGE_X: (u32, u32) = (38, 54);
const MIN_BADGE: f32 = 0.4;

/// Where a tooltip over a row shows, and the least share of it in the tooltips' shade.
const COVER_X: (u32, u32) = (110, 230);
const COVER_Y: (i32, i32) = (-24, 24);
const MIN_COVER: f32 = 0.6;

/// The least that ink stands out from what's behind it, in levels of its darkest channel.
const MIN_CONTRAST: f32 = 40.0;

pub struct TraitsPipeline {
    ocr: Arc<dyn TextReader>,
    names: Names,
}

impl TraitsPipeline {
    pub fn new(ocr: Arc<dyn TextReader>) -> Self {
        Self {
            ocr,
            names: Names::seeded(),
        }
    }
}

impl Pipeline for TraitsPipeline {
    fn region(&self) -> Region {
        Region::Traits
    }

    fn read(&mut self, cut: &Cut) -> Reading {
        let image = cut.in_units();
        let mut rows: Vec<TraitRow> = (0..TRAIT_ROWS)
            .map(|i| {
                let y = middle(i);
                self.row(&image, y)
                    .or_else(|| covered(&image, y).then(TraitRow::hidden))
            })
            // Rows have no gaps between them, so nothing where one follows is a covered one.
            .rev()
            .skip_while(Option::is_none)
            .map(|row| row.unwrap_or_else(TraitRow::hidden))
            .collect();
        rows.reverse();
        // A badge under a short list says it's the rest of a longer one.
        let more = more(&image, middle(TRAIT_ROWS)).filter(|&n| n == 0 || rows.len() == TRAIT_ROWS);
        let any = rows.iter().any(|r| r.name.is_some());
        Reading::Traits {
            traits: any.then_some(TraitsRead { rows, more }),
        }
    }

    // What names look like holds across matches and runs, so there's nothing to forget.
}

impl TraitsPipeline {
    /// The row whose middle is at `y`, or `None` when there's none.
    fn row(&mut self, image: &RgbaImage, y: i32) -> Option<TraitRow> {
        let active = is_active(image, y);
        let x0 = if active { NAME_X.1 } else { NAME_X.0 };
        let name = Picture::of_name(image, x0, y)?;
        let mut scenery = false;
        let known = self.names.find(&name, SAME).or_else(|| {
            let read = text::read_text(self.ocr.as_ref(), &name.drawn(), 2.0);
            scenery = read.is_empty() && !covered(image, y) && !name.stands_clear();
            if read.is_empty() {
                // Not sure enough to know other pictures by.
                return self.names.find(&name, MAYBE_SAME);
            }
            let at = trait_named(&read)?;
            self.names.0.push((name, at));
            Some(at)
        });
        let Some(at) = known else {
            return (!scenery).then(TraitRow::hidden);
        };
        let of = &TRAIT_LIST[at];
        let count = if active {
            count(image, y)
        } else {
            started(image, y, of.first)
        };
        // An active trait has reached its first tier, and a started one hasn't.
        let count = count.filter(|&n| active == (n >= of.first));
        Some(count.map_or_else(TraitRow::hidden, |count| TraitRow {
            name: Some(of.name.clone()),
            count,
            active,
        }))
    }
}

/// Where row `i`'s middle is, from the cut's top.
fn middle(i: usize) -> i32 {
    (TRAIT_FIRST_Y - TRAITS.y + TRAIT_PITCH * i as f32).round() as i32
}

/// The trait list's text in a box of the image, as how much of each pixel is ink: 0 to 1. `None`
/// when nothing in the box stands out.
struct Ink {
    w: i32,
    h: i32,
    v: Vec<f32>,
}

impl Ink {
    fn of(image: &RgbaImage, x: (i32, i32), y: (i32, i32)) -> Option<Self> {
        Self::by_first(image, x, y, i32::MAX)
    }

    /// The same, with what's ink and what isn't told by the box's first columns alone.
    fn by_first(
        image: &RgbaImage,
        (x0, x1): (i32, i32),
        (y0, y1): (i32, i32),
        columns: i32,
    ) -> Option<Self> {
        let (w, h) = (image.width() as i32, image.height() as i32);
        let (x1, y1) = (x1.min(w), y1.min(h));
        if x0 < 0 || y0 < 0 || x0 >= x1 || y0 >= y1 {
            return None;
        }
        let at = |x: i32, y: i32| darkest(image.get_pixel(x as u32, y as u32));
        let raw: Vec<u8> = (y0..y1)
            .flat_map(|y| (x0..x1).map(move |x| at(x, y)))
            .collect();
        let first = raw.chunks((x1 - x0) as usize);
        let first = first.flat_map(|row| row.iter().take(columns as usize).copied());
        let levels = Levels::new(first)?;
        let lo = f32::from(levels.median());
        // The brightest few pixels: a digit's strokes are few, too.
        let hi = f32::from(levels.from_top(levels.len() / 60));
        (hi - lo >= MIN_CONTRAST).then(|| Ink {
            w: x1 - x0,
            h: y1 - y0,
            v: raw
                .iter()
                .map(|&v| ((f32::from(v) - lo) / (hi - lo)).clamp(0.0, 1.0))
                .collect(),
        })
    }

    fn at(&self, x: i32, y: i32) -> f32 {
        if x < 0 || y < 0 || x >= self.w || y >= self.h {
            return 0.0;
        }
        self.v[(y * self.w + x) as usize]
    }

    fn blobs(&self) -> Vec<Component> {
        let mut blobs = components(self.w as u32, self.h as u32, Connect::Eight, |i| {
            self.v[i] > 0.5
        });
        blobs.sort_by_key(|b| b.x0);
        blobs
    }
}

/// Whether the row at `y` has a count box: a digit in it, and room between it and the name.
fn is_active(image: &RgbaImage, y: i32) -> bool {
    let Some(ink) = Ink::of(
        image,
        (COUNT_X.0, BETWEEN_X.1 + 40),
        (y + NAME_Y.0, y + STARTED_Y.1),
    ) else {
        return false;
    };
    let any = |from: i32, to: i32| {
        (from - COUNT_X.0..to - COUNT_X.0).any(|x| (0..ink.h).any(|y| ink.at(x, y) > 0.5))
    };
    any(COUNT_X.0, COUNT_X.1) && !any(BETWEEN_X.0, BETWEEN_X.1)
}

/// Whether a tooltip lies where the row at `y` would be: its shade fills it, where a list that has
/// ended shows scenery.
fn covered(image: &RgbaImage, y: i32) -> bool {
    let (x0, x1) = COVER_X;
    let (y0, y1) = ((y + COVER_Y.0).max(0) as u32, (y + COVER_Y.1).max(0) as u32);
    panel::share(image, x0, y0, x1, y1) >= MIN_COVER
}

/// The count in an active row's box.
fn count(image: &RgbaImage, y: i32) -> Option<u8> {
    let ink = Ink::of(image, COUNT_X, (y + COUNT_Y.0, y + COUNT_Y.1))?;
    ACTIVE.number(&ink)
}

/// The count of a trait that's started: short of its first tier, so next to nothing to choose
/// from.
fn started(image: &RgbaImage, y: i32, first: u8) -> Option<u8> {
    let ink = Ink::of(image, STARTED_X, (y + STARTED_Y.0, y + STARTED_Y.1))?;
    let blob = ink.blobs().into_iter().find(|b| b.h() >= 9)?;
    match (first, blob.w()) {
        (_, ..=4) => Some(1),
        (3.., 6..=11) => Some(2),
        _ => None,
    }
}

/// How many more traits the badge says there are: none without it, `None` when it can't be read.
fn more(image: &RgbaImage, y: i32) -> Option<u8> {
    let (y0, y1) = (y + MORE_Y.0, y + MORE_Y.1);
    let shade = panel::share(image, BADGE_X.0, y0 as u32, BADGE_X.1, y1 as u32);
    if shade < MIN_BADGE {
        return Some(0);
    }
    MORE.number(&Ink::of(image, MORE_X, (y0, y1))?)
        .filter(|&n| n > 0)
}

/// One font's digits.
struct Digits(Vec<(u8, Shape)>);

/// A digit's picture whatever its size: its ink scaled to one height, in the middle of a box.
type Shape = [f32; SHAPE.0 * SHAPE.1];
const SHAPE: (usize, usize) = (12, 14);
/// How well a digit must fit its picture, and how much better than any other digit's.
const MIN_FIT: f32 = 0.8;
const MIN_LEAD: f32 = 0.06;
/// The least height of a digit, reference units.
const MIN_DIGIT_H: u32 = 11;

static ACTIVE: LazyLock<Digits> =
    LazyLock::new(|| Digits::parse(include_str!("../digits/traits.txt")));
static MORE: LazyLock<Digits> =
    LazyLock::new(|| Digits::parse(include_str!("../digits/traits_more.txt")));

impl Digits {
    /// Blocks of a digit and the rows of its picture, in hexadecimal.
    fn parse(text: &str) -> Self {
        let blocks = text.split("\n\n").filter_map(|block| {
            let (digit, rows) = block.trim().split_once('\n')?;
            let mut shape = [0.0; SHAPE.0 * SHAPE.1];
            let v = rows.lines().flat_map(str::chars);
            for (to, c) in shape.iter_mut().zip(v) {
                *to = c.to_digit(16).unwrap_or(0) as f32 / 15.0;
            }
            Some((digit.trim().parse().ok()?, shape))
        });
        Digits(blocks.collect())
    }

    /// The number the ink's blobs spell, all of them digits.
    fn number(&self, ink: &Ink) -> Option<u8> {
        let blobs = digit_blobs(ink);
        if blobs.is_empty() || blobs.len() > 2 {
            return None;
        }
        blobs
            .iter()
            .try_fold(0, |n, b| Some(n * 10 + self.digit(&shape(ink, b))?))
    }

    fn digit(&self, shape: &Shape) -> Option<u8> {
        let mut fits: Vec<(f32, u8)> = self.0.iter().map(|(d, s)| (alike(s, shape), *d)).collect();
        fits.sort_by(|a, b| b.0.total_cmp(&a.0));
        let (fit, digit) = *fits.first()?;
        let next = fits.iter().find(|f| f.1 != digit).map_or(0.0, |f| f.0);
        (fit >= MIN_FIT && fit - next >= MIN_LEAD).then_some(digit)
    }
}

fn digit_blobs(ink: &Ink) -> Vec<Component> {
    let mut blobs = ink.blobs();
    blobs.retain(|b| b.h() >= MIN_DIGIT_H);
    blobs
}

fn shape(ink: &Ink, b: &Component) -> Shape {
    let (w, h) = SHAPE;
    let step = b.h() as f32 / h as f32;
    let left = (b.x0 + b.x1 + 1) as f32 / 2.0 - w as f32 / 2.0 * step;
    std::array::from_fn(|i| {
        let (x, y) = (
            left + ((i % w) as f32 + 0.5) * step - 0.5,
            b.y0 as f32 + ((i / w) as f32 + 0.5) * step - 0.5,
        );
        let (fx, fy) = (x.floor(), y.floor());
        let (dx, dy) = (x - fx, y - fy);
        let at = |i: i32, j: i32| ink.at(fx as i32 + i, fy as i32 + j);
        (at(0, 0) * (1.0 - dx) + at(1, 0) * dx) * (1.0 - dy)
            + (at(0, 1) * (1.0 - dx) + at(1, 1) * dx) * dy
    })
}

/// Two pictures' correlation: 1 for the same one, whatever its brightness.
fn alike(a: &Shape, b: &Shape) -> f32 {
    let n = a.len() as f32;
    let mean = |s: &Shape| s.iter().sum::<f32>() / n;
    let (ma, mb) = (mean(a), mean(b));
    let sum = |f: &dyn Fn(f32, f32) -> f32| -> f32 {
        a.iter().zip(b).map(|(x, y)| f(x - ma, y - mb)).sum()
    };
    sum(&|x, y| x * y) / (sum(&|x, _| x * x) * sum(&|_, y| y * y)).sqrt().max(1e-6)
}

/// How alike two pictures of one name are at least, and for a name the engine reads nothing in:
/// they blur in a small window.
const SAME: f32 = 0.9;
const MAYBE_SAME: f32 = 0.75;

/// A name as drawn.
#[derive(Debug, Clone, PartialEq)]
struct Picture {
    w: i32,
    h: i32,
    v: Vec<f32>,
}

impl Picture {
    /// The name that begins about `x0` in the row at `y`, or `None` when there's no text.
    fn of_name(image: &RgbaImage, x0: i32, y: i32) -> Option<Self> {
        let (x, y) = ((x0, x0 + NAME_W), (y + NAME_Y.0, y + NAME_Y.1));
        let ink = Ink::by_first(image, x, y, PLATE_W)?;
        // Past the plate, scenery may be as bright as the letters, but all the way down.
        let inked = |x: i32| {
            let column = || (0..ink.h).map(|y| ink.at(x, y));
            column().any(|v| v > 0.5) && column().any(|v| v < 0.35)
        };
        // It begins at the same place in every row, and ends at the first wide gap.
        let from = (0..12).find(|&x| inked(x))?;
        let mut to = from;
        for x in from..ink.w {
            if inked(x) {
                to = x;
            } else if x - to >= NAME_GAP {
                break;
            }
        }
        let (from, w) = ((from - 1).max(0), to - from + 3);
        (w >= 20).then(|| Picture {
            w,
            h: ink.h,
            v: (0..ink.h)
                .flat_map(|y| (0..w).map(move |x| (x, y)))
                .map(|(x, y)| ink.at(from + x, y))
                .collect(),
        })
    }

    /// Whether it stops short of the box's top and bottom, as letters do and scenery hardly ever.
    fn stands_clear(&self) -> bool {
        let w = self.w as usize;
        let edges = self.v[..2 * w]
            .iter()
            .chain(&self.v[self.v.len() - 2 * w..]);
        edges.filter(|v| **v > 0.5).count() <= 2
    }

    fn drawn(&self) -> RgbaImage {
        RgbaImage::from_fn(self.w as u32, self.h as u32, |x, y| {
            let v = (self.v[(y as i32 * self.w + x as i32) as usize] * 255.0) as u8;
            Rgba([v, v, v, 255])
        })
    }

    fn from_drawn(image: &RgbaImage) -> Self {
        Picture {
            w: image.width() as i32,
            h: image.height() as i32,
            v: image.pixels().map(|p| f32::from(p.0[0]) / 255.0).collect(),
        }
    }

    /// How alike two pictures are, 0 to 1.
    fn likeness(&self, other: &Picture) -> f32 {
        if (self.w - other.w).abs() > 2 || self.h != other.h {
            return 0.0;
        }
        let at = |p: &Picture, x: i32, y: i32| {
            if x < p.w {
                p.v[(y * p.w + x) as usize]
            } else {
                0.0
            }
        };
        let (mut both, mut a, mut b) = (0.0, 0.0, 0.0);
        for y in 0..self.h {
            for x in 0..self.w.max(other.w) {
                let (p, q) = (at(self, x, y), at(other, x, y));
                both += p * q;
                a += p * p;
                b += q * q;
            }
        }
        both / (a * b).sqrt().max(1e-6)
    }
}

/// The names read so far, by what they look like, each a place in [`TRAIT_LIST`].
struct Names(Vec<(Picture, usize)>);

impl Names {
    /// With the one name the engine reads nothing in.
    fn seeded() -> Self {
        let rnb = image::load_from_memory(include_bytes!("../digits/trait_rnb.png"));
        let at = trait_named("R&B");
        Names(
            rnb.ok()
                .zip(at)
                .map(|(p, at)| (Picture::from_drawn(&p.to_rgba8()), at))
                .into_iter()
                .collect(),
        )
    }

    /// The name most like this picture, if any is at least so alike.
    fn find(&self, name: &Picture, least: f32) -> Option<usize> {
        let known = self.0.iter().map(|(p, at)| (p.likeness(name), *at));
        let best = known.max_by(|a, b| a.0.total_cmp(&b.0))?;
        (best.0 >= least).then_some(best.1)
    }
}

/// A trait of the set as the list shows it.
struct Listed {
    name: String,
    /// It with the letters the engine mixes up made one.
    key: Vec<char>,
    /// Its first tier.
    first: u8,
}

static TRAIT_LIST: LazyLock<Vec<Listed>> = LazyLock::new(|| {
    let listed = |t: &buddy_planner::CatalogTrait| Listed {
        key: folded(&t.name),
        first: t.breakpoints.first().map_or(1, |&n| n as u8),
        name: t.name.clone(),
    };
    set::catalog().traits.iter().map(listed).collect()
});

/// A name's letters and digits, with a capital I, an l and a 1 all one.
fn folded(name: &str) -> Vec<char> {
    let letters = name.chars().filter(|c| c.is_alphanumeric());
    let one = |c: char| if matches!(c, 'i' | '1') { 'l' } else { c };
    letters.flat_map(char::to_lowercase).map(one).collect()
}

/// The one trait whose name this is, a slip or two forgiven in a long one.
fn trait_named(read: &str) -> Option<usize> {
    let key = folded(read);
    let allowed = match key.len() {
        0..=3 => 0,
        4..=6 => 1,
        _ => 2,
    };
    let mut near = (0..TRAIT_LIST.len())
        .map(|i| (text::edits(&key, &TRAIT_LIST[i].key), i))
        .filter(|(n, _)| *n <= allowed)
        .collect::<Vec<_>>();
    near.sort();
    match near.as_slice() {
        [(_, i)] => Some(*i),
        [(a, i), (b, _), ..] if a < b => Some(*i),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use buddy_vision::VisionError;
    use buddy_vision::ocr::{OcrLine, OcrWord};

    use image::imageops;

    use super::*;

    /// An engine that reads what it's told to, and counts how often it's asked.
    #[derive(Default)]
    struct Told {
        says: Mutex<&'static str>,
        asked: Mutex<usize>,
    }

    impl Told {
        fn say(&self, name: &'static str) {
            *self.says.lock().unwrap() = name;
        }

        /// How often it has been asked since this was last called.
        fn asked(&self) -> usize {
            std::mem::take(&mut *self.asked.lock().unwrap())
        }
    }

    impl TextReader for Told {
        fn read(&self, image: &RgbaImage) -> Result<Vec<OcrLine>, VisionError> {
            *self.asked.lock().unwrap() += 1;
            Ok(vec![OcrLine {
                words: vec![OcrWord {
                    text: (*self.says.lock().unwrap()).into(),
                    x: 0.0,
                    y: 0.0,
                    w: image.width() as f32,
                    h: image.height() as f32,
                }],
            }])
        }
    }

    /// A pipeline that has read nothing yet, and its engine.
    fn new() -> (TraitsPipeline, Arc<Told>) {
        let engine = Arc::new(Told::default());
        (TraitsPipeline::new(engine.clone()), engine)
    }

    /// A list of one trait, "Trickshot 1", off a real cut, when there are any (`buddy_cases`).
    fn trickshot() -> Option<Cut> {
        let case = buddy_cases::dir("cases")?.join("traits/1796668366098.png");
        let (mut cut, _) = Cut::load(&case).unwrap();
        let end = (middle(0) + middle(1)) as u32 / 2;
        for (_, _, p) in cut.image.enumerate_pixels_mut().filter(|p| p.1 >= end) {
            *p = Rgba([0, 0, 0, 255]);
        }
        Some(cut)
    }

    /// The names in the list.
    fn names(p: &mut TraitsPipeline, cut: &Cut) -> Vec<String> {
        match p.read(cut) {
            Reading::Traits { traits } => traits
                .into_iter()
                .flat_map(|t| t.rows)
                .filter_map(|r| r.name)
                .collect(),
            r => panic!("{r:?}"),
        }
    }

    #[test]
    fn a_name_is_asked_for_once() {
        let (mut p, engine) = new();
        let Some(cut) = trickshot() else {
            return;
        };
        engine.say("Trickshot");
        assert_eq!(names(&mut p, &cut), ["Trickshot"]);
        assert_eq!(engine.asked(), 1);
        engine.say("");
        assert_eq!(names(&mut p, &cut), ["Trickshot"]);
        assert_eq!(engine.asked(), 0);
    }

    #[test]
    fn a_name_matched_unsurely_is_not_known_by_that_picture() {
        let (mut p, engine) = new();
        let Some(cut) = trickshot() else {
            return;
        };
        engine.say("Trickshot");
        names(&mut p, &cut);
        assert_eq!(engine.asked(), 1);
        // Blurred too much for the engine, and to be surely the same.
        let Some(mut blurred) = trickshot() else {
            return;
        };
        let (x, y) = (NAME_X.0 as u32, (middle(0) + NAME_Y.0) as u32);
        let h = (NAME_Y.1 - NAME_Y.0) as u32;
        let name = imageops::crop_imm(&cut.image, x, y, NAME_W as u32, h).to_image();
        let name = imageops::blur(&name, 1.3);
        imageops::replace(&mut blurred.image, &name, x.into(), y.into());
        engine.say("");
        for _ in 0..2 {
            assert_eq!(names(&mut p, &blurred), ["Trickshot"]);
            assert_eq!(engine.asked(), 1);
        }
    }

    #[test]
    fn a_name_read_as_nothing_is_asked_for_again() {
        let (mut p, engine) = new();
        let Some(cut) = trickshot() else {
            return;
        };
        assert!(names(&mut p, &cut).is_empty());
        assert_eq!(engine.asked(), 1);
        engine.say("Trickshot");
        assert_eq!(names(&mut p, &cut), ["Trickshot"]);
        assert_eq!(engine.asked(), 1);
    }

    #[test]
    fn a_name_read_with_a_slip_is_still_its_trait_and_scenery_is_none() {
        let named = |read: &str| trait_named(read).map(|i| TRAIT_LIST[i].name.as_str());
        assert_eq!(named("K/DA"), Some("K/DA"));
        assert_eq!(named("KIDA"), Some("K/DA"));
        assert_eq!(named("lonic Spark"), Some("Ionic Spark"));
        assert_eq!(named("True Damage 1"), Some("True Damage"));
        assert_eq!(named("IIIbeats"), Some("Illbeats"));
        for scenery in ["", "Il", "Rack n roll", "Each round:"] {
            assert_eq!(named(scenery), None, "{scenery}");
        }
    }

    #[test]
    fn every_digit_reads_as_itself() {
        for (font, digits) in [(&*ACTIVE, 0..=9), (&*MORE, 1..=7)] {
            let have: Vec<u8> = font.0.iter().map(|(d, _)| *d).collect();
            assert_eq!(have, digits.collect::<Vec<u8>>());
            for (digit, shape) in &font.0 {
                assert_eq!(font.digit(shape), Some(*digit));
            }
        }
        // The badge's font has no picture of these, so they must stay unread.
        for (digit, shape) in ACTIVE.0.iter().filter(|(d, _)| [0, 8, 9].contains(d)) {
            assert_eq!(MORE.digit(shape), None, "{digit}");
        }
    }

    #[test]
    fn names_are_known_by_their_pictures() {
        let names = Names::seeded();
        let (rnb, at) = &names.0[0];
        assert_eq!(TRAIT_LIST[*at].name, "R&B");
        assert_eq!(names.find(rnb, SAME), Some(*at));
        let mut longer = rnb.clone();
        longer.w += 5;
        longer.v = vec![1.0; (longer.w * longer.h) as usize];
        assert_eq!(names.find(&longer, MAYBE_SAME), None);
    }
}
