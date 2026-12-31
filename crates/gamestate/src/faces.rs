//! The champions' portraits as the game's tooltips draw them, for telling who is in one
//! (`pipelines/tips.rs`). `faces.bin` holds the pictures of everyone who can have Collab, written by
//! `bun scripts/faces.ts` ([`Faces::build`] draws them).

use std::sync::LazyLock;

use buddy_set::CollabGroups;
use image::RgbaImage;

use crate::correlation::Picture;
use crate::pixel::{self, luma};

/// The side of a portrait's art inside its frame, reference units.
pub const SIDE: f32 = 52.0;
/// Its cells each way: a picture is the brightness of each.
const CELLS: usize = 26;
/// The part of the art as Riot publishes it that a tooltip shows: its corner and side, of 1.
const SHOWN: ([f32; 2], f32) = ([4.0 / 128.0, 6.0 / 128.0], 116.0 / 128.0);
/// How alike a portrait and its champion's picture are at least. The right one is over 0.9, and
/// another champion's under 0.7.
const SAME: f32 = 0.8;
/// How far from its place a portrait is looked for, reference units.
const REACH: i32 = 4;

/// Whether a cell can be seen in every portrait: a lock may hang over the top right corner, and a
/// bar with how far along it is over the bottom.
fn clear((column, row): (usize, usize)) -> bool {
    row < 20 && (column < 13 || row >= 11)
}

/// The cells of a picture, in order.
fn cells() -> impl Iterator<Item = (usize, usize)> {
    let all = (0..CELLS).flat_map(|row| (0..CELLS).map(move |column| (column, row)));
    all.filter(|&cell| clear(cell))
}

/// The brightness of each cell of the square of `side` pixels at `(x, y)`; `None` past an edge.
fn lumas(image: &RgbaImage, x: f32, y: f32, side: f32) -> Option<Vec<f32>> {
    let step = side / CELLS as f32;
    // Points enough to touch every pixel of a cell.
    let points = step.ceil().max(1.0) as usize;
    let at = |(column, row): (usize, usize)| {
        let along = |cell: usize, i: usize| (cell as f32 + (i as f32 + 0.5) / points as f32) * step;
        let mut sum = 0.0;
        for i in 0..points * points {
            let (dx, dy) = (along(column, i % points), along(row, i / points));
            sum += luma(pixel::at(image, x + dx - 0.5, y + dy - 0.5)?);
        }
        Some(sum / (points * points) as f32)
    };
    cells().map(at).collect()
}

/// Champions and their pictures.
pub struct Faces(Vec<(String, Picture)>);

static FACES: LazyLock<Faces> =
    LazyLock::new(|| Faces::parse(include_bytes!("faces.bin")).expect("the bundled faces"));

impl Faces {
    /// Everyone's who can have Collab.
    pub fn bundled() -> &'static Faces {
        &FACES
    }

    fn parse(pictures: &[u8]) -> Result<Self, String> {
        let groups = CollabGroups::bundled();
        let ids = groups.everyone();
        let size = cells().count();
        if pictures.len() != ids.len() * size {
            return Err(format!("not {} pictures of {size}", ids.len()));
        }
        let pictures = pictures.chunks(size).map(|p| {
            Picture::new(p.iter().map(|&l| f32::from(l))).ok_or("a picture of nothing".to_string())
        });
        let faces = ids.into_iter().zip(pictures);
        let faces = faces.map(|(id, picture)| Ok((id.to_owned(), picture?)));
        faces.collect::<Result<_, String>>().map(Self)
    }

    /// The bundled pictures' file, from each champion's square art.
    pub fn build(art: impl Fn(&str) -> Result<RgbaImage, String>) -> Result<Vec<u8>, String> {
        let mut pictures = Vec::new();
        for id in CollabGroups::bundled().everyone() {
            let art = art(id)?;
            let ([x, y], side) = SHOWN;
            let whole = art.width() as f32;
            let lumas = lumas(&art, x * whole, y * whole, side * whole)
                .ok_or_else(|| format!("{id}'s art isn't square"))?;
            pictures.extend(lumas.iter().map(|l| l.round() as u8));
        }
        Ok(pictures)
    }

    /// Whose portrait has the corner of its art about `(x, y)`, in an image in reference units.
    pub fn who(&self, image: &RgbaImage, x: i32, y: i32) -> Option<&str> {
        let around = (-REACH..=REACH).flat_map(|dy| (-REACH..=REACH).map(move |dx| (dx, dy)));
        let seen: Vec<Picture> = around
            .filter_map(|(dx, dy)| lumas(image, (x + dx) as f32, (y + dy) as f32, SIDE))
            .filter_map(Picture::new)
            .collect();
        let like = |face: &Picture| seen.iter().map(|s| s.likeness(face)).fold(0.0, f32::max);
        let likes = self.0.iter().map(|(id, face)| (like(face), id));
        let (likeness, id) = likes.max_by(|a, b| a.0.total_cmp(&b.0))?;
        (likeness >= SAME).then_some(id)
    }

    /// A champion's portrait inside its frame, as well as the pack knows it.
    #[cfg(test)]
    pub fn drawn(&self, id: &str) -> RgbaImage {
        let picture = &self.0.iter().find(|(of, _)| of == id).expect(id).1;
        let mut image = RgbaImage::from_pixel(SIDE as u32, SIDE as u32, image::Rgba([90; 4]));
        for ((column, row), v) in cells().zip(picture.pixels()) {
            let grey = (110.0 + v * 900.0).clamp(0.0, 255.0) as u8;
            let (x, y) = (column as u32 * 2, row as u32 * 2);
            crate::testing::fill(&mut image, x, y, 2, 2, [grey; 3]);
        }
        image
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_two_champions_look_alike() {
        let faces = &Faces::bundled().0;
        for (i, (a, face)) in faces.iter().enumerate() {
            for (b, other) in &faces[i + 1..] {
                let likeness = face.likeness(other);
                assert!(likeness < SAME - 0.05, "{a} and {b}: {likeness}");
            }
        }
    }
}
