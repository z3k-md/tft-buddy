//! Reading text out of a crop, and making numbers of it.

use buddy_vision::ocr::{TextReader, prepare};
use image::RgbaImage;

use crate::layout::Px;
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
/// a lone glyph ("4") as nothing but reads a row of them, which each region then checks agree.
pub fn tile(image: &RgbaImage, n: u32, gap: f32) -> RgbaImage {
    let (w, h) = image.dimensions();
    let gap = ((h as f32 * gap) as u32).max(2);
    let mut out = RgbaImage::from_pixel(n * w + (n - 1) * gap, h, image::Rgba([0, 0, 0, 255]));
    for i in 0..n {
        image::imageops::replace(&mut out, image, (i * (w + gap)) as i64, 0);
    }
    out
}

/// A read of [`tile`]d copies cut back into its `n` parts, whitespace dropped: the engine runs
/// copies together ("17 1717") as it likes. `None` when it doesn't split evenly or is empty.
pub fn copies(read: &str, n: usize) -> Option<Vec<String>> {
    let chars: Vec<char> = read.chars().filter(|c| !c.is_whitespace()).collect();
    if chars.is_empty() || !chars.len().is_multiple_of(n) {
        return None;
    }
    let parts = chars.chunks(chars.len() / n);
    Some(parts.map(|c| c.iter().collect()).collect())
}

/// What a read of `n` [`copies`] says when they all came back the same.
pub fn same_copies(read: &str, n: usize) -> Option<String> {
    let mut copies = copies(read, n)?;
    copies.dedup();
    let one = copies.pop()?;
    copies.is_empty().then_some(one)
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

/// Letters OCR mistakes for digits in game fonts, mapped to the digit.
fn digitish(c: char) -> Option<char> {
    match c {
        '0'..='9' => Some(c),
        'O' | 'o' | 'D' | 'Q' => Some('0'),
        'l' | 'I' | '|' | 'i' | '!' => Some('1'),
        'Z' | 'z' => Some('2'),
        'S' | 's' => Some('5'),
        'B' => Some('8'),
        'G' | 'b' => Some('6'),
        _ => None,
    }
}

/// Every run of digits in `s`, as numbers. A letter beside a digit that OCR often mistakes for one
/// counts as one ("1O" is 10); elsewhere letters split runs.
pub fn numbers(s: &str) -> Vec<u32> {
    let chars: Vec<char> = s.chars().collect();
    let is_digit = |i: usize| chars.get(i).is_some_and(char::is_ascii_digit);
    let digit = |(i, &c): (usize, &char)| {
        let beside_one = is_digit(i + 1) || i.checked_sub(1).is_some_and(is_digit);
        digitish(c).filter(|_| c.is_ascii_digit() || beside_one)
    };
    let digits = chars.iter().enumerate().map(|c| digit(c).unwrap_or(' '));
    let runs: String = digits.collect();
    let numbers = runs.split_whitespace().map(str::parse);
    numbers.filter_map(Result::ok).collect()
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

/// A whole field that is one number, OCR's usual slips forgiven: "12", "l2", "O".
pub fn number(s: &str) -> Option<u32> {
    let s: String = s.chars().filter(|c| !c.is_whitespace()).collect();
    let digits: Option<String> = s.chars().map(digitish).collect();
    match digits {
        Some(d) => d.parse().ok(),
        None => match numbers(&s)[..] {
            [n] => Some(n),
            _ => None,
        },
    }
}

/// "2-1" (or "2 - 1", "2—1"): stage and round.
pub fn stage(s: &str) -> Option<(u8, u8)> {
    let (stage, round) = match numbers(s)[..] {
        [stage, round] => (stage, round),
        // The dash read as nothing: "21".
        [both] => (both / 10, both % 10),
        _ => return None,
    };
    let one_digit = |n: u32| u8::try_from(n).ok().filter(|n| (1..=9).contains(n));
    Some((one_digit(stage)?, one_digit(round)?))
}

/// "2/6": a current and a needed amount.
pub fn fraction(s: &str) -> Option<(u32, u32)> {
    let (a, b) = s.split_once('/')?;
    Some((number(a)?, number(b)?))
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
    fn numbers_forgive_ocr_slips_inside_runs() {
        assert_eq!(numbers("Lvl. 3"), vec![3]);
        assert_eq!(numbers("1O0"), vec![100]);
        assert_eq!(numbers("75% 25% 0%"), vec![75, 25, 0]);
        assert_eq!(numbers("Kobold Sif 100"), vec![100]);
        assert_eq!(numbers("99999999999 7"), vec![7]);
    }

    #[test]
    fn a_number_field_reads_whole() {
        assert_eq!(number("12"), Some(12));
        assert_eq!(number("l2"), Some(12));
        assert_eq!(number("O"), Some(0));
        assert_eq!(number(" 4 "), Some(4));
        assert_eq!(number(""), None);
        assert_eq!(number("ab"), None);
    }

    #[test]
    fn stages_read_with_or_without_the_dash() {
        assert_eq!(stage("2-1"), Some((2, 1)));
        assert_eq!(stage("4 — 7"), Some((4, 7)));
        assert_eq!(stage("21"), Some((2, 1)));
        assert_eq!(stage("20"), None);
        assert_eq!(stage("2-10"), None);
        assert_eq!(stage(""), None);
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
    fn a_read_of_copies_splits_evenly_or_not_at_all() {
        assert_eq!(copies("17 1717", 3).unwrap(), ["17", "17", "17"]);
        assert_eq!(copies("5 6", 2).unwrap(), ["5", "6"]);
        assert_eq!(copies("1717", 3), None);
        assert_eq!(copies(" ", 3), None);
        assert_eq!(same_copies("17 1717", 3).as_deref(), Some("17"));
        assert_eq!(same_copies("171718", 3), None);
    }

    #[test]
    fn fractions_split_on_the_slash() {
        assert_eq!(fraction("2/6"), Some((2, 6)));
        assert_eq!(fraction("10/20"), Some((10, 20)));
        assert_eq!(fraction("2 6"), None);
    }
}
