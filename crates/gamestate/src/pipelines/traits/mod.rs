//! The trait list down the left edge: which traits the player's board has, and how many
//! champions of each.
//!
//! A row is an active trait, its count in a box of its own left of the name, or one that's only
//! started, its count under the name before a slash ("1 / 3"). K/DA counts stars, not champions.
//! Nine rows fit; a badge under them says how many more traits there are.
//!
//! The list is drawn in the window's own pixels with one font, so most of it is read by its
//! pictures: a count by its digits' ([`count`]), and a name by the one it had before ([`name`]).
//!
//! A tooltip often lies over some rows. One whose name or count can't be read is kept as unread
//! ([`TraitRow::name`]): the rows around it say nothing about it, and a list with one isn't the
//! whole list.

mod count;
mod ink;
mod name;

use std::sync::Arc;

use buddy_vision::ocr::TextReader;
use image::RgbaImage;

use crate::cut::{Cut, Region};
use crate::layout::{TRAIT_FIRST_Y, TRAIT_PITCH, TRAIT_ROWS, TRAITS};
use crate::panel;
use crate::pipeline::Pipeline;
use crate::state::{Reading, TraitRow, TraitsRead};
use name::{Drawing, Name, Names};

/// Where a tooltip over a row shows, and the least share of it in the tooltips' shade. Reference
/// units, x from the cut's left edge and y from the row's middle.
const COVER_X: (u32, u32) = (110, 230);
const COVER_Y: (i32, i32) = (-24, 24);
const MIN_COVER: f32 = 0.6;

pub struct TraitsPipeline {
    names: Names,
}

impl TraitsPipeline {
    pub fn new(ocr: Arc<dyn TextReader>) -> Self {
        Self {
            names: Names::new(ocr),
        }
    }
}

impl Pipeline for TraitsPipeline {
    fn region(&self) -> Region {
        Region::Traits
    }

    fn read(&mut self, cut: &Cut) -> Reading {
        let image = cut.in_units();
        let rows: Vec<Option<TraitRow>> = (0..TRAIT_ROWS)
            .map(|i| {
                let covered = || covered(&image, middle(i)).then(TraitRow::hidden);
                self.row(&image, middle(i)).or_else(covered)
            })
            .collect();
        // Rows have no gaps between them, so nothing where one follows is a covered one.
        let end = rows.iter().rposition(Option::is_some).map_or(0, |i| i + 1);
        let shown = rows.into_iter().take(end);
        let rows: Vec<TraitRow> = shown
            .map(|row| row.unwrap_or_else(TraitRow::hidden))
            .collect();
        // A badge under a short list says it's the rest of a longer one.
        let more = count::more(&image, middle(TRAIT_ROWS));
        let more = more.filter(|&n| n == 0 || rows.len() == TRAIT_ROWS);
        let any = rows.iter().any(|r| r.name.is_some());
        Reading::Traits {
            traits: any.then_some(TraitsRead { rows, more }),
        }
    }
}

impl TraitsPipeline {
    /// The row whose middle is at `y`, or `None` when there's no text.
    fn row(&mut self, image: &RgbaImage, y: i32) -> Option<TraitRow> {
        let active = count::is_boxed(image, y);
        let x = if active {
            name::ACTIVE_X
        } else {
            name::STARTED_X
        };
        let name = Drawing::of(image, x, y)?;
        let of = match self.names.read(&name) {
            Name::Trait(of) => of,
            // Scenery.
            Name::Blank if !name.stands_clear() => return None,
            Name::Blank | Name::Unknown => return Some(TraitRow::hidden()),
        };
        let count = if active {
            count::boxed(image, y)
        } else {
            count::started(image, y, of.first)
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

/// Whether a tooltip lies where the row at `y` would be: its shade fills it, where a list that has
/// ended shows scenery.
fn covered(image: &RgbaImage, y: i32) -> bool {
    let (x0, x1) = COVER_X;
    let (y0, y1) = ((y + COVER_Y.0) as u32, (y + COVER_Y.1) as u32);
    panel::share(image.into(), x0, y0, x1, y1) >= MIN_COVER
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use buddy_vision::VisionError;
    use buddy_vision::ocr::OcrLine;

    use image::{Rgba, imageops};

    use super::*;
    use crate::testing::one_word;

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
            Ok(one_word(&self.says.lock().unwrap(), image))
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
        let (x, y) = (name::STARTED_X as u32, (middle(0) + name::NAME_Y.0) as u32);
        let h = (name::NAME_Y.1 - name::NAME_Y.0) as u32;
        let name = imageops::crop_imm(&cut.image, x, y, name::NAME_W as u32, h).to_image();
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
}
