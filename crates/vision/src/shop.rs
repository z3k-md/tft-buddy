//! The fast shop reader for the shop marks: the five cards' names and trait lines, whether each
//! card just changed, and whether the shop is on screen at all.
//!
//! It runs on every frame, and text recognition is slow, so what can be told from pixels is: where
//! the shop is and that it's there (`hud.rs`), and whether a slot is empty or its card another one
//! ([`look`]). Text is read only for what those say is new, the names first:
//!
//! - The **names row** is read in one go, on the very frame a card changes.
//! - A card the row read nothing on is read **alone** on the same frame. Every other card gets the
//!   same read on a still frame, and a name both agree on is [`CardRead::confirmed`]: one read kept
//!   for many frames is still one read, and only an independent one confirms it.
//! - The **trait lines** wait for a still frame of their own, so the marks never wait on them.
//!
//! What was read holds only for the card it was read from ([`card`]), and a hidden shop forgets it
//! all. Matching names to champions is the caller's.

mod card;
mod look;
mod sheet;
#[cfg(test)]
mod tests;

use std::ops::Range;
use std::time::{Duration, Instant};

use image::RgbaImage;

use self::card::{Card, MAX_CHECKS};
use self::look::Look;
use self::sheet::Sheet;
use crate::band::Band;
use crate::hud::HudLock;
pub use crate::hud::hud_offset;
use crate::layout::{self, SHOP_SLOTS, Screen, Spot};
use crate::ocr::{OcrLine, TextReader, lines_in, prepare, text_in};
use crate::{Bbox, VisionError};

/// How long after the last read a frame counts as still: the worker is left free for the next roll
/// before names are checked and then traits.
const STILL: Duration = Duration::from_millis(50);
/// How long after the last read an uncertain one is done again: time for a fade to finish, or
/// for whatever covered the card to go.
const RETRY: Duration = Duration::from_millis(550);

/// One card as read.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CardRead {
    /// The text of the card's name strip, trimmed; empty when nothing was read.
    pub name: String,
    /// A card is in the slot, from its pixels: false only for an empty (bought) slot. A card
    /// whose name didn't read is still occupied.
    pub occupied: bool,
    /// Two independent reads of the name agree: the row's, and the card's alone.
    pub confirmed: bool,
    /// The letters of the card's name moved since the previous frame.
    pub changed: bool,
    /// The text of the card's trait lines, top to bottom, each trimmed: `None` until a still
    /// frame has read them for the card now shown, as it looks now.
    pub traits: Option<Vec<String>>,
    /// The whole card as fractions of the frame: x, y, w, h.
    pub rect: [f32; 4],
}

/// One read of the shop.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ShopRead {
    /// The shop is on screen. When false the cards carry no meaning.
    pub visible: bool,
    /// Left to right.
    pub cards: [CardRead; SHOP_SLOTS],
    /// The names row was read on this frame, rather than reused.
    pub ocr_ran: bool,
    /// The trait lines were read on this frame.
    pub traits_ran: bool,
    /// How long the read took, ms.
    pub ms: f32,
}

pub struct ShopReader {
    ocr: Box<dyn TextReader>,
    /// Read trait lines too, or only names.
    traits_on: bool,
    /// The frame size everything below belongs to.
    size: (u32, u32),
    /// Where the bottom HUD is, locked once found.
    hud: HudLock,
    known: Known,
}

/// What has been read of the shop on screen, all forgotten together.
#[derive(Default)]
struct Known {
    cards: [Card; SHOP_SLOTS],
    /// Reads of the names row since a card last changed.
    rereads: u8,
    /// Frame time of the last text recognition.
    last_ocr: Option<Instant>,
}

/// The shop in one frame.
struct Shop<'a> {
    img: Band<'a>,
    /// With the HUD where the shop was found.
    screen: Screen,
    looks: [Look; SHOP_SLOTS],
}

/// Which of the rows were read on a frame.
struct Ran {
    names: bool,
    traits: bool,
}

impl Known {
    /// The slots of which something is true, given how their cards look now.
    fn slots(&self, shop: &Shop<'_>, is: impl Fn(&Card, &Look) -> bool) -> Vec<usize> {
        let seen = self.cards.iter().zip(&shop.looks).enumerate();
        seen.filter(|(_, (card, look))| is(card, look))
            .map(|(slot, _)| slot)
            .collect()
    }

    fn any(&self, shop: &Shop<'_>, is: impl Fn(&Card, &Look) -> bool) -> bool {
        let mut seen = self.cards.iter().zip(&shop.looks);
        seen.any(|(card, look)| is(card, look))
    }
}

impl ShopReader {
    pub fn new(ocr: Box<dyn TextReader>) -> Self {
        Self {
            ocr,
            traits_on: true,
            size: (0, 0),
            hud: HudLock::default(),
            known: Known::default(),
        }
    }

    /// A reader of the cards' names alone, never their trait lines.
    pub fn names_only(ocr: Box<dyn TextReader>) -> Self {
        Self {
            traits_on: false,
            ..Self::new(ocr)
        }
    }

    /// Reads trait lines too from the next frame on, or no longer.
    pub fn set_traits(&mut self, on: bool) {
        if std::mem::replace(&mut self.traits_on, on) != on {
            self.known.cards.iter_mut().for_each(Card::forget_traits);
        }
    }

    /// Drops every read: the next frame's names are read from scratch. The HUD's place stays, so
    /// a capture that restarts mid-game puts the marks back on the same pixel.
    pub fn reset(&mut self) {
        self.known = Known::default();
    }

    /// Reads a band of a frame: `band` holds rows `top..` of a frame `full_height` tall, and
    /// must cover [`rows`] for the reads to mean anything. A band that can't be part of such a
    /// frame (empty, or running past its bottom) reads as no shop.
    pub fn read_band(
        &mut self,
        band: &RgbaImage,
        top: u32,
        full_height: u32,
    ) -> Result<ShopRead, VisionError> {
        self.read_band_at(band, top, full_height, Instant::now(), |_| {})
    }

    /// [`ShopReader::read_band`] at a given frame time. When cards have changed, `on_change` hears
    /// which are to be read afresh before they are, so their old marks can go at once.
    pub fn read_band_at(
        &mut self,
        band: &RgbaImage,
        top: u32,
        full_height: u32,
        now: Instant,
        on_change: impl FnOnce([bool; SHOP_SLOTS]),
    ) -> Result<ShopRead, VisionError> {
        let started = Instant::now();
        let mut read = match Band::new(band.into(), top, full_height) {
            Some(img) => self.read_frame(img, now, on_change)?,
            None => {
                self.start_over((0, 0));
                ShopRead::default()
            }
        };
        read.ms = started.elapsed().as_secs_f32() * 1000.0;
        Ok(read)
    }

    fn start_over(&mut self, size: (u32, u32)) {
        self.size = size;
        self.hud = HudLock::default();
        self.reset();
    }

    fn read_frame(
        &mut self,
        img: Band<'_>,
        now: Instant,
        on_change: impl FnOnce([bool; SHOP_SLOTS]),
    ) -> Result<ShopRead, VisionError> {
        let screen = img.screen();
        let size = (screen.width, screen.height);
        if size != self.size {
            self.start_over(size);
        }
        let visible = {
            let _span = buddy_perf::span("shop.find");
            self.hud.see(img, now)
        };
        let screen = screen.with_hud(self.hud.px() / screen.scale);
        let rects: [_; SHOP_SLOTS] =
            std::array::from_fn(|i| norm_rect(layout::shop_card(i).bbox(&screen), size));
        if !visible {
            self.reset();
            return Ok(ShopRead {
                cards: rects.map(|rect| CardRead {
                    rect,
                    ..CardRead::default()
                }),
                ..ShopRead::default()
            });
        }

        let looks = {
            let _span = buddy_perf::span("shop.looks");
            std::array::from_fn(|i| Look::of(img, &screen, i, self.traits_on))
        };
        let shop = Shop { img, screen, looks };
        let ran = self.read_due(&shop, now, on_change)?;
        let cards = &mut self.known.cards;
        Ok(ShopRead {
            visible,
            cards: std::array::from_fn(|i| cards[i].end_frame(&looks[i], rects[i])),
            ocr_ran: ran.names,
            traits_ran: ran.traits,
            ms: 0.0,
        })
    }

    /// Reads what the cards' looks call for: at once what the marks wait on, and the rest on still
    /// frames, one thing on each.
    fn read_due(
        &mut self,
        shop: &Shop<'_>,
        now: Instant,
        on_change: impl FnOnce([bool; SHOP_SLOTS]),
    ) -> Result<Ran, VisionError> {
        let last_ocr = self.known.last_ocr;
        let quiet = last_ocr.map_or(Duration::ZERO, |at| now.saturating_duration_since(at));
        let (still, retry) = (quiet >= STILL, quiet >= RETRY);

        let outdated = std::array::from_fn(|i| self.known.cards[i].outdated(&shop.looks[i]));
        let any_outdated = outdated.contains(&true);
        if any_outdated {
            self.known.rereads = 0;
            on_change(outdated);
        }
        let relit = still && self.known.rereads < MAX_CHECKS && self.known.any(shop, Card::relit);
        let names = any_outdated || relit;
        if names {
            self.known.rereads += u8::from(relit);
            self.read_names(shop)?;
        }

        let spare = still && !names;
        let mut alone = self.known.slots(shop, Card::unread);
        if alone.is_empty() && spare {
            alone = self.known.slots(shop, |c, look| c.check_due(look, retry));
        }
        if !alone.is_empty() {
            self.read_alone(shop, &alone)?;
        }

        let traits = spare
            && alone.is_empty()
            && self.traits_on
            && self.known.any(shop, |c, look| c.traits_due(look, retry));
        if traits {
            self.read_traits(shop)?;
        }

        if names || traits || !alone.is_empty() {
            self.known.last_ocr = Some(now);
        }
        Ok(Ran { names, traits })
    }

    fn read_names(&mut self, shop: &Shop<'_>) -> Result<(), VisionError> {
        let _span = buddy_perf::span("shop.names");
        let lines = self.read_row(shop, layout::CARD_NAME)?;
        for (i, card) in self.known.cards.iter_mut().enumerate() {
            let strip = layout::card_part(i, layout::CARD_NAME).bbox(&shop.screen);
            card.named(&shop.looks[i], clean_name(&text_in(&lines, &strip)));
        }
        Ok(())
    }

    fn read_traits(&mut self, shop: &Shop<'_>) -> Result<(), VisionError> {
        let _span = buddy_perf::span("shop.traits");
        let lines = self.read_row(shop, layout::CARD_TRAITS)?;
        for (i, card) in self.known.cards.iter_mut().enumerate() {
            let part = layout::card_part(i, layout::CARD_TRAITS).bbox(&shop.screen);
            card.lined(&shop.looks[i], lines_in(&lines, &part));
        }
        Ok(())
    }

    /// Reads those slots' names apart from the row, together on one [`Sheet`].
    fn read_alone(&mut self, shop: &Shop<'_>, slots: &[usize]) -> Result<(), VisionError> {
        let _span = buddy_perf::span("shop.check");
        let names = match Sheet::of(shop.img, &shop.screen, slots) {
            Some(sheet) => {
                let lines = self.ocr.read(&sheet.image)?;
                let name = |k| clean_name(&sheet.text(&lines, k));
                (0..slots.len()).map(name).collect()
            }
            None => vec![String::new(); slots.len()],
        };
        for (&i, name) in slots.iter().zip(names) {
            self.known.cards[i].checked(&shop.looks[i], name);
        }
        Ok(())
    }

    /// Reads the strip across all five cards that holds `part` of each. The words come back in the
    /// frame's coordinates.
    fn read_row(&self, shop: &Shop<'_>, part: Spot) -> Result<Vec<OcrLine>, VisionError> {
        let row = Spot {
            w: layout::SHOP_CARD_PITCH * SHOP_SLOTS as f32,
            x: layout::SHOP_CARD.x,
            ..layout::card_part(0, part)
        }
        .floored(&shop.screen);
        let Some(crop) = shop.img.crop_to_read(row) else {
            return Ok(Vec::new());
        };
        let scale = ROW_SCALE / shop.screen.scale;
        let mut lines = self.ocr.read(&prepare(&crop, scale))?;
        for word in lines.iter_mut().flat_map(|line| &mut line.words) {
            word.x = row.x as f32 + word.x / scale;
            word.y = row.y as f32 + word.y / scale;
            word.w /= scale;
            word.h /= scale;
        }
        Ok(lines)
    }
}

/// A row's enlargement before it's read, from reference units.
const ROW_SCALE: f32 = 1.5;

/// A card's name as read, without the stray marks OCR picks up at its ends (a trailing `.`
/// from the strip's edge) and the space it sees before an apostrophe ("K 'Sante"): no unit's
/// name starts or ends with punctuation, or has a word starting with an apostrophe.
fn clean_name(text: &str) -> String {
    text.trim_matches(|c: char| !c.is_alphanumeric())
        .replace(" '", "'")
}

/// A box as fractions of a frame of that size, clipped to it at both ends: x, y, w, h.
fn norm_rect(b: Bbox, (width, height): (u32, u32)) -> [f32; 4] {
    let (w, h) = (width as f32, height as f32);
    let x0 = (b.x / w).clamp(0.0, 1.0);
    let y0 = (b.y / h).clamp(0.0, 1.0);
    let x1 = ((b.x + b.w) / w).clamp(x0, 1.0);
    let y1 = ((b.y + b.h) / h).clamp(y0, 1.0);
    [x0, y0, x1 - x0, y1 - y0]
}

/// The rows of a `width`×`height` frame the shop reader looks at, all [`ShopReader::read_band`]
/// needs: the shop's row to the bottom of the frame, with a little above it against rounding.
pub fn rows(width: u32, height: u32) -> Range<u32> {
    const MARGIN: u32 = 4;
    let top = Screen::new(width, height).units(layout::SHOP_CARD.y);
    (top as u32).saturating_sub(MARGIN).min(height)..height
}
