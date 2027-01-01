//! Reading text out of a crop, and setting glyphs out so the OS engine reads them.

use buddy_vision::ocr::{TextReader, prepare};
use image::RgbaImage;

use crate::layout::Px;
use crate::numbers::number;
use crate::state::Field;

/// A recognized word, in the pixels of the image it was read from (as [`read`] returns it).
pub use buddy_vision::ocr::OcrWord as Word;

/// White pixels set around an image before it's read.
const MARGIN: u32 = 24;

/// Recognizes the words in an image. It's scaled up by `scale` first, turned to dark text on
/// light (`buddy_vision::ocr::prepare`) and set in a white margin: the OS engine misses short
/// text that runs to the image's edges ("2-1", "15") and reads it once it has room. A lone
/// glyph ("2", "0") still often reads as nothing. Words come back in the image's own pixels; a
/// failed read is no words.
pub fn read(ocr: &dyn TextReader, image: &RgbaImage, scale: f32) -> Vec<Word> {
    if image.width() == 0 || image.height() == 0 {
        return Vec::new();
    }
    let prepped = prepare(image, scale);
    let mut padded = RgbaImage::from_pixel(
        prepped.width() + 2 * MARGIN,
        prepped.height() + 2 * MARGIN,
        image::Rgba([255; 4]),
    );
    image::imageops::replace(&mut padded, &prepped, MARGIN as i64, MARGIN as i64);
    let Ok(lines) = ocr.read(&padded) else {
        return Vec::new();
    };
    let m = MARGIN as f32;
    lines
        .into_iter()
        .flat_map(|l| l.words)
        .map(|w| Word {
            text: w.text,
            x: (w.x - m) / scale,
            y: (w.y - m) / scale,
            w: w.w / scale,
            h: w.h / scale,
        })
        .collect()
}

/// The text in an image, words left to right, joined by spaces.
pub fn read_text(ocr: &dyn TextReader, image: &RgbaImage, scale: f32) -> String {
    join(read(ocr, image, scale).iter())
}

/// Takes reads in turn, each its raw text and the value made of it, until one has a value, and
/// makes that read the field. The reads are an iterator, so none after that one is made: build
/// each try's image inside it. When no read has a value, `unread` picks the raw text the field
/// keeps, out of every read's ([`first`], [`first_seen`]); `None` is no field at all.
pub fn first_value<T>(
    reads: impl IntoIterator<Item = (String, Option<T>)>,
    unread: impl FnOnce(Vec<String>) -> Option<String>,
) -> Option<Field<T>> {
    let mut raws = Vec::new();
    for (raw, value) in reads {
        if value.is_some() {
            return Some(Field::new(raw, value));
        }
        raws.push(raw);
    }
    unread(raws).map(|raw| Field::new(raw, None))
}

/// For [`first_value`]: the first read's text, if it saw any.
pub fn first(raws: Vec<String>) -> Option<String> {
    raws.into_iter().next().filter(|r| !r.is_empty())
}

/// For [`first_value`]: the first text any read saw.
pub fn first_seen(raws: Vec<String>) -> Option<String> {
    raws.into_iter().find(|r| !r.is_empty())
}

/// `n` copies of `image` side by side on black, `gap` times its height apart. The OS engine reads
/// a lone glyph ("4") as nothing but reads a row of them ([`agreed`]).
pub fn tile(image: &RgbaImage, n: u32, gap: f32) -> RgbaImage {
    let (w, h) = image.dimensions();
    let gap = ((h as f32 * gap) as u32).max(2);
    let mut out = RgbaImage::from_pixel(n * w + (n - 1) * gap, h, image::Rgba([0, 0, 0, 255]));
    for i in 0..n {
        image::imageops::replace(&mut out, image, (i * (w + gap)) as i64, 0);
    }
    out
}

/// The number that `n` [`tile`]d copies read as, each so many `digits` long, when all of them are
/// there and the same. The engine runs copies together as it likes ("17 1717").
pub fn agreed(read: &str, n: usize, digits: usize) -> Option<u32> {
    let chars: Vec<char> = read.chars().filter(|c| !c.is_whitespace()).collect();
    if chars.len() != n * digits {
        return None;
    }
    let mut copies = chars.chunks(digits).map(|c| number(&String::from_iter(c)));
    let first = copies.next()??;
    copies.all(|copy| copy == Some(first)).then_some(first)
}

/// A `w`×`h` image of white ink on black, inked where `ink(x, y)`: glyphs redrawn clean of the
/// art around them.
pub fn draw_ink(w: u32, h: u32, ink: impl Fn(u32, u32) -> bool) -> RgbaImage {
    RgbaImage::from_fn(w, h, |x, y| {
        let v = if ink(x, y) { 255 } else { 0 };
        image::Rgba([v, v, v, 255])
    })
}

/// The words whose centres fall inside `r`, left to right, joined by spaces.
pub fn text_in(words: &[Word], r: Px) -> String {
    join(words.iter().filter(|w| w.inside(r)))
}

/// The words, left to right, joined by spaces.
pub fn join<'a>(words: impl Iterator<Item = &'a Word>) -> String {
    let mut words: Vec<&Word> = words.collect();
    words.sort_by(|a, b| a.x.total_cmp(&b.x));
    words
        .iter()
        .map(|w| w.text.as_str())
        .collect::<Vec<_>>()
        .join(" ")
}

/// How many letters have to be added, dropped or changed to make one text of the other.
pub fn edits(a: &[char], b: &[char]) -> usize {
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, x) in a.iter().enumerate() {
        let mut corner = row[0];
        row[0] = i + 1;
        for (j, y) in b.iter().enumerate() {
            let changed = corner + usize::from(x != y);
            corner = row[j + 1];
            row[j + 1] = changed.min(row[j] + 1).min(corner + 1);
        }
    }
    row[b.len()]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edits_are_the_fewest_that_make_one_of_the_other() {
        let edits = |a: &str, b: &str| {
            let [a, b] = [a, b].map(|s| s.chars().collect::<Vec<_>>());
            edits(&a, &b)
        };
        assert_eq!(edits("", "abc"), 3);
        assert_eq!(edits("spark", "spark"), 0);
        assert_eq!(edits("kitten", "sitting"), 3);
        assert_eq!(edits("sitting", "kitten"), 3);
    }

    #[test]
    fn the_first_read_with_a_value_is_the_field() {
        let reads = || {
            [("", None), ("4x", None), ("44", Some(4)), ("55", Some(5))]
                .map(|(r, v)| (r.to_string(), v))
        };
        let got = first_value(reads(), first).unwrap();
        assert_eq!((got.raw.as_str(), got.value), ("44", Some(4)));
        let none = || [("", None), ("4x", None)].map(|(r, v): (&str, Option<u32>)| (r.into(), v));
        assert!(first_value(none(), first).is_none());
        let seen = first_value(none(), first_seen).unwrap();
        assert_eq!((seen.raw.as_str(), seen.value), ("4x", None));
    }

    #[test]
    fn tiles_and_ink_draw_on_black() {
        let d = RgbaImage::from_pixel(3, 8, image::Rgba([255; 4]));
        let r = tile(&d, 3, 0.25);
        assert_eq!(r.dimensions(), (3 * 3 + 2 * 2, 8));
        assert_eq!(r.get_pixel(3, 0).0, [0, 0, 0, 255]);
        assert_eq!(r.get_pixel(5, 0).0, [255; 4]);
        let ink = draw_ink(2, 1, |x, _| x == 1);
        assert_eq!(
            (ink.get_pixel(0, 0).0, ink.get_pixel(1, 0).0),
            ([0, 0, 0, 255], [255; 4])
        );
    }

    #[test]
    fn copies_agree_when_all_are_there_whole_and_the_same() {
        for (read, n, digits, number) in [
            ("5 5 5", 3, 1, Some(5)),
            ("50 SO 50", 3, 2, Some(50)),
            ("17 1717", 3, 2, Some(17)),
            ("1 1 11 11", 3, 2, Some(11)),
            ("4 9 4", 3, 1, None),
            ("2122", 2, 2, None),
            ("", 3, 1, None),
            // A copy short, and digits short.
            ("16 16", 3, 2, None),
            ("1 1 1", 3, 2, None),
        ] {
            assert_eq!(agreed(read, n, digits), number, "{read}");
        }
    }
}
