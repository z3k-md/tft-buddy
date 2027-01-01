use super::sheet::{GAP, SCALE};
use super::*;
use crate::hud::{HUD_BUTTON_EDGES, HUD_JITTER_PX, HUD_MOVE, reroll_text};
use crate::layout::Px;
use crate::ocr::{OcrLine, OcrWord};
use image::Rgba;
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

/// What the fake was asked to read, in order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Asked {
    Names,
    Traits,
    /// An isolated read of this many cards' names.
    Check(usize),
}

impl Asked {
    /// A reader gets only the picture, and each read has a shape of its own: a check is one name
    /// wide, a row all five cards, and the traits' row is the taller one.
    fn of(image: &RgbaImage) -> Self {
        let name_wide = (layout::CARD_NAME.w * SCALE) as u32;
        if image.width() < name_wide {
            let strip = (layout::CARD_NAME.h * SCALE).round() as u32 + GAP;
            Self::Check(((image.height() - GAP) / strip) as usize)
        } else if image.height() > layout::CARD_TRAITS.h as u32 {
            Self::Traits
        } else {
            Self::Names
        }
    }
}

/// Reads the names it is given across the names row, two trait lines a card ("Trait" and
/// the name) across the taller traits row, and for an isolated read the next queued texts
/// (one per strip; with none queued, the names when all five are asked, else nothing).
/// Logs what it was asked.
struct FakeOcr {
    names: Vec<&'static str>,
    checks: Arc<Mutex<VecDeque<Vec<&'static str>>>>,
    asked: Arc<Mutex<Vec<Asked>>>,
}

impl TextReader for FakeOcr {
    fn read(&self, image: &RgbaImage) -> Result<Vec<OcrLine>, VisionError> {
        let word = |text: &str, x: f32, y: f32| OcrWord {
            text: text.to_owned(),
            x,
            y,
            w: 40.0,
            h: 20.0,
        };
        let asked = Asked::of(image);
        self.asked.lock().unwrap().push(asked);
        if let Asked::Check(n) = asked {
            let texts = self.checks.lock().unwrap().pop_front().unwrap_or_else(|| {
                if n == SHOP_SLOTS {
                    self.names.clone()
                } else {
                    vec![""; n]
                }
            });
            let pitch = layout::CARD_NAME.h * SCALE + GAP as f32;
            return Ok(vec![OcrLine {
                words: texts
                    .iter()
                    .enumerate()
                    .map(|(k, t)| word(t, 40.0, GAP as f32 + pitch * k as f32 + 40.0))
                    .collect(),
            }]);
        }
        // Each row is cropped and scaled; lay one word per card across it.
        let w = image.width() as f32 / SHOP_SLOTS as f32;
        if asked == Asked::Traits {
            let line = |y: f32, text: &dyn Fn(usize) -> String| OcrLine {
                words: (0..SHOP_SLOTS)
                    .map(|i| OcrWord {
                        w: 60.0,
                        ..word(&text(i), i as f32 * w + 30.0, y)
                    })
                    .collect(),
            };
            return Ok(vec![
                line(110.0, &|i| self.names[i].to_owned()),
                line(60.0, &|_| "Trait".to_owned()),
            ]);
        }
        Ok(vec![OcrLine {
            words: self
                .names
                .iter()
                .enumerate()
                .map(|(i, n)| word(n, i as f32 * w + 10.0, 5.0))
                .collect(),
        }])
    }
}

/// A reader over a [`FakeOcr`], and what it was asked.
struct Rig {
    reader: ShopReader,
    now: Instant,
    checks: Arc<Mutex<VecDeque<Vec<&'static str>>>>,
    asked: Arc<Mutex<Vec<Asked>>>,
}

impl Rig {
    fn new(names: [&'static str; SHOP_SLOTS]) -> Self {
        Self::with(names, ShopReader::new)
    }

    fn with(
        names: [&'static str; SHOP_SLOTS],
        make: fn(Box<dyn TextReader>) -> ShopReader,
    ) -> Self {
        let (checks, asked) = (Arc::default(), Arc::default());
        let reader = make(Box::new(FakeOcr {
            names: names.to_vec(),
            checks: Arc::clone(&checks),
            asked: Arc::clone(&asked),
        }));
        Self {
            reader,
            now: Instant::now(),
            checks,
            asked,
        }
    }

    fn read(&mut self, img: &RgbaImage) -> ShopRead {
        self.now += STILL;
        self.reader
            .read_band_at(img, 0, img.height(), self.now, |_| {})
            .unwrap()
    }

    /// Queues the texts of the next isolated read, one per strip.
    fn check_reads(&self, texts: Vec<&'static str>) {
        self.checks.lock().unwrap().push_back(texts);
    }

    /// What was asked since the last call.
    fn asked(&self) -> Vec<Asked> {
        std::mem::take(&mut *self.asked.lock().unwrap())
    }
}

const NAMES: [&str; SHOP_SLOTS] = ["Jinx", "Lux", "Akali", "Vi", "Nunu"];

/// A 3440×1440 frame: bright noise-free art, with the shop's dark gaps when `shop`.
fn frame(shop: bool, name_shade: [u8; SHOP_SLOTS]) -> RgbaImage {
    frame_on(Screen::new(3440, 1440), shop, name_shade)
}

/// A frame of `screen`'s size with the bottom HUD drawn where `screen` puts it, when `shop`:
/// the shop's dark gaps, the cards' name strips, and the Buy XP and Reroll buttons.
fn frame_on(screen: Screen, shop: bool, name_shade: [u8; SHOP_SLOTS]) -> RgbaImage {
    let mut img = RgbaImage::from_pixel(screen.width, screen.height, Rgba([140, 90, 200, 255]));
    let mut fill = |r: Spot, colour: Rgba<u8>| paint(&mut img, screen, r, colour);
    if shop {
        let first = layout::shop_card(0);
        let [left, right] = HUD_BUTTON_EDGES;
        fill(
            Spot::hud(first.x + left, first.y, right - left, first.h),
            Rgba([210, 180, 60, 255]),
        );
        // The Reroll button's label: dark text on the button.
        let label = reroll_text();
        fill(
            Spot::hud(label.x + 10.0, label.y + 10.0, label.w / 2.0, label.h / 2.0),
            Rgba([30, 20, 10, 255]),
        );
        for (i, shade) in name_shade.iter().enumerate() {
            let card = layout::shop_card(i);
            let gap = Spot::hud(
                card.x + card.w,
                card.y,
                layout::SHOP_CARD_PITCH - card.w,
                card.h,
            );
            fill(gap, Rgba([18, 30, 34, 255]));
            fill(layout::CARD_NAME.of(i), Rgba([*shade; 4]));
            // The name: a light bar whose place goes with the shade. An empty slot has none.
            if *shade > 0 {
                fill(name_bar(i, *shade), Rgba([255; 4]));
            }
        }
    }
    img
}

/// The bar standing for card `i`'s name at that shade.
fn name_bar(i: usize, shade: u8) -> Spot {
    let strip = layout::CARD_NAME.of(i);
    Spot::hud(
        strip.x + 10.0 + f32::from(shade) / 2.0,
        strip.y + 12.0,
        30.0,
        16.0,
    )
}

/// Paints `r` of `img` one colour, as `screen` places it.
fn paint(img: &mut RgbaImage, screen: Screen, r: Spot, colour: Rgba<u8>) {
    let Px { x, y, w, h } = r.floored(&screen);
    for yy in y..y + h {
        for xx in x..x + w {
            img.put_pixel(xx, yy, colour);
        }
    }
}

#[test]
fn a_hidden_shop_is_not_visible_and_not_read() {
    let mut rig = Rig::new(NAMES);
    assert!(!rig.read(&frame(false, [50; 5])).visible);
    assert_eq!(rig.asked(), []);
}

/// Dragging a unit swaps the shop's row for a flat Sell for… bar: dark and even where the
/// gaps are, but with no card frames and no Reroll button.
#[test]
fn the_sell_bar_is_not_the_shop() {
    let screen = Screen::new(3440, 1440);
    let mut img = frame(false, [50; 5]);
    let first = layout::shop_card(0);
    let bar = Spot::hud(
        first.x + HUD_BUTTON_EDGES[0] - 10.0,
        first.y - 10.0,
        layout::SHOP_CARD_PITCH * SHOP_SLOTS as f32 - HUD_BUTTON_EDGES[0] + 20.0,
        first.h + 10.0,
    );
    paint(&mut img, screen, bar, Rgba([18, 30, 34, 255]));
    assert!(!Rig::new(NAMES).read(&img).visible);
}

/// A unit dragged across the shop covers a gap; the shop is still there.
#[test]
fn a_shop_with_one_gap_covered_is_visible() {
    let screen = Screen::new(3440, 1440);
    let mut img = frame(true, [50; 5]);
    let card = layout::shop_card(0);
    let unit = Spot::hud(card.x + card.w - 60.0, card.y - 20.0, 120.0, 120.0);
    paint(&mut img, screen, unit, Rgba([230, 120, 200, 255]));
    assert!(Rig::new(NAMES).read(&img).visible);
    // Two covered gaps are something else on screen.
    let card = layout::shop_card(2);
    let unit = Spot::hud(card.x + card.w - 60.0, card.y - 20.0, 120.0, 120.0);
    paint(&mut img, screen, unit, Rgba([230, 120, 200, 255]));
    assert!(!Rig::new(NAMES).read(&img).visible);
}

#[test]
fn a_name_loses_the_strays_ocr_sees_around_it() {
    assert_eq!(clean_name(" Nidalee. "), "Nidalee");
    assert_eq!(clean_name(". K 'Sante."), "K'Sante");
    assert_eq!(clean_name("Kai'Sa"), "Kai'Sa");
    assert_eq!(clean_name("Renata Glasc"), "Renata Glasc");
    assert_eq!(clean_name(" . "), "");
}

#[test]
fn a_still_shop_is_read_once_and_settles() {
    let mut rig = Rig::new(NAMES);
    let first = rig.read(&frame(true, [50; 5]));
    assert!(first.visible);
    assert!(
        first.cards.iter().all(|c| c.changed),
        "nothing to compare yet"
    );
    assert_eq!(first.cards[0].name, "Jinx");
    assert!(first.cards.iter().all(|c| c.occupied && !c.confirmed));
    assert!(first.cards.iter().all(|c| c.traits.is_none()));
    assert_eq!(rig.asked(), [Asked::Names]);
    // The first still frame checks every name alone; they agree.
    let second = rig.read(&frame(true, [50; 5]));
    assert!(second.cards.iter().all(|c| !c.changed));
    assert_eq!(rig.asked(), [Asked::Check(5)]);
    assert!(second.cards.iter().all(|c| c.confirmed));
    assert_eq!(second.cards[4].name, "Nunu");
    // The next reads the trait lines.
    let third = rig.read(&frame(true, [50; 5]));
    assert_eq!(rig.asked(), [Asked::Traits]);
    assert_eq!(
        third.cards[0].traits.as_deref(),
        Some(&["Trait".to_owned(), "Jinx".to_owned()][..])
    );
    // Then nothing, until the trait lines' second read a moment later.
    for _ in 0..10 {
        let quiet = rig.read(&frame(true, [50; 5]));
        assert_eq!(quiet.cards[0].traits, third.cards[0].traits);
    }
    assert_eq!(rig.asked(), []);
    rig.read(&frame(true, [50; 5]));
    assert_eq!(rig.asked(), [Asked::Traits]);
    for _ in 0..30 {
        rig.read(&frame(true, [50; 5]));
    }
    assert_eq!(rig.asked(), [], "settled: no more OCR");
}

#[test]
fn faster_frames_clear_changes_before_ocr_and_leave_checks_spaced_out() {
    let mut rig = Rig::new(NAMES);
    let img = frame(true, [50; 5]);
    let moved = frame(true, [50, 50, 200, 50, 50]);
    rig.read(&img);
    rig.asked();
    let asked = rig.asked.clone();
    let start = rig.now + Duration::from_millis(17);
    let mut notified = false;
    rig.reader
        .read_band_at(&moved, 0, moved.height(), start, |changed| {
            assert_eq!(changed, [false, false, true, false, false]);
            assert!(asked.lock().unwrap().is_empty());
            notified = true;
        })
        .unwrap();
    assert!(notified);
    assert_eq!(rig.asked(), [Asked::Names]);
    for ms in [16, 33, 49, 50, 67, 99, 100, 117, 300, 649, 650] {
        rig.reader
            .read_band_at(
                &moved,
                0,
                moved.height(),
                start + Duration::from_millis(ms),
                |_| panic!("still"),
            )
            .unwrap();
        match ms {
            50 => assert_eq!(rig.asked(), [Asked::Check(5)]),
            100 | 650 => assert_eq!(rig.asked(), [Asked::Traits]),
            _ => assert!(rig.asked().is_empty(), "{ms} ms"),
        }
    }
}

#[test]
fn a_card_lit_by_the_cursor_or_a_glow_is_the_same_card() {
    let mut rig = Rig::new(NAMES);
    let shop = frame(true, [50; 5]);
    let screen = Screen::new(3440, 1440);
    // The plate brighter, a glow along its frame, the letters where they were.
    let lit = |shade: u8, glow: f32| {
        let mut img = shop.clone();
        let strip = layout::CARD_NAME.of(2);
        paint(&mut img, screen, strip, Rgba([shade, shade, shade, 255]));
        let edge = Spot::hud(strip.x + glow, strip.y + strip.h - 5.0, 80.0, 5.0);
        paint(&mut img, screen, edge, Rgba([180, 230, 255, 255]));
        paint(&mut img, screen, name_bar(2, 50), Rgba([255; 4]));
        img
    };
    let first = rig.read(&shop);
    let read = |rig: &mut Rig, img: &RgbaImage| {
        rig.now += STILL;
        rig.reader
            .read_band_at(img, 0, img.height(), rig.now, |_| panic!("the same card"))
            .unwrap()
    };
    rig.asked();
    for k in 0..20u8 {
        let got = read(&mut rig, &lit(60 + 10 * (k % 4), f32::from(k) * 5.0));
        assert!(!got.cards[2].changed && got.cards[2].confirmed);
        assert_eq!(got.cards[2].name, first.cards[2].name);
    }
    assert!(!rig.asked().contains(&Asked::Names));

    // Two reads that disagree: the row is read again in the new light, a few times at most.
    let mut rig = Rig::new(NAMES);
    rig.read(&shop);
    rig.asked();
    rig.check_reads(vec!["Jinx", "Lux", "Aka", "Vi", "Nunu"]);
    for k in 0..20 {
        read(&mut rig, &lit(60 + 10 * (k % 4), 0.0));
    }
    let rows = rig.asked().iter().filter(|a| **a == Asked::Names).count();
    assert_eq!(rows, usize::from(MAX_CHECKS));
}

#[test]
fn a_moved_cards_traits_wait_for_the_next_still_frame() {
    let mut rig = Rig::new(NAMES);
    for _ in 0..3 {
        rig.read(&frame(true, [50; 5]));
    }
    rig.asked();
    let rerolled = rig.read(&frame(true, [50, 50, 200, 50, 50]));
    assert_eq!(
        rerolled.cards.each_ref().map(|c| c.changed),
        [false, false, true, false, false]
    );
    assert!(rerolled.cards[2].traits.is_none() && !rerolled.cards[2].confirmed);
    assert!(rerolled.cards[0].traits.is_some(), "the others didn't move");
    assert!(rerolled.cards[0].confirmed);
    rig.check_reads(vec!["Akali"]);
    let checked = rig.read(&frame(true, [50, 50, 200, 50, 50]));
    assert!(checked.cards[2].confirmed);
    let settled = rig.read(&frame(true, [50, 50, 200, 50, 50]));
    assert!(settled.cards[2].traits.is_some());
    assert_eq!(rig.asked(), [Asked::Names, Asked::Check(1), Asked::Traits]);
}

/// OCR that fails its `nth` call, and reads as [`FakeOcr`] otherwise.
struct FailingOcr {
    ocr: FakeOcr,
    nth: usize,
}

impl TextReader for FailingOcr {
    fn read(&self, image: &RgbaImage) -> Result<Vec<OcrLine>, VisionError> {
        let lines = self.ocr.read(image)?;
        if self.ocr.asked.lock().unwrap().len() == self.nth {
            return Err(VisionError::Ocr("failed".into()));
        }
        Ok(lines)
    }
}

/// Whichever of a card's reads fails, the next frame does it again, and the shop ends up as
/// if it hadn't.
#[test]
fn a_failed_read_is_done_again_on_the_next_frame() {
    let img = frame(true, [50; 5]);
    for (nth, failed) in [Asked::Names, Asked::Check(5), Asked::Traits]
        .into_iter()
        .enumerate()
    {
        let asked: Arc<Mutex<Vec<Asked>>> = Arc::default();
        let mut reader = ShopReader::new(Box::new(FailingOcr {
            ocr: FakeOcr {
                names: NAMES.to_vec(),
                checks: Arc::default(),
                asked: Arc::clone(&asked),
            },
            nth: nth + 1,
        }));
        let mut now = Instant::now();
        let mut last = Ok(ShopRead::default());
        for k in 0..4 {
            now += STILL;
            last = reader.read_band_at(&img, 0, img.height(), now, |_| {});
            assert_eq!(last.is_err(), k == nth, "{failed:?} failing, frame {k}");
        }
        let mut want = vec![Asked::Names, Asked::Check(5), Asked::Traits];
        want.insert(nth, failed);
        assert_eq!(*asked.lock().unwrap(), want);
        for (card, name) in last.unwrap().cards.iter().zip(NAMES) {
            assert_eq!(card.name, name);
            assert!(card.confirmed && card.traits.is_some());
        }
    }
}

/// It is a card, not an empty slot, whether or not anything is read.
#[test]
fn a_card_the_row_misses_is_read_alone_at_once() {
    let mut rig = Rig::new(["Malzahar", "Sett", "Garen", "", "Mel"]);
    rig.check_reads(vec!["Vi"]);
    let read = rig.read(&frame(true, [50; 5]));
    assert_eq!(rig.asked(), [Asked::Names, Asked::Check(1)]);
    assert_eq!(read.cards[3].name, "Vi");
    assert!(read.cards[3].occupied);
    assert!(!read.cards[3].confirmed, "one read of it so far");
    // Unread alone too: still a card, with no name.
    let mut rig = Rig::new(["Malzahar", "Sett", "Garen", "", "Mel"]);
    let read = rig.read(&frame(true, [50; 5]));
    assert!(read.cards[3].occupied && read.cards[3].name.is_empty());
}

#[test]
fn an_empty_slot_is_not_a_card_and_not_read_again() {
    let mut rig = Rig::new(["Jinx", "", "Akali", "Vi", "Nunu"]);
    let read = rig.read(&frame(true, [50, 0, 50, 50, 50]));
    assert!(!read.cards[1].occupied && read.cards[1].name.is_empty());
    assert!(read.cards[0].occupied);
    assert_eq!(rig.asked(), [Asked::Names]);
    rig.check_reads(vec!["Jinx", "Akali", "Vi", "Nunu"]);
    rig.read(&frame(true, [50, 0, 50, 50, 50]));
    assert_eq!(rig.asked(), [Asked::Check(4)], "only the cards");
}

/// There are no trait lines in an empty slot to wait for.
#[test]
fn a_bought_card_asks_for_no_trait_lines() {
    let mut rig = Rig::new(NAMES);
    for _ in 0..40 {
        rig.read(&frame(true, [50; 5]));
    }
    rig.asked();
    rig.read(&frame(true, [50, 0, 50, 50, 50]));
    for _ in 0..40 {
        let read = rig.read(&frame(true, [50, 0, 50, 50, 50]));
        assert!(read.cards[1].traits.is_none() && read.cards[0].traits.is_some());
    }
    assert_eq!(rig.asked(), [Asked::Names]);
}

/// Each frame of a slow fade moves too few of the letters to tell, but they add up since the name
/// was read.
#[test]
fn a_card_that_fades_in_slowly_changes_when_its_name_is_read_afresh() {
    let mut rig = Rig::new(NAMES);
    rig.read(&frame(true, [50; 5]));
    let (mut changes, mut last_change) = (0, 0);
    for k in 1..=40u8 {
        rig.asked();
        // The letters a pixel further on.
        let read = rig.read(&frame(true, [50, 50, 50 + 2 * k, 50, 50]));
        let afresh = rig.asked().contains(&Asked::Names);
        let changed = read.cards.map(|c| c.changed);
        assert_eq!(changed, [false, false, afresh, false, false], "frame {k}");
        if afresh {
            (changes, last_change) = (changes + 1, k);
        }
    }
    assert!(changes > 0 && changes < last_change, "not every frame");
}

#[test]
fn a_name_the_reads_disagree_on_is_read_again_a_few_times() {
    let mut rig = Rig::new(NAMES);
    rig.read(&frame(true, [50; 5]));
    rig.check_reads(vec!["Jinx", "Lux", "Akali", "Yi", "Nunu"]);
    let read = rig.read(&frame(true, [50; 5]));
    assert!(!read.cards[3].confirmed && read.cards[0].confirmed);
    assert_eq!(read.cards[3].name, "Vi", "the row's read stands");
    rig.asked();
    for _ in 0..100 {
        rig.check_reads(vec!["Yi"]);
        rig.read(&frame(true, [50; 5]));
    }
    let checks = rig
        .asked()
        .into_iter()
        .filter(|a| *a == Asked::Check(1))
        .count();
    assert_eq!(checks, usize::from(MAX_CHECKS - 1));
    // A later read that agrees confirms it.
    let mut rig = Rig::new(NAMES);
    rig.read(&frame(true, [50; 5]));
    rig.check_reads(vec!["Jinx", "Lux", "Akali", "", "Nunu"]);
    rig.read(&frame(true, [50; 5]));
    rig.check_reads(vec!["Vi"]);
    let mut confirmed = false;
    for _ in 0..30 {
        confirmed |= rig.read(&frame(true, [50; 5])).cards[3].confirmed;
    }
    assert!(confirmed);
}

/// A tooltip over a card's trait lines: the lines read under it don't stand once it goes.
#[test]
fn trait_lines_belong_to_how_the_card_looked() {
    let screen = Screen::new(3440, 1440);
    let shop = frame(true, [50; 5]);
    let mut covered = shop.clone();
    let lines = layout::CARD_TRAITS.of(1);
    paint(&mut covered, screen, lines, Rgba([240, 240, 240, 255]));
    let mut rig = Rig::new(NAMES);
    for _ in 0..3 {
        rig.read(&covered);
    }
    assert!(rig.read(&covered).cards[1].traits.is_some());
    let gone = rig.read(&shop);
    assert!(!gone.cards[1].changed, "the name strip didn't move");
    assert!(gone.cards[1].traits.is_none());
    assert!(gone.cards[0].traits.is_some());
    rig.asked();
    for _ in 0..11 {
        rig.read(&shop);
    }
    assert!(rig.asked().contains(&Asked::Traits));
    assert!(rig.read(&shop).cards[1].traits.is_some());
}

#[test]
fn a_hidden_shop_forgets_what_it_read() {
    let mut rig = Rig::new(NAMES);
    for _ in 0..3 {
        rig.read(&frame(true, [50; 5]));
    }
    assert!(!rig.read(&frame(false, [50; 5])).visible);
    rig.asked();
    let back = rig.read(&frame(true, [50; 5]));
    assert_eq!(rig.asked(), [Asked::Names], "read fresh");
    assert!(
        back.cards
            .iter()
            .all(|c| c.changed && !c.confirmed && c.traits.is_none())
    );
}

#[test]
fn names_only_never_reads_trait_lines() {
    let mut rig = Rig::with(NAMES, ShopReader::names_only);
    for _ in 0..40 {
        assert!(
            rig.read(&frame(true, [50; 5]))
                .cards
                .iter()
                .all(|c| c.traits.is_none())
        );
    }
    assert!(!rig.asked().contains(&Asked::Traits));
}

#[test]
fn trait_lines_can_be_turned_off_and_on_again() {
    let mut rig = Rig::with(NAMES, ShopReader::new);
    let shop = frame(true, [50; 5]);
    let lines = |rig: &mut Rig| {
        let reads: Vec<_> = (0..40).map(|_| rig.read(&shop)).collect();
        let last = &reads[39].cards;
        assert!(last.iter().all(|c| c.confirmed), "the names go on");
        (
            rig.asked().contains(&Asked::Traits),
            last.iter().all(|c| c.traits.is_some()),
        )
    };
    assert_eq!(lines(&mut rig), (true, true));
    rig.reader.set_traits(false);
    assert_eq!(lines(&mut rig), (false, false));
    rig.reader.set_traits(true);
    assert_eq!(lines(&mut rig), (true, true));
}

/// Card 0's left edge, in pixels of a 3440-wide frame.
fn card_x(read: &ShopRead) -> f32 {
    read.cards[0].rect[0] * 3440.0
}

/// Where a frame's shop is found to the pixel, from scratch.
fn found_x(img: &RgbaImage) -> f32 {
    card_x(&Rig::new(NAMES).read(img))
}

/// A capture that restarts mid-game puts the marks back exactly where they were.
#[test]
fn reset_keeps_the_huds_place() {
    let base = Screen::new(3440, 1440);
    let mut rig = Rig::new(NAMES);
    let before = card_x(&rig.read(&frame_on(base.with_hud(-89.0), true, [50; 5])));
    rig.reader.reset();
    let after = rig.read(&frame_on(base.with_hud(-87.0), true, [50; 5]));
    assert!(after.visible);
    assert_eq!(card_x(&after), before);
}

/// The HUD drawn somewhere else (a new game): the cards aren't read at the old place, and
/// the new one is trusted once it has been found there for a while.
#[test]
fn a_moved_hud_reads_hidden_until_it_is_confirmed() {
    let base = Screen::new(3440, 1440);
    let mut rig = Rig::new(NAMES);
    for _ in 0..3 {
        assert!(
            rig.read(&frame_on(base.with_hud(-89.0), true, [50; 5]))
                .visible
        );
    }
    let moved = frame_on(base.with_hud(40.0), true, [50; 5]);
    let from = rig.now + STILL;
    while !rig.read(&moved).visible {
        assert!(rig.now - from < HUD_MOVE, "never found again");
    }
    assert_eq!(rig.now - from, HUD_MOVE);
    assert_eq!(card_x(&rig.read(&moved)), found_x(&moved));
}

/// Something over the shop for a while doesn't move it, whatever it lines up with.
#[test]
fn a_covered_shop_comes_back_on_the_same_pixel() {
    let base = Screen::new(3440, 1440).with_hud(-89.0);
    let shop = frame_on(base, true, [50; 5]);
    let mut rig = Rig::new(NAMES);
    let before = card_x(&rig.read(&shop));
    // As a tooltip once did: its own shade in three gaps, and dark columns that pass for
    // gaps 16 px over.
    let mut covered = shop.clone();
    let mut fill = |r: Spot, shade: u8| {
        paint(&mut covered, base, r, Rgba([shade, shade, shade, 255]));
    };
    for i in 0..3 {
        let card = layout::shop_card(i);
        let width = layout::SHOP_CARD_PITCH - card.w;
        let gap = Spot::hud(card.x + card.w, card.y, width, card.h);
        fill(gap, 60);
        fill(gap.offset(16.0, 0.0), 20);
    }
    assert!(
        found_x(&covered) - before > HUD_JITTER_PX,
        "the search is fooled"
    );
    for _ in 0..60 {
        assert!(!rig.read(&covered).visible);
    }
    let after = rig.read(&shop);
    assert!(after.visible);
    assert_eq!(card_x(&after), before);
}

#[test]
fn a_band_that_cant_be_a_frame_reads_as_no_shop() {
    let mut rig = Rig::new(NAMES);
    let img = frame(true, [50; 5]);
    for (band, top, height) in [
        (RgbaImage::new(0, 0), 0, 1440),
        (img.clone(), 0, 0),
        (img.clone(), 10, 1440),
        (img.clone(), u32::MAX, 1440),
    ] {
        let read = rig.reader.read_band(&band, top, height).unwrap();
        assert!(!read.visible);
        assert!(
            read.cards
                .iter()
                .all(|c| c.rect.iter().all(|v| v.is_finite()))
        );
    }
    assert_eq!(rig.asked(), []);
}

#[test]
fn rects_are_clipped_at_both_ends() {
    let [x, y, w, h] = norm_rect(
        Bbox {
            x: -50.0,
            y: 90.0,
            w: 100.0,
            h: 20.0,
        },
        (100, 100),
    );
    for (got, want) in [x, y, w, h].iter().zip([0.0, 0.9, 0.5, 0.1]) {
        assert!((got - want).abs() < 1e-6, "{got} for {want}");
    }
    let [x, _, w, _] = norm_rect(
        Bbox {
            x: 120.0,
            y: 0.0,
            w: 10.0,
            h: 10.0,
        },
        (100, 100),
    );
    assert_eq!((x, w), (1.0, 0.0));
}

/// Real shop cuts (the game-state reader's locked shop cases), at their own size and
/// resampled as a 16:9 window 1080 and 720 tall draws them, anti-aliased edges and all: the
/// shop is found, its cards placed, and each slot's occupancy right.
#[test]
fn real_shops_are_found_at_smaller_sizes() {
    use image::imageops::{self, FilterType};
    let Some(dir) = buddy_cases::dir("cases/shop") else {
        return;
    };
    let mut cases = 0;
    for entry in std::fs::read_dir(&dir).expect("the shop cases") {
        let png = entry.unwrap().path();
        if png.extension().is_none_or(|x| x != "png") {
            continue;
        }
        let json: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(png.with_extension("json")).unwrap())
                .unwrap();
        let Some(want) = json["expect"]["shop"].as_array() else {
            continue;
        };
        let occupied: Vec<bool> = want.iter().map(|s| !s["name"].is_null()).collect();
        let cut = image::open(&png).unwrap().to_rgba8();
        let meta = &json["meta"];
        let (top, fw, fh) = (
            meta["y"].as_u64().unwrap() as u32,
            meta["frame_width"].as_u64().unwrap() as u32,
            meta["frame_height"].as_u64().unwrap() as u32,
        );
        cases += 1;
        // Where the cards are at full size, as a fraction of the 16:9 window: the same at any size.
        let mut native_x = None;
        for h in [fh, 1080, 720] {
            let cw = (fh * 16 / 9).min(fw);
            let crop = imageops::crop_imm(&cut, (fw - cw) / 2, 0, cw, cut.height()).to_image();
            let s = h as f32 / fh as f32;
            let new_top = (top as f32 * s).round() as u32;
            let w = (cw as f32 * s).round() as u32;
            let band = imageops::resize(&crop, w, h - new_top, FilterType::Triangle);
            let mut rig = Rig::new(NAMES);
            let read = rig.reader.read_band(&band, new_top, h).unwrap();
            let name = png.display();
            assert!(read.visible, "{name} at {h}");
            let got: Vec<bool> = read.cards.iter().map(|c| c.occupied).collect();
            assert_eq!(got, occupied, "{name} at {h}");
            let screen = Screen::new(w, h);
            let want_x = *native_x.get_or_insert(read.cards[0].rect[0]);
            assert!(
                (read.cards[0].rect[0] - want_x).abs() * w as f32 <= screen.units(4.0) + 1.0,
                "{name} at {h}: card 0 at {}, want {want_x}",
                read.cards[0].rect[0]
            );
        }
    }
    assert!(cases >= 5, "only {cases} shop cases");
}

/// The frame's [`rows`], as a capture would copy them.
fn band(img: &RgbaImage) -> (RgbaImage, u32) {
    let r = rows(img.width(), img.height());
    let band = image::imageops::crop_imm(img, 0, r.start, img.width(), r.end - r.start);
    (band.to_image(), r.start)
}

#[test]
fn the_shop_rows_read_the_same_as_the_whole_frame() {
    let frames = [
        frame(true, [50; 5]),
        frame(true, [50; 5]),
        frame(true, [50, 50, 200, 50, 50]),
        frame(false, [50; 5]),
        frame(true, [90; 5]),
    ];
    let (mut whole, mut banded) = (Rig::new(NAMES), Rig::new(NAMES));
    let mut now = Instant::now();
    for img in &frames {
        now += STILL;
        let (b, top) = band(img);
        assert!(
            b.height() * 5 < img.height(),
            "the band is a small part of the frame"
        );
        let mut a = whole
            .reader
            .read_band_at(img, 0, img.height(), now, |_| {})
            .unwrap();
        let mut c = banded
            .reader
            .read_band_at(&b, top, img.height(), now, |_| {})
            .unwrap();
        (a.ms, c.ms) = (0.0, 0.0);
        assert_eq!(a, c);
    }
    assert_eq!(whole.asked(), banded.asked());
}

/// The finds in a real game are a pixel or so either way, sometimes for a whole shop: the
/// cards stay on the pixel they were first placed on, a whole one, for all of them.
#[test]
fn jittered_frames_keep_the_cards_still() {
    let base = Screen::new(3440, 1440);
    let mut rig = Rig::new(NAMES);
    let mut first = None;
    for (dx, frames) in [
        (-89.0, 1),
        (-88.0, 80),
        (-90.0, 80),
        (-86.0, 80),
        (-89.0, 5),
    ] {
        let img = frame_on(base.with_hud(dx), true, [50; 5]);
        for _ in 0..frames {
            let read = rig.read(&img);
            assert!(read.visible, "at {dx}");
            let rects = read.cards.map(|c| c.rect);
            assert_eq!(*first.get_or_insert(rects), rects, "at {dx}");
        }
    }
    let x = first.unwrap()[0][0] * 3440.0;
    assert!((x - x.round()).abs() < 1e-2, "{x}");
}

/// The game doesn't always draw the bottom HUD centred: the shop is found wherever it is
/// within reach, on any window size, and the cards are placed and read there.
#[test]
fn the_shop_is_found_where_the_hud_is_drawn() {
    for (width, height) in [(3440, 1440), (1920, 1080)] {
        for dx in [0.0, -90.0, 100.0] {
            let screen = Screen::new(width, height).with_hud(dx);
            let read = Rig::new(NAMES).read(&frame_on(screen, true, [50; 5]));
            assert!(read.visible, "{width}x{height} at {dx}");
            for (i, card) in read.cards.iter().enumerate() {
                let want = layout::shop_card(i).bbox(&screen);
                let [x, y, w, h] = card.rect;
                let (x, w) = (x * width as f32, w * width as f32);
                let (y, h) = (y * height as f32, h * height as f32);
                // Only x is looked for, to within what an edge may be off by.
                let off = [y - want.y, w - want.w, h - want.h];
                assert!(
                    (x - want.x).abs() <= screen.units(2.0) + 0.01
                        && off.iter().all(|d| d.abs() <= 0.01),
                    "{width}x{height} at {dx}: card {i} at {:?}, want {want:?}",
                    [x, y, w, h]
                );
            }
            assert_eq!(read.cards[0].name, "Jinx");

            let hidden = Rig::new(NAMES).read(&frame_on(screen, false, [50; 5]));
            assert!(!hidden.visible, "{width}x{height} at {dx}: no shop");
        }
    }
}
