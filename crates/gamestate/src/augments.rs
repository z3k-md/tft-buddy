//! The set's augments and their icons, as the pipeline that reads them knows them
//! (`pipelines/augments.rs`): `augments.json` lists them and `augments.bin` holds the icons' pictures,
//! both written by `bun scripts/augments.ts` ([`Pack::build`] draws the pictures).
//!
//! Many augments share an icon with their stronger version ("The Trait Tree" and "The Trait
//! Tree+"). The game offers each version in some of its rounds only, so the round it was picked in
//! mostly says which it is ([`Icon::at`]).

use std::sync::LazyLock;

use buddy_vision::wide;
use image::imageops::{self, FilterType};
use image::{Rgba, RgbaImage};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::pixel::luma;
use crate::state::Stage;

/// The rounds the game offers augments in.
pub const PICKS: [Stage; 3] = [
    Stage { stage: 2, round: 1 },
    Stage { stage: 3, round: 2 },
    Stage { stage: 4, round: 2 },
];

/// A picture's side, reference units: the middle of an icon, clear of the edges of its cell.
pub const SIDE: u32 = 47;
/// The side of a whole icon as the game draws it, reference units. Its cell cuts its edges off.
const DRAWN: f32 = 58.5;
/// The plate behind the icons.
pub const PLATE: [u8; 3] = [30, 30, 28];
/// How bright an icon's ink is at least, and the fewest pixels of it an icon has.
const INK: f32 = 90.0;
const MIN_INK: usize = 60;
/// How alike two icons' pictures are when they're the same picture.
const SAME: f32 = 0.99;

/// How rare an augment is: the colour its icon is drawn in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum Tier {
    Silver,
    Gold,
    Prismatic,
}

/// One augment.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Info {
    pub id: String,
    pub name: String,
    pub tier: Tier,
    /// The rounds it's offered in; empty for one that's only ever given.
    pub rounds: Vec<Stage>,
}

/// An icon and the augments drawn with it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Icon {
    /// The colour it's drawn in: its augments' tier, but for a few the game draws in another's.
    pub colour: Tier,
    /// The shortest name first: the plain version of an augment that has a stronger one.
    pub augments: Vec<Info>,
}

impl Icon {
    /// What to call it when which of its augments it is isn't known.
    pub fn name(&self) -> &str {
        &self.augments[0].name
    }

    /// The augments it can be when it was picked in `pick`: all of them when that isn't known, or
    /// when none is offered then.
    pub fn at(&self, pick: Option<Stage>) -> Vec<&Info> {
        let offered: Vec<&Info> = self
            .augments
            .iter()
            .filter(|a| pick.is_some_and(|p| a.rounds.contains(&p)))
            .collect();
        if offered.is_empty() {
            self.augments.iter().collect()
        } else {
            offered
        }
    }
}

/// The brightness of [`SIDE`]² pixels, less its mean and scaled to length 1, so two pictures'
/// product says how alike they are, 1 for the same.
#[derive(Debug, Clone, PartialEq)]
pub struct Picture(Vec<f32>);

impl Picture {
    /// `None` when it's all one shade.
    pub fn new(lumas: impl IntoIterator<Item = f32>) -> Option<Self> {
        let mut v: Vec<f32> = lumas.into_iter().collect();
        let mean = v.iter().sum::<f32>() / v.len().max(1) as f32;
        v.iter_mut().for_each(|x| *x -= mean);
        let length = v.iter().map(|x| x * x).sum::<f32>().sqrt();
        (length > 1.0).then(|| Self(v.into_iter().map(|x| x / length).collect()))
    }

    /// The picture at a corner of an image, if it's all inside.
    pub fn at(image: &RgbaImage, x: i32, y: i32) -> Option<Self> {
        let (x, y) = (u32::try_from(x).ok()?, u32::try_from(y).ok()?);
        if x + SIDE > image.width() || y + SIDE > image.height() {
            return None;
        }
        let rows = (y..y + SIDE).flat_map(|y| (x..x + SIDE).map(move |x| (x, y)));
        Self::new(rows.map(|(x, y)| luma(image.get_pixel(x, y))))
    }

    #[cfg(test)]
    pub fn values(&self) -> impl Iterator<Item = f32> {
        self.0.iter().copied()
    }

    pub fn likeness(&self, other: &Self) -> f32 {
        self.0.iter().zip(&other.0).map(|(a, b)| a * b).sum()
    }

    /// The best likeness to each of `others` of the pictures in `image` with their corner up to
    /// [`REACH`] from `(x, y)`, or `f32::MIN` where there are none.
    pub fn best_near(image: &RgbaImage, x: i32, y: i32, others: &[&Self]) -> Vec<f32> {
        let mut best = vec![f32::MIN; others.len()];
        let side = SIDE as i32;
        let (w, h) = (image.width() as i32, image.height() as i32);
        let inside = x >= REACH && x + REACH + side <= w;
        for dy in (-REACH..=REACH).filter(|dy| y + dy >= 0 && y + dy + side <= h) {
            if inside {
                raise_row(
                    image,
                    (x - REACH) as u32,
                    (y + dy) as u32,
                    &mut best,
                    others,
                );
                continue;
            }
            for moved in (-REACH..=REACH).filter_map(|dx| Self::at(image, x + dx, y + dy)) {
                for (best, other) in best.iter_mut().zip(others) {
                    *best = best.max(moved.likeness(other));
                }
            }
        }
        best
    }
}

/// How far from its place a picture is looked for, pixels, and how many places that is across.
const REACH: i32 = 3;
const ACROSS: usize = 2 * REACH as usize + 1;
/// One number for each picture of a [`Row`], and one to spare: the compiler works on four at a
/// time.
type Across = [f32; ACROSS + 1];

/// Pictures a pixel apart, side by side, worked out together: each as [`Picture::new`] does it.
struct Row {
    /// Each pixel of the pictures.
    pixels: Vec<Across>,
    /// Their lengths before they were scaled: one too short is no picture.
    length: Across,
}

wide! {
    /// Raises each of `best` to the best likeness to its one of `others` of the pictures whose
    /// corners are at `(x, y)` and right of it.
    fn raise_row(image: &RgbaImage, x: u32, y: u32, best: &mut [f32], others: &[&Picture]) {
        let row = Row::at(image, x, y);
        for (best, others) in best.chunks_mut(4).zip(others.chunks(4)) {
            row.raise(best, others);
        }
    }
}

impl Row {
    /// The pictures with their corners at `(x, y)` and the [`ACROSS`] - 1 pixels right of it.
    #[inline(always)]
    fn at(image: &RgbaImage, x: u32, y: u32) -> Self {
        let side = SIDE as usize;
        // The last of eight isn't a picture: it only fills up a register, and may be off the image.
        let wide = side + ACROSS;
        let mut lumas = Vec::with_capacity(side * wide);
        for y in y..y + SIDE {
            lumas.extend((x..x + wide as u32 - 1).map(|x| luma(image.get_pixel(x, y))));
            lumas.push(0.0);
        }
        let rows = lumas.chunks_exact(wide);
        let mut pixels: Vec<Across> = rows
            .flat_map(|row| row.array_windows::<8>().take(side).copied())
            .collect();
        let mut mean = Across::default();
        for p in &pixels {
            (0..8).for_each(|i| mean[i] += p[i]);
        }
        mean = mean.map(|sum| sum / pixels.len() as f32);
        let mut length = Across::default();
        for p in &mut pixels {
            for i in 0..8 {
                p[i] -= mean[i];
                length[i] += p[i] * p[i];
            }
        }
        length = length.map(f32::sqrt);
        for p in &mut pixels {
            (0..8).for_each(|i| p[i] /= length[i]);
        }
        Self { pixels, length }
    }

    /// Raises each of `best` to the best likeness of these pictures to its one of `others`, up to
    /// four of them.
    #[inline(always)]
    fn raise(&self, best: &mut [f32], others: &[&Picture]) {
        let mut like = [Across::default(); 4];
        let other = |k: usize| &others[k.min(others.len() - 1)].0[..self.pixels.len()];
        let (a, b, c, d) = (other(0), other(1), other(2), other(3));
        for (n, p) in self.pixels.iter().enumerate() {
            for (like, v) in like.iter_mut().zip([a[n], b[n], c[n], d[n]]) {
                (0..8).for_each(|i| like[i] += p[i] * v);
            }
        }
        for (best, like) in best.iter_mut().zip(like) {
            let pictures = like.iter().zip(&self.length).take(ACROSS);
            let likes = pictures.filter(|(_, length)| **length > 1.0);
            *best = likes.fold(*best, |best, (like, _)| best.max(*like));
        }
    }
}

/// The colour of an icon's ink, or `None` when there's too little ink for an icon. By how much
/// green stands over red and blue: gold's is yellow, prismatic's pink, and silver's between.
pub fn colour<'a>(pixels: impl IntoIterator<Item = &'a Rgba<u8>>) -> Option<Tier> {
    let mut sum = [0.0f32; 3];
    let mut ink = 0;
    for p in pixels.into_iter().filter(|p| luma(p) > INK) {
        ink += 1;
        (0..3).for_each(|c| sum[c] += f32::from(p[c]));
    }
    let [r, g, b] = sum;
    let green = (2.0 * g - r - b) / g.max(1.0);
    (ink >= MIN_INK).then_some(if green < 0.02 {
        Tier::Prismatic
    } else if green < 0.32 {
        Tier::Silver
    } else {
        Tier::Gold
    })
}

/// Every icon there is.
pub struct Pack {
    pub icons: Vec<Icon>,
    /// Theirs, in the same order.
    pub pictures: Vec<Picture>,
}

/// An augment to put in a [`Pack`].
pub struct Entry {
    pub info: Info,
    /// Its icon as Riot publishes it.
    pub art: RgbaImage,
    /// Drawn in its tier's colour whatever its art's: one that has another augment's art.
    pub recoloured: bool,
}

static PACK: LazyLock<Pack> = LazyLock::new(|| {
    Pack::parse(
        include_str!("augments.json"),
        include_bytes!("augments.bin"),
    )
    .expect("the bundled augments")
});

impl Pack {
    /// The set's, bundled.
    pub fn bundled() -> &'static Pack {
        &PACK
    }

    fn parse(list: &str, pictures: &[u8]) -> Result<Self, String> {
        let icons: Vec<Icon> = serde_json::from_str(list).map_err(|e| e.to_string())?;
        let (pictures, rest) = pictures.as_chunks::<{ (SIDE * SIDE) as usize }>();
        if pictures.len() != icons.len() || !rest.is_empty() {
            return Err(format!(
                "{} icons but {} pictures",
                icons.len(),
                pictures.len()
            ));
        }
        if let Some(i) = icons.iter().position(|i| i.augments.is_empty()) {
            return Err(format!("icon {i} is no augment's"));
        }
        let pictures = pictures.iter().map(|p| {
            Picture::new(p.iter().map(|&l| f32::from(l))).ok_or("a picture of nothing".to_string())
        });
        Ok(Self {
            pictures: pictures.collect::<Result<_, _>>()?,
            icons,
        })
    }

    /// The pack's two files: the list as JSON, an icon a line, and the pictures' brightness.
    /// Augments whose icons look the same share one.
    pub fn build(mut entries: Vec<Entry>) -> Result<(String, Vec<u8>), String> {
        entries.sort_by(|a, b| {
            let key = |e: &Entry| (e.info.name.len(), e.info.id.clone());
            key(a).cmp(&key(b))
        });
        let mut icons: Vec<(Icon, Picture, Vec<u8>)> = Vec::new();
        for Entry {
            info,
            art,
            recoloured,
        } in entries
        {
            let drawn = draw(&art);
            let lumas: Vec<u8> = drawn.pixels().map(|p| luma(p).round() as u8).collect();
            let picture = Picture::new(lumas.iter().map(|&l| f32::from(l)));
            let (Some(picture), Some(seen)) = (picture, colour(drawn.pixels())) else {
                return Err(format!("{}'s icon shows nothing", info.id));
            };
            let colour = if recoloured { info.tier } else { seen };
            let same = icons
                .iter_mut()
                .find(|(i, p, _)| i.colour == colour && p.likeness(&picture) > SAME);
            match same {
                Some((icon, ..)) => icon.augments.push(info),
                None => {
                    let augments = vec![info];
                    icons.push((Icon { colour, augments }, picture, lumas));
                }
            }
        }
        icons.sort_by(|(a, ..), (b, ..)| a.augments[0].id.cmp(&b.augments[0].id));
        let lines: Result<Vec<String>, _> = icons
            .iter()
            .map(|(icon, ..)| serde_json::to_string(icon))
            .collect();
        let lines = lines.map_err(|e| e.to_string())?;
        let pictures = icons.into_iter().flat_map(|(.., lumas)| lumas).collect();
        Ok((format!("[\n{}\n]\n", lines.join(",\n")), pictures))
    }
}

/// The middle of an icon as the game draws it on its plate, [`SIDE`] pixels square.
fn draw(art: &RgbaImage) -> RgbaImage {
    let [r, g, b] = PLATE;
    let mut plate = RgbaImage::from_pixel(art.width(), art.height(), Rgba([r, g, b, 255]));
    imageops::overlay(&mut plate, art, 0, 0);
    let side = (art.width() as f32 * SIDE as f32 / DRAWN).round() as u32;
    let edge = (art.width() - side) / 2;
    let middle = imageops::crop_imm(&plate, edge, edge, side, side).to_image();
    imageops::resize(&middle, SIDE, SIDE, FilterType::Triangle)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn info(id: &str, name: &str, rounds: &[Stage]) -> Info {
        Info {
            id: id.into(),
            name: name.into(),
            tier: Tier::Gold,
            rounds: rounds.to_vec(),
        }
    }

    #[test]
    fn the_round_picked_tells_versions_apart() {
        let icon = Icon {
            colour: Tier::Gold,
            augments: vec![
                info("a", "Tree", &[PICKS[0]]),
                info("b", "Tree+", &[PICKS[1]]),
            ],
        };
        let ids = |pick| -> Vec<&str> { icon.at(pick).iter().map(|a| a.id.as_str()).collect() };
        assert_eq!(ids(Some(PICKS[0])), ["a"]);
        assert_eq!(ids(Some(PICKS[1])), ["b"]);
        assert_eq!(ids(None), ["a", "b"], "not known when");
        assert_eq!(ids(Some(PICKS[2])), ["a", "b"], "offered in neither");
        assert_eq!(icon.name(), "Tree");
    }

    #[test]
    fn every_bundled_icon_is_told_from_every_other() {
        let pack = Pack::bundled();
        assert!(pack.icons.len() > 200);
        for (i, a) in pack.icons.iter().enumerate() {
            for (j, b) in pack.icons.iter().enumerate().skip(i + 1) {
                let likeness = pack.pictures[i].likeness(&pack.pictures[j]);
                let apart = a.colour != b.colour || likeness <= SAME;
                assert!(apart, "{} and {}: {likeness}", a.name(), b.name());
            }
        }
    }

    #[test]
    fn augments_with_the_same_art_share_an_icon_in_each_colour() {
        // A gold ring, and a gold bar.
        let art = |bar: bool| {
            RgbaImage::from_fn(256, 256, |x, y| {
                let (dx, dy) = (x as f32 - 128.0, y as f32 - 128.0);
                let ink = if bar {
                    dx.abs() < 20.0 && dy.abs() < 90.0
                } else {
                    ((dx * dx + dy * dy).sqrt() - 70.0).abs() < 15.0
                };
                Rgba([220, 190, 40, if ink { 255 } else { 0 }])
            })
        };
        let entry = |id: &str, tier, bar, recoloured| Entry {
            info: Info {
                tier,
                ..info(id, id, &[])
            },
            art: art(bar),
            recoloured,
        };
        let (list, pictures) = Pack::build(vec![
            entry("ring+", Tier::Gold, false, false),
            entry("ring", Tier::Gold, false, false),
            entry("bar", Tier::Gold, true, false),
            entry("ring silver", Tier::Silver, false, true),
        ])
        .unwrap();
        let pack = Pack::parse(&list, &pictures).unwrap();
        let ids: Vec<Vec<&str>> = pack
            .icons
            .iter()
            .map(|i| i.augments.iter().map(|a| a.id.as_str()).collect())
            .collect();
        assert_eq!(
            ids,
            [vec!["bar"], vec!["ring", "ring+"], vec!["ring silver"]]
        );
        assert_eq!(pack.icons[2].colour, Tier::Silver);
        assert!(Pack::parse(&list, &pictures[1..]).is_err());
    }
}
