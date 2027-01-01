//! The shop reader as the app runs it, on the locked shop cuts: over a run of frames, with the
//! card's second read and its trait lines. The shop pipeline reads names alone, from one frame,
//! so the locked cases say nothing of either.
#![cfg(any(windows, target_os = "macos"))]

use std::time::{Duration, Instant};

use buddy_gamestate::Cut;
use buddy_set::{Catalog, ShopNames};
use buddy_vision::ocr::OsOcr;
use buddy_vision::shop::{CardRead, ShopReader};

/// Frames 50 ms apart, enough for every read a still shop gets: the last look at a card its reads
/// disagree on comes after 1.2 s.
const FRAMES: u32 = 30;

/// Cards whose two reads never agree: those of a shop dimmed under another window, and one name.
#[cfg(windows)]
const UNCONFIRMED: &[(&str, &str)] = &[
    ("1797993650911", "Illaoi"),
    ("1797993801164", "Olaf"),
    ("1797993801164", "Renata Glasc"),
    ("1797993801164", "Lillia"),
    ("1798046085460", "Kennen"),
    ("1798046085460", "Varus"),
    ("1798046085460", "Katarina"),
    ("1798046085460", "Taric"),
];
/// Cards none of whose traits can be made out over their art.
#[cfg(windows)]
const NO_TRAITS: &[(&str, &str)] = &[
    ("1798146331869", "Lillia"),
    ("1798146331869", "Ezreal"),
    ("1798147750813", "Ezreal"),
];

/// The same, for a Mac's text recognition.
#[cfg(target_os = "macos")]
const UNCONFIRMED: &[(&str, &str)] = &[
    ("1797993801164", "Olaf"),
    ("1797993801164", "Renata Glasc"),
    ("1797993801164", "Lillia"),
    ("1798046085460", "Kennen"),
    ("1798046085460", "Varus"),
    ("1798046085460", "Katarina"),
    ("1798046085460", "Taric"),
];
#[cfg(target_os = "macos")]
const NO_TRAITS: &[(&str, &str)] = &[("1798146331869", "Ezreal")];

/// The cards as they stand after a while on the same picture.
fn read(cut: &Cut) -> [CardRead; 5] {
    let mut reader = ShopReader::new(Box::new(OsOcr::new().expect("ocr")));
    let start = Instant::now();
    let mut cards = Default::default();
    for frame in 0..FRAMES {
        let now = start + Duration::from_millis(50) * frame;
        let (top, height) = (cut.meta.y, cut.meta.frame_height);
        let read = reader.read_band_at(&cut.image, top, height, now, |_| {});
        cards = read.expect("a read").cards;
    }
    cards
}

fn letters(text: &str) -> Vec<char> {
    let kept = text.chars().filter(|c| c.is_alphanumeric());
    kept.flat_map(char::to_lowercase).collect()
}

/// Whether a line holds enough of a trait's name to tell it: four letters in a row.
fn names(line: &str, of: &str) -> bool {
    let (line, of) = (letters(line), letters(of));
    let run = of.len().min(4);
    of.windows(run)
        .any(|part| line.windows(run).any(|l| l == part))
}

#[test]
fn a_still_shops_cards_are_confirmed_and_their_trait_lines_read() {
    let catalog = Catalog::bundled();
    let shop_names = ShopNames::new(&catalog);
    let traits_of = |name: &str| -> Vec<&str> {
        let ids = shop_names.units(name);
        assert!(!ids.is_empty(), "{name} is a champion's name");
        let units = catalog.units.iter().filter(|u| ids.contains(&u.id));
        let ids: Vec<&String> = units.flat_map(|u| &u.traits).collect();
        let traits = catalog.traits.iter().filter(|t| ids.contains(&&t.id));
        traits.map(|t| t.name.as_str()).collect()
    };
    let Some(folder) = buddy_cases::dir("cases/shop") else {
        return;
    };
    let (mut seen, mut problems) = (0, Vec::new());
    for entry in std::fs::read_dir(folder).expect("the shop's cases") {
        let png = entry.expect("a case").path();
        if png.extension().is_none_or(|x| x != "png") {
            continue;
        }
        let case = png.file_stem().unwrap_or_default().to_string_lossy();
        let (cut, notes) = Cut::load(&png).expect("load a case");
        let expect = notes.expect.expect("what it must read as");
        for (slot, card) in read(&cut).iter().enumerate() {
            let Some(name) = expect["shop"][slot]["name"].as_str() else {
                continue;
            };
            seen += 1;
            let listed = |cards: &[(&str, &str)]| cards.contains(&(&*case, name));
            if card.name != name || card.confirmed == listed(UNCONFIRMED) {
                problems.push(format!("{case}: {name}, confirmed or not: {card:?}"));
            }
            let lines = card.traits.as_deref().unwrap_or_default();
            let traits = traits_of(name);
            let told = lines.iter().any(|l| traits.iter().any(|t| names(l, t)));
            if told == listed(NO_TRAITS) {
                problems.push(format!("{case}: {name} has {traits:?}, read {lines:?}"));
            }
        }
    }
    assert!(seen > 0, "no cards");
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}
