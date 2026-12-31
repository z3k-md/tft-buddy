//! Reads a player's name from a clean picture of it: white ink on black, as
//! [`super::NamePicture::draw`] and the loading screen draw it.

use std::cmp::Reverse;

use buddy_vision::ocr::TextReader;
use image::RgbaImage;

use crate::mask::{Connect, components};
use crate::text::{self, Word};

/// Brighter than this is ink.
const INK: u8 = 100;

/// Reads the name in `image` with the OS engine, scaled up by `scale`. `size` is the height of
/// its capitals in the image's pixels. `None` when it reads as nothing, or as what can't be it.
///
/// The engine is told nothing of the font, and guesses at what only that says: whether an "o" is
/// a capital, an upright stroke "I", "l" or "1", a gap a space, a dot an accent. So where it
/// found as many characters as there are letters, those are settled by the letters' pixels.
pub fn read(ocr: &dyn TextReader, image: &RgbaImage, scale: f32, size: f32) -> Option<String> {
    let words = text::read(ocr, image, scale);
    let letters = letters(image);
    let name = settle(&join(&words, size), image, &letters, size);
    let name = name.trim();
    (!name.is_empty() && plausible(name, &letters, size)).then(|| name.to_string())
}

/// Whether the text can be what these letters say. The engine reads a script it has no language
/// for as Latin letters and signs: names have no such signs, and Latin letters don't reach both
/// up to a capital's top and down to a tail's end.
fn plausible(name: &str, letters: &[Letter], size: f32) -> bool {
    let known = |c: char| c.is_alphanumeric() || " _-.'".contains(c);
    let latin = name.chars().all(|c| c.is_ascii() || LATIN.contains(&c));
    let tall = |l: &&Letter| l.body.h() >= TALL * size;
    name.chars().all(known) && !(latin && letters.iter().filter(tall).count() * 4 > letters.len())
}

/// The Latin letters past ASCII.
const LATIN: std::ops::RangeInclusive<char> = '\u{c0}'..='\u{24f}';
/// The least height of a letter taller than any Latin one, in capitals' heights.
const TALL: f32 = 1.2;

/// The name with everything its letters' pixels settle set right, or as it is when they don't
/// pair up with its characters.
fn settle(name: &str, image: &RgbaImage, letters: &[Letter], size: f32) -> String {
    let chars: Vec<char> = name.chars().filter(|c| !c.is_whitespace()).collect();
    if chars.len() != letters.len() {
        return name.to_string();
    }
    let mut out = String::new();
    for (i, (&c, l)) in chars.iter().zip(letters).enumerate() {
        let gap = i
            .checked_sub(1)
            .map_or(0, |p| l.body.x0.saturating_sub(letters[p].body.x1));
        // Digits are all as wide as each other, so a "1" has room beside it.
        let after_one = i > 0 && chars[i - 1] == '1';
        let space = if after_one { SPACE_AFTER_ONE } else { SPACE };
        if gap as f32 >= space * size {
            out.push(' ');
        }
        out.push(settled(c, image, l, size));
    }
    out
}

/// The letters whose capital is the same shape, only larger.
const SAME_SHAPE: &str = "cosuvwxz";
/// Small letters without a tail or an ascender are 0.7 of a capital's height.
const CAPITAL: f32 = 0.86;

fn settled(c: char, image: &RgbaImage, l: &Letter, size: f32) -> char {
    let small = c.to_ascii_lowercase();
    let height = l.body.h();
    if SAME_SHAPE.contains(small) {
        return if height >= CAPITAL * size {
            c.to_ascii_uppercase()
        } else {
            small
        };
    }
    if c == '0' && height < CAPITAL * size {
        return 'o';
    }
    match (c, l.over) {
        ('i' | 'ì' | 'í' | 'l' | 'I' | '1' | '!', Some(over)) if height < CAPITAL * size => {
            let slope = slope(image, over);
            if slope > ACCENT {
                'ì'
            } else if slope < -ACCENT {
                'í'
            } else {
                'i'
            }
        }
        ('l' | 'I' | '1' | '|', None) if height >= CAPITAL * size => stroke(image, l.body),
        _ => c,
    }
}

/// How steeply what's over an "i" falls to the right to be an accent: a dot is level.
const ACCENT: f32 = 0.3;

/// The slope of the ink in a box: how far down it goes for each pixel to the right.
fn slope(image: &RgbaImage, Bounds { x0, x1, y0, y1 }: Bounds) -> f32 {
    let (mut n, mut sx, mut sy, mut sxx, mut sxy) = (0.0f32, 0.0, 0.0, 0.0, 0.0);
    for y in y0..y1 {
        for x in x0..x1 {
            let v = f32::from(image.get_pixel(x, y)[0]);
            let (x, y) = ((x - x0) as f32, (y - y0) as f32);
            n += v;
            sx += v * x;
            sy += v * y;
            sxx += v * x * x;
            sxy += v * x * y;
        }
    }
    let spread = n * sxx - sx * sx;
    if spread <= 0.0 {
        return 0.0;
    }
    (n * sxy - sx * sy) / spread
}

/// Which upright stroke a letter is. All three stand on a foot; "1" has a flag hanging left of
/// its stem, "I" a serif level across its top, and "l" a slanted tip.
fn stroke(image: &RgbaImage, letter: Bounds) -> char {
    let Bounds { x0, x1, y0, .. } = letter;
    let left = |at: f32| {
        let y = y0 + (at * letter.h()) as u32;
        (x0..x1)
            .find(|&x| image.get_pixel(x, y)[0] > INK)
            .unwrap_or(x1)
    };
    let stem = left(0.6);
    if [0.2, 0.25, 0.3].iter().any(|&at| left(at) + 2 <= stem) {
        '1'
    } else if left(0.0) < stem {
        'I'
    } else {
        'l'
    }
}

/// The words of a name, joined with a space only where the gap between them is as wide as a
/// space: OCR splits "a1bcd" into "a 1 bcd".
fn join(words: &[Word], size: f32) -> String {
    let mut words: Vec<&Word> = words.iter().collect();
    words.sort_by(|a, b| a.x.total_cmp(&b.x));
    let mut out = String::new();
    let mut end: Option<f32> = None;
    for w in words {
        if end.is_some_and(|e| w.x - e >= SPACE * size) {
            out.push(' ');
        }
        out.push_str(w.text.trim());
        end = Some(w.x + w.w);
    }
    out
}

/// The narrowest gap between two letters that is a space, in capitals' heights: a space is 0.43,
/// and the widest gap without one, after a "1", 0.29.
const SPACE: f32 = 0.34;
const SPACE_AFTER_ONE: f32 = 0.4;

/// One letter's ink.
struct Letter {
    /// Its largest connected piece.
    body: Bounds,
    /// The dot or accent over that.
    over: Option<Bounds>,
}

/// A box of pixels, the last column and row not in it.
#[derive(Clone, Copy)]
struct Bounds {
    x0: u32,
    x1: u32,
    y0: u32,
    y1: u32,
}

impl Bounds {
    fn h(self) -> f32 {
        (self.y1 - self.y0) as f32
    }

    fn is_over(self, body: Bounds) -> bool {
        let shared = self.x1.min(body.x1).saturating_sub(self.x0.max(body.x0));
        self.y1 <= body.y0 && shared * 2 >= self.x1 - self.x0
    }

    fn with(self, other: Bounds) -> Self {
        Self {
            x0: self.x0.min(other.x0),
            x1: self.x1.max(other.x1),
            y0: self.y0.min(other.y0),
            y1: self.y1.max(other.y1),
        }
    }
}

/// The letters in a clean picture of a name, left to right.
fn letters(image: &RgbaImage) -> Vec<Letter> {
    let w = image.width();
    let ink = |i: usize| image.get_pixel(i as u32 % w, i as u32 / w)[0] > INK;
    let mut pieces = components(w, image.height(), Connect::Eight, ink);
    // Bodies are bigger than dots, so each dot comes after the body it sits over.
    pieces.sort_by_key(|c| Reverse(c.pixels.len()));
    let mut letters: Vec<Letter> = Vec::new();
    for c in pieces {
        let piece = Bounds {
            x0: c.x0,
            x1: c.x1 + 1,
            y0: c.y0,
            y1: c.y1 + 1,
        };
        match letters.iter_mut().find(|l| piece.is_over(l.body)) {
            Some(l) => l.over = Some(l.over.map_or(piece, |over| over.with(piece))),
            None => letters.push(Letter {
                body: piece,
                over: None,
            }),
        }
    }
    letters.sort_by_key(|l| l.body.x0);
    letters
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Says;

    /// The height of the drawn letters' capitals.
    const SIZE: usize = 14;

    /// Letters drawn as the game's font has them, on a baseline 18 rows down. An "o" stands for
    /// every small letter and an "O" for every capital.
    fn glyph(c: char) -> Vec<&'static str> {
        match c {
            'I' => vec![
                "###", ".##", ".##", ".##", ".##", ".##", ".##", ".##", ".##", ".##", ".##", ".##",
                ".##", "###",
            ],
            'l' => vec![
                "..#", "###", ".##", ".##", ".##", ".##", ".##", ".##", ".##", ".##", ".##", ".##",
                ".##", "###",
            ],
            '1' => vec![
                "...##..", "..###..", ".####..", "#####..", "...##..", "...##..", "...##..",
                "...##..", "...##..", "...##..", "...##..", "...##..", "...##..", ".######",
            ],
            'i' => vec![
                ".#.", "###", ".#.", "...", "###", ".##", ".##", ".##", ".##", ".##", ".##", ".##",
                ".##", "###",
            ],
            'ì' => vec![
                "##..", ".##.", "..##", "....", ".##.", ".##.", ".##.", ".##.", ".##.", ".##.",
                ".##.", ".##.", ".##.", "####",
            ],
            'í' => vec![
                "..##", ".##.", "##..", "....", ".##.", ".##.", ".##.", ".##.", ".##.", ".##.",
                ".##.", ".##.", ".##.", "####",
            ],
            'O' => vec!["#######"; 14],
            // A letter of another script, taller than any Latin one.
            '字' => vec!["##########"; 18],
            _ => vec!["######"; 10],
        }
    }

    /// `text` drawn white on black, letters 2 pixels apart and words 6.
    fn drawn(text: &str) -> RgbaImage {
        let mut image = RgbaImage::from_pixel(200, 24, image::Rgba([0, 0, 0, 255]));
        let mut x = 2;
        for c in text.chars() {
            if c == ' ' {
                x += 4;
                continue;
            }
            let rows = glyph(c);
            let bottom = if rows.len() > SIZE { 21 } else { 18 };
            for (y, row) in rows.iter().enumerate() {
                for (dx, p) in row.bytes().enumerate() {
                    if p == b'#' {
                        let at = ((x + dx) as u32, (bottom - rows.len() + y) as u32);
                        image.put_pixel(at.0, at.1, image::Rgba([255; 4]));
                    }
                }
            }
            x += rows[0].len() + 2;
        }
        image
    }

    fn reads(says: &'static str, shown: &str) -> Option<String> {
        read(&Says(says), &drawn(shown), 1.0, SIZE as f32)
    }

    #[test]
    fn upright_strokes_are_told_apart_by_shape() {
        assert_eq!(reads("lIl", "Il1").as_deref(), Some("Il1"));
        assert_eq!(reads("111", "1lI").as_deref(), Some("1lI"));
    }

    #[test]
    fn a_letter_the_same_shape_as_its_capital_is_told_by_height() {
        assert_eq!(reads("zoZ0", "Oooo").as_deref(), Some("Zozo"));
    }

    #[test]
    fn spaces_are_the_gaps_between_letters() {
        assert_eq!(reads("moonman", "oooo ooo").as_deref(), Some("moon man"));
        assert_eq!(reads("moon man", "ooooooo").as_deref(), Some("moonman"));
    }

    #[test]
    fn an_accent_over_an_i_slopes_and_a_dot_does_not() {
        assert_eq!(reads("iii", "iìí").as_deref(), Some("iìí"));
    }

    #[test]
    fn text_that_does_not_pair_up_with_the_letters_is_left_alone() {
        assert_eq!(reads("lmoon", "Ioo").as_deref(), Some("lmoon"));
    }

    #[test]
    fn another_script_read_as_latin_is_no_name() {
        assert_eq!(reads("$Xo±", "字字字字"), None);
        assert_eq!(reads("ap.R", "字字字"), None);
        // An engine that has the language is believed.
        assert_eq!(reads("字字字", "字字字").as_deref(), Some("字字字"));
        assert_eq!(reads("a|b", "ooo"), None);
    }
}
