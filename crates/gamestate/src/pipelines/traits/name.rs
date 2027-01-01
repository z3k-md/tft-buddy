//! A trait's name, known by the picture it had when the OS engine last read it. The engine's
//! answer must be a trait of the set, a slip or two forgiven, and then it isn't asked again.

use std::sync::{Arc, LazyLock};

use buddy_vision::ocr::TextReader;
use image::{Rgba, RgbaImage};

use super::ink::Ink;
use crate::set;
use crate::text;

// Reference units: x from the cut's left edge, y from the row's middle.

/// A name's letters, top to bottom, and where the names of started and of active traits begin.
pub const NAME_Y: (i32, i32) = (-24, 5);
pub const STARTED_X: i32 = 70;
pub const ACTIVE_X: i32 = 102;
/// How wide a name can be, and the least room after one: words stand closer.
pub const NAME_W: i32 = 200;
const NAME_GAP: i32 = 16;
/// How much of it every name's dark plate reaches at least.
const PLATE_W: usize = 50;

/// How alike two pictures of one name are at least, and for a name the engine reads nothing in:
/// they blur in a small window.
const SAME: f32 = 0.9;
const MAYBE_SAME: f32 = 0.75;

/// A name as drawn.
#[derive(Debug, Clone, PartialEq)]
pub struct Drawing {
    w: usize,
    /// How much of each pixel is ink, row by row, and the sum of that squared.
    v: Vec<f32>,
    squares: f32,
}

impl Drawing {
    fn new(w: usize, v: Vec<f32>) -> Self {
        let squares = v.iter().map(|v| v * v).sum();
        Self { w, v, squares }
    }

    /// The name that begins about `x0` in the row at `y`, or `None` when there's no text.
    pub fn of(image: &RgbaImage, x0: i32, y: i32) -> Option<Self> {
        let (x, y) = ((x0, x0 + NAME_W), (y + NAME_Y.0, y + NAME_Y.1));
        let ink = Ink::by_first(image, x, y, PLATE_W)?;
        // Past the plate, scenery may be as bright as the letters, but all the way down.
        let inked = |&x: &i32| ink.column(x).any(|v| v > 0.5) && ink.column(x).any(|v| v < 0.35);
        // It begins at the same place in every row, and ends at the first wide gap.
        let from = (0..12).find(inked)?;
        let mut to = from;
        for x in (from..ink.w).filter(inked) {
            if x - to > NAME_GAP {
                break;
            }
            to = x;
        }
        let (from, w) = ((from - 1).max(0), to - from + 3);
        let places = (0..ink.h).flat_map(|y| (from..from + w).map(move |x| (x, y)));
        (w >= 20).then(|| Self::new(w as usize, places.map(|(x, y)| ink.at(x, y)).collect()))
    }

    /// Whether it stops short of the box's top and bottom, as letters do and scenery hardly ever.
    pub fn stands_clear(&self) -> bool {
        let rows = 2 * self.w;
        let edges = self.v[..rows].iter().chain(&self.v[self.v.len() - rows..]);
        edges.filter(|v| **v > 0.5).count() <= 2
    }

    fn h(&self) -> usize {
        self.v.len() / self.w
    }

    fn image(&self) -> RgbaImage {
        RgbaImage::from_fn(self.w as u32, self.h() as u32, |x, y| {
            let v = (self.v[y as usize * self.w + x as usize] * 255.0) as u8;
            Rgba([v, v, v, 255])
        })
    }

    fn from_image(image: &RgbaImage) -> Self {
        let ink = image.pixels().map(|p| f32::from(p.0[0]) / 255.0);
        Self::new(image.width() as usize, ink.collect())
    }

    /// How alike two are, 0 to 1.
    fn likeness(&self, other: &Self) -> f32 {
        if self.w.abs_diff(other.w) > 2 || self.h() != other.h() {
            return 0.0;
        }
        let rows = self.v.chunks(self.w).zip(other.v.chunks(other.w));
        let both: f32 = rows
            .flat_map(|(a, b)| a.iter().zip(b))
            .map(|(a, b)| a * b)
            .sum();
        both / (self.squares * other.squares).sqrt().max(1e-6)
    }
}

/// What a name says.
pub enum Name {
    Trait(&'static Listed),
    /// No trait of the set.
    Unknown,
    /// Nothing at all.
    Blank,
}

/// The names read so far, by what they look like. That holds across matches, so none is forgotten.
pub struct Names {
    ocr: Arc<dyn TextReader>,
    known: Vec<(Drawing, &'static Listed)>,
}

impl Names {
    pub fn new(ocr: Arc<dyn TextReader>) -> Self {
        // The one name the engine reads nothing in.
        let rnb = image::load_from_memory(include_bytes!("../../digits/trait_rnb.png"));
        let rnb = Drawing::from_image(&rnb.expect("the bundled picture").to_rgba8());
        let known = trait_named("R&B").map(|of| (rnb, of)).into_iter().collect();
        Self { ocr, known }
    }

    pub fn read(&mut self, name: &Drawing) -> Name {
        if let Some(of) = self.like(name, SAME) {
            return Name::Trait(of);
        }
        let read = text::read_text(self.ocr.as_ref(), &name.image(), 2.0);
        if read.is_empty() {
            // Not sure enough to know other pictures by.
            return self.like(name, MAYBE_SAME).map_or(Name::Blank, Name::Trait);
        }
        let Some(of) = trait_named(&read) else {
            return Name::Unknown;
        };
        self.known.push((name.clone(), of));
        Name::Trait(of)
    }

    /// The trait whose name is most like this picture, if any is at least so alike.
    fn like(&self, name: &Drawing, least: f32) -> Option<&'static Listed> {
        let known = self.known.iter().map(|(p, of)| (p.likeness(name), *of));
        let best = known.max_by(|a, b| a.0.total_cmp(&b.0))?;
        (best.0 >= least).then_some(best.1)
    }
}

/// A trait of the set as the list shows it.
#[derive(Debug, PartialEq)]
pub struct Listed {
    pub name: String,
    /// Its first tier.
    pub first: u8,
    /// Its name with the letters the engine mixes up made one.
    key: Vec<char>,
}

static TRAITS: LazyLock<Vec<Listed>> = LazyLock::new(|| {
    let listed = |t: &buddy_set::CatalogTrait| Listed {
        key: folded(&t.name),
        first: set::first_tier(t),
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
fn trait_named(read: &str) -> Option<&'static Listed> {
    let key = folded(read);
    let allowed = match key.len() {
        0..=3 => 0,
        4..=6 => 1,
        _ => 2,
    };
    let near = TRAITS.iter().map(|t| (text::edits(&key, &t.key), t));
    let mut near: Vec<_> = near.filter(|(slips, _)| *slips <= allowed).collect();
    near.sort_by_key(|(slips, _)| *slips);
    match near.as_slice() {
        [(_, only)] => Some(only),
        [(a, nearest), (b, _), ..] if a < b => Some(nearest),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Says;

    #[test]
    fn a_name_read_with_a_slip_is_still_its_trait_and_scenery_is_none() {
        let named = |read: &str| trait_named(read).map(|t| t.name.as_str());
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
    fn names_are_known_by_their_pictures() {
        let names = Names::new(Arc::new(Says("")));
        let (rnb, _) = &names.known[0];
        assert_eq!(names.like(rnb, SAME).map(|t| t.name.as_str()), Some("R&B"));
        let longer = Drawing::new(rnb.w + 5, vec![1.0; (rnb.w + 5) * rnb.h()]);
        assert_eq!(names.like(&longer, MAYBE_SAME), None);
    }
}
