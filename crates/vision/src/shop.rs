//! The fast shop reader for the team planner's shop marks: the five cards' names, whether each
//! card just changed, and whether the shop is on screen at all.
//!
//! - **Visibility is geometry, not text.** The open shop draws sharp card and button frames,
//!   four dark, even gaps between its cards, and the Reroll button's label. Carousels, augment
//!   and item choices, scouting and loading screens put game art there instead, and dragging a
//!   unit swaps the whole row for a flat Sell for… bar, so the shop counts as hidden unless the
//!   frames, the label and at least three of the gaps (a dragged unit can cover one) are there.
//!   The shop doesn't move within a game, so its place is locked to the pixel where it is first
//!   found ([`HudLock`]) and every later frame only checks that it is still there.
//! - **Occupancy is pixels, not text.** A bought card leaves a near-black slot with no name
//!   plate; any card has one. So a card whose name doesn't read is still a card
//!   ([`CardRead::occupied`]), never taken for an empty slot.
//! - **Change detection is per card, and looks at the letters.** Each card's name strip is
//!   boiled down to where its letters are ([`Ink`]), judged against the plate around them. The
//!   plate brightens under the cursor, and a glow circles a card that would star a unit up for
//!   as long as it is offered; neither moves a letter. A card whose letters moved since the
//!   previous frame is `changed` (a reroll, a buy). Drop the old mark before reading the new
//!   name.
//! - **OCR runs only when something changed.** The names row is read once whenever any card's
//!   letters differ from the ones the cached names were read from, and a few times more while a
//!   card's two reads disagree and it looks different since (it was fading in); a still shop costs
//!   a crop and a few signatures per frame. A card whose name the row missed is read again at once,
//!   alone, on a cleaned-up crop: short names ("Vi") on busy plates read that way. Every other card
//!   gets the same isolated read on a still frame, and a name both reads agree on is
//!   [`CardRead::confirmed`]: one cached read of a still card is one read, however many frames show
//!   it, and only a second, independent one confirms it.
//! - **Trait lines wait for a still shop.** Each card's trait lines (where a lobby trait such
//!   as Set 19's Collab shows) are read in one OCR call on a still frame, never on a frame the
//!   names are read for a reroll, so the marks never wait on them. They belong to both the
//!   card's name strip and its trait lines as they looked then: a card that moved since, or a
//!   tooltip over its lines, has no traits until a later still frame reads them again. A still
//!   card's lines are read twice, a moment apart, in case the first read caught something over
//!   them.
//! - **A hidden shop forgets.** Whatever was cached is dropped while the shop is hidden, so the
//!   shop is read afresh when it comes back.
//!
//! - **It needs only the shop's rows.** Everything it looks at sits in [`rows`], so a capture
//!   can copy just that band of each frame ([`ShopReader::read_band`]).
//!
//! Matching names to units is the caller's: this reader returns the raw text per card.

use std::ops::Range;
use std::time::{Duration, Instant};

use image::RgbaImage;

use crate::enlarge::level;
use crate::layout::{self, Px, Region, SHOP_SLOTS, Screen};
use crate::ocr::{OcrLine, TextReader, lines_in, text_in};
use crate::{Bbox, VisionError, wide};

/// A region's signature: its mean luminance on a coarse grid.
const SIG_W: u32 = 24;
const SIG_H: u32 = 6;
type Sig = [u8; (SIG_W * SIG_H) as usize];

/// Mean absolute difference (0-255) above which a card counts as changed.
const CHANGE_THRESHOLD: f32 = 4.0;

/// Where a name's letters are: how many of its pixels fall in each cell of a grid.
const INK_W: usize = 48;
const INK_H: usize = 6;
type Ink = [u8; INK_W * INK_H];

/// The part of a card the letters are looked for in: the name strip without its frame, where
/// the glow runs, and the cost.
const INK_PART: Region = Region::new(
    layout::CARD_NAME.x + 4.0,
    layout::CARD_NAME.y + 6.0,
    layout::CARD_NAME.w * 0.75,
    layout::CARD_NAME.h - 14.0,
);
/// The least the letters outshine the plate by, in luminance.
const INK_MIN_CONTRAST: usize = 40;
/// The share of two strips' letter pixels that must differ for them to be different names.
/// Measured: at most 0.01 on a card under the cursor or glowing, at least 0.107 between any two
/// names on 775 labelled cards.
const INK_CHANGE: f32 = 0.05;
/// A gap between cards is the shop's panel when most of it ([`GAP_MIN_FLAT`]) is one flat
/// dark shade: within [`GAP_FLAT_TOL`] of its median luminance, which is at most
/// [`GAP_MAX_LUMA`]. The panel is luma ≈20 and only darkens when the screen dims; another
/// window over part of the gap leaves the rest flat.
const GAP_MAX_LUMA: u8 = 30;
const GAP_FLAT_TOL: u8 = 2;
const GAP_MIN_FLAT: f32 = 0.6;

/// An empty slot's name strip: its median luminance at most this, and the spread between its
/// darkest tenth and brightest few percent under [`EMPTY_MAX_SPREAD`]. An empty slot is near
/// black (a dimmed screen lifts it to ≈13); every card has a name plate (≥16, brighter when
/// dimmed) carrying light text. Measured on 775 labelled cards, none on the wrong side.
const EMPTY_MAX_MEDIAN: u8 = 14;
const EMPTY_MAX_SPREAD: u8 = 60;

/// Leave the worker free for the next roll before checking names and then traits. A missing
/// name still gets its fallback at once.
const STILL: Duration = Duration::from_millis(50);
/// How long after the last read an uncertain one is done again: time for a fade to finish, or
/// for whatever covered the card to go.
const RETRY: Duration = Duration::from_millis(550);
/// The most isolated reads of one card's name before the reader settles for what it has.
const MAX_CHECKS: u8 = 3;
/// Trait reads of a still card: the second, [`RETRY`] after the first, catches a line a
/// tooltip or an animation covered the first time.
const TRAIT_READS: u8 = 2;

/// One card as read.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CardRead {
    /// The OCR text of the card's name strip, trimmed; empty when nothing was read.
    pub name: String,
    /// A card is in the slot, from its pixels: false only for an empty (bought) slot. A card
    /// whose name didn't read is still occupied.
    pub occupied: bool,
    /// Two independent reads of the name agree: the row's, and the card's alone. False until
    /// the isolated read has run on the card now shown (on a still frame), and when they differ.
    pub confirmed: bool,
    /// The letters of the card's name moved since the previous frame.
    pub changed: bool,
    /// The OCR text of the card's trait lines, top to bottom, each trimmed: `None` until a
    /// still frame has read them for the card now shown, as it looks now.
    pub traits: Option<Vec<String>>,
    /// The whole card as fractions of the frame: x, y, w, h.
    pub rect: [f32; 4],
}

/// One read of the shop.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ShopRead {
    /// The shop row is on screen, from its frames, the gaps between its cards and the Reroll
    /// button's label. When false the cards carry no meaning.
    pub visible: bool,
    /// Left to right.
    pub cards: [CardRead; SHOP_SLOTS],
    /// The names were read by OCR on this frame (rather than reused).
    pub ocr_ran: bool,
    /// The trait lines were read by OCR on this frame.
    pub traits_ran: bool,
    /// How long the read took, ms.
    pub ms: f32,
}

/// The isolated reads of one card's name, for the card now shown.
#[derive(Debug, Clone, Default)]
struct Check {
    /// The letters they belong to.
    from: Option<Ink>,
    /// The latest one's text, cleaned; empty when it read nothing.
    text: String,
    /// How many have run on this card.
    tries: u8,
}

impl Check {
    /// They were of the card with these letters.
    fn is_of(&self, ink: &Ink) -> bool {
        self.from.is_some_and(|from| !redrawn(&from, ink))
    }
}

/// One card's trait lines as last read.
#[derive(Debug, Clone, Default)]
struct Traits {
    /// The name's letters and the trait lines' signature they were read from.
    from: Option<(Ink, Sig)>,
    lines: Vec<String>,
    /// How many reads of this card (this name strip) there have been.
    reads: u8,
}

impl Traits {
    /// They were read from the card with these letters.
    fn is_of(&self, ink: &Ink) -> bool {
        self.from.is_some_and(|(name, _)| !redrawn(&name, ink))
    }
}

/// How many reads of a card there have been after one more, given those before it if it's still
/// the same card.
fn reads_after(before: u8, same_card: bool) -> u8 {
    if same_card {
        before.saturating_add(1)
    } else {
        1
    }
}

/// How the cards look in one frame, each part taken once and before any OCR.
struct Looks {
    /// The names' letters.
    inks: [Ink; SHOP_SLOTS],
    /// The name strips.
    names: [Sig; SHOP_SLOTS],
    /// The trait lines; all zero when they aren't read.
    traits: [Sig; SHOP_SLOTS],
    occupied: [bool; SHOP_SLOTS],
}

impl Looks {
    fn of(img: Band<'_>, screen: &Screen, with_traits: bool) -> Self {
        let part = |i, part| layout::card_part(layout::shop_card(i), part);
        let sigs = |of| std::array::from_fn(|i| signature(img, screen, part(i, of)));
        Self {
            inks: std::array::from_fn(|i| ink(img, screen, part(i, INK_PART))),
            names: sigs(layout::CARD_NAME),
            traits: if with_traits {
                sigs(layout::CARD_TRAITS)
            } else {
                [[0; (SIG_W * SIG_H) as usize]; SHOP_SLOTS]
            },
            occupied: std::array::from_fn(|i| occupied(img, screen, part(i, layout::CARD_NAME))),
        }
    }
}

pub struct ShopReader {
    ocr: Box<dyn TextReader>,
    /// Read trait lines too, or only names.
    traits_on: bool,
    /// Frame size the signatures belong to.
    size: (u32, u32),
    /// The previous frame's letters.
    prev: Option<[Ink; SHOP_SLOTS]>,
    /// The letters the cached names were read from, and how their strips looked.
    read_from: Option<([Ink; SHOP_SLOTS], [Sig; SHOP_SLOTS])>,
    names: [String; SHOP_SLOTS],
    /// Reads of the names row since a card last changed.
    rereads: u8,
    checks: [Check; SHOP_SLOTS],
    traits: [Traits; SHOP_SLOTS],
    /// Frame time of the last OCR pass in this shop.
    last_ocr: Option<Instant>,
    /// Where the bottom HUD is, locked once found.
    hud: HudLock,
}

impl ShopReader {
    pub fn new(ocr: Box<dyn TextReader>) -> Self {
        Self {
            ocr,
            traits_on: true,
            size: (0, 0),
            prev: None,
            read_from: None,
            names: Default::default(),
            rereads: 0,
            checks: Default::default(),
            traits: Default::default(),
            last_ocr: None,
            hud: HudLock::default(),
        }
    }

    /// A reader of the cards' names alone, never their trait lines.
    pub fn names_only(ocr: Box<dyn TextReader>) -> Self {
        Self {
            traits_on: false,
            ..Self::new(ocr)
        }
    }

    /// Drops every cached read: the next frame's names are read from scratch. The HUD's place
    /// stays, so a capture that restarts mid-game puts the marks back on the same pixel.
    pub fn reset(&mut self) {
        self.prev = None;
        self.read_from = None;
        self.names = Default::default();
        self.rereads = 0;
        self.checks = Default::default();
        self.traits = Default::default();
        self.last_ocr = None;
    }

    /// Reads a whole frame.
    pub fn read(&mut self, img: &RgbaImage) -> Result<ShopRead, VisionError> {
        self.read_band(img, 0, img.height())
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

    /// Reads a band at a given frame time. On a change the host can take down the old marks
    /// as soon as the signatures are in, before OCR of the replacement cards.
    pub fn read_band_at(
        &mut self,
        band: &RgbaImage,
        top: u32,
        full_height: u32,
        now: Instant,
        on_change: impl FnOnce([bool; SHOP_SLOTS]),
    ) -> Result<ShopRead, VisionError> {
        let started = Instant::now();
        let mut out = self.read_frame(band, top, full_height, now, on_change)?;
        out.ms = started.elapsed().as_secs_f32() * 1000.0;
        Ok(out)
    }

    fn read_frame(
        &mut self,
        band: &RgbaImage,
        top: u32,
        full_height: u32,
        now: Instant,
        on_change: impl FnOnce([bool; SHOP_SLOTS]),
    ) -> Result<ShopRead, VisionError> {
        let (width, height) = (band.width(), full_height);
        let fits = width > 0
            && band.height() > 0
            && top
                .checked_add(band.height())
                .is_some_and(|bottom| bottom <= full_height);
        if !fits {
            self.reset();
            self.size = (0, 0);
            return Ok(ShopRead::default());
        }
        let img = Band {
            img: band,
            top,
            height: full_height,
        };
        if (width, height) != self.size {
            self.reset();
            self.hud = HudLock::default();
            self.size = (width, height);
        }
        let screen = Screen::new(width, height);
        let visible = {
            let _span = buddy_perf::span("shop.find");
            self.hud.see(img, now)
        };
        let screen = screen.with_hud(self.hud.px() / screen.scale);
        let mut out = ShopRead {
            visible,
            ..ShopRead::default()
        };
        for (i, card) in out.cards.iter_mut().enumerate() {
            card.rect = norm_rect(screen.bbox(layout::shop_card(i)), width, height);
        }
        if !out.visible {
            // Nothing cached is trusted when the shop comes back: read it fresh.
            self.reset();
            return Ok(out);
        }

        let looks = {
            let _span = buddy_perf::span("shop.looks");
            Looks::of(img, &screen, self.traits_on)
        };
        for (i, card) in out.cards.iter_mut().enumerate() {
            card.changed = self
                .prev
                .as_ref()
                .is_none_or(|prev| redrawn(&prev[i], &looks.inks[i]));
            card.occupied = looks.occupied[i];
        }
        // Slow fades can move less than the threshold per frame but still invalidate the
        // cached name. Never hold a mark through that change either.
        let changed: [bool; SHOP_SLOTS] = std::array::from_fn(|i| {
            out.cards[i].changed
                || self
                    .read_from
                    .as_ref()
                    .is_none_or(|(from, _)| redrawn(&from[i], &looks.inks[i]))
        });
        let any_changed = changed.contains(&true);
        if any_changed {
            self.rereads = 0;
        }
        let quiet = self
            .last_ocr
            .map_or(Duration::ZERO, |at| now.saturating_duration_since(at));
        let relit = quiet >= STILL && self.relit(&looks);
        if any_changed {
            on_change(changed);
        }
        if any_changed || relit {
            self.rereads += u8::from(relit);
            self.read_names(img, &screen, &looks, &changed)?;
            out.ocr_ran = true;
        }
        // A card the row read nothing on is read alone at once: the marks want its name now.
        let unread = self.unread(&looks);
        let mut checked = !unread.is_empty();
        if checked {
            self.check(img, &screen, &unread, &looks.inks)?;
        }
        // The rest waits for a still frame, and takes one each: the other cards' isolated reads,
        // then the trait lines.
        if !out.ocr_ran && !checked && quiet >= STILL {
            let retry = quiet >= RETRY;
            let due = self.checks_due(&looks, retry);
            if !due.is_empty() {
                self.check(img, &screen, &due, &looks.inks)?;
                checked = true;
            } else if self.traits_due(&looks, retry) {
                self.read_traits(img, &screen, &looks)?;
                out.traits_ran = true;
            }
        }
        if out.ocr_ran || checked || out.traits_ran {
            self.last_ocr = Some(now);
        }
        self.fill_cards(&looks, &mut out.cards);
        self.prev = Some(looks.inks);
        Ok(out)
    }

    /// The names row is worth another read though no letters moved: a card looks different since
    /// it was read, and its own read says otherwise. The row may have been read while the card
    /// was still fading in. Not at once: the names stand meanwhile, and the marks mustn't wait
    /// on this.
    fn relit(&self, looks: &Looks) -> bool {
        self.rereads < MAX_CHECKS
            && self.read_from.as_ref().is_some_and(|(_, from)| {
                (0..SHOP_SLOTS).any(|i| {
                    let c = &self.checks[i];
                    looks.occupied[i]
                        && c.is_of(&looks.inks[i])
                        && !agrees(&self.names[i], &c.text)
                        && differs(&from[i], &looks.names[i])
                })
            })
    }

    /// Reads the names row, in one OCR call.
    fn read_names(
        &mut self,
        img: Band<'_>,
        screen: &Screen,
        looks: &Looks,
        changed: &[bool; SHOP_SLOTS],
    ) -> Result<(), VisionError> {
        let _span = buddy_perf::span("shop.names");
        let lines = self.ocr_row(img, screen, row_of(layout::CARD_NAME))?;
        for (i, slot) in self.names.iter_mut().enumerate() {
            let card = layout::shop_card(i);
            let name = text_in(
                &lines,
                &screen.bbox(layout::card_part(card, layout::CARD_NAME)),
            );
            let name = clean_name(&name);
            // A miss says nothing about letters that haven't moved.
            if changed[i] || !name.is_empty() {
                *slot = name;
            }
        }
        self.read_from = Some((looks.inks, looks.names));
        Ok(())
    }

    /// The cards the names row read nothing on, not yet read alone.
    fn unread(&self, looks: &Looks) -> Vec<usize> {
        (0..SHOP_SLOTS)
            .filter(|&i| {
                looks.occupied[i]
                    && self.names[i].is_empty()
                    && !self.checks[i].is_of(&looks.inks[i])
            })
            .collect()
    }

    /// The cards to read alone on a still frame: every one not read alone yet, and on a `retry`
    /// those whose two reads disagree, a few times.
    fn checks_due(&self, looks: &Looks, retry: bool) -> Vec<usize> {
        (0..SHOP_SLOTS)
            .filter(|&i| {
                let c = &self.checks[i];
                looks.occupied[i]
                    && (!c.is_of(&looks.inks[i])
                        || (retry && c.tries < MAX_CHECKS && !agrees(&self.names[i], &c.text)))
            })
            .collect()
    }

    /// The trait lines are to be read on a still frame: a card's never were since it came, or on
    /// a `retry` they changed or were read only once.
    fn traits_due(&self, looks: &Looks, retry: bool) -> bool {
        self.traits_on
            && (0..SHOP_SLOTS).any(|i| {
                let t = &self.traits[i];
                match t.from {
                    Some((_, lines)) if t.is_of(&looks.inks[i]) => {
                        retry
                            && looks.occupied[i]
                            && (differs(&lines, &looks.traits[i]) || t.reads < TRAIT_READS)
                    }
                    _ => true,
                }
            })
    }

    /// Reads every card's trait lines, in one OCR call.
    fn read_traits(
        &mut self,
        img: Band<'_>,
        screen: &Screen,
        looks: &Looks,
    ) -> Result<(), VisionError> {
        let _span = buddy_perf::span("shop.traits");
        let lines = self.ocr_row(img, screen, row_of(layout::CARD_TRAITS))?;
        for (i, t) in self.traits.iter_mut().enumerate() {
            let card = layout::shop_card(i);
            t.lines = lines_in(
                &lines,
                &screen.bbox(layout::card_part(card, layout::CARD_TRAITS)),
            );
            t.reads = reads_after(t.reads, t.is_of(&looks.inks[i]));
            t.from = Some((looks.inks[i], looks.traits[i]));
        }
        Ok(())
    }

    /// Puts what is known of the cards now shown into `cards`: what was read of a card that
    /// has moved since is left out.
    fn fill_cards(&self, looks: &Looks, cards: &mut [CardRead; SHOP_SLOTS]) {
        for (i, card) in cards.iter_mut().enumerate() {
            let check = Some(&self.checks[i]).filter(|c| c.is_of(&looks.inks[i]));
            card.name = if self.names[i].is_empty() {
                check.map(|c| c.text.clone()).unwrap_or_default()
            } else {
                self.names[i].clone()
            };
            card.confirmed = check.is_some_and(|c| agrees(&self.names[i], &c.text));
            let t = &self.traits[i];
            card.traits = t
                .from
                .filter(|(_, lines)| t.is_of(&looks.inks[i]) && !differs(lines, &looks.traits[i]))
                .map(|_| t.lines.clone());
        }
    }

    /// The isolated read of each of `cards`' names, in one OCR call: each name strip cleaned up
    /// (light text on black, the plate's edges gone), enlarged, and stacked apart from the others.
    fn check(
        &mut self,
        img: Band<'_>,
        screen: &Screen,
        cards: &[usize],
        inks: &[Ink; SHOP_SLOTS],
    ) -> Result<(), VisionError> {
        let _span = buddy_perf::span("shop.check");
        let scale = CHECK_SCALE / screen.scale;
        let strips: Vec<Option<RgbaImage>> = cards
            .iter()
            .map(|&i| {
                let r = layout::card_part(layout::shop_card(i), CHECK_PART);
                img.crop_to_read(screen.pixels(r))
                    .map(|c| isolate(&c, scale))
            })
            .collect();
        let width = strips
            .iter()
            .flatten()
            .map(|s| s.width())
            .max()
            .unwrap_or(0);
        let mut texts = vec![String::new(); cards.len()];
        if width > 0 {
            let row_h = strips
                .iter()
                .flatten()
                .map(|s| s.height())
                .max()
                .unwrap_or(0);
            let pitch = row_h + CHECK_GAP;
            let mut sheet = RgbaImage::from_pixel(
                width + 2 * CHECK_GAP,
                pitch * cards.len() as u32 + CHECK_GAP,
                image::Rgba([255, 255, 255, 255]),
            );
            for (k, s) in strips.iter().enumerate() {
                if let Some(s) = s {
                    let y = CHECK_GAP + pitch * k as u32;
                    image::imageops::overlay(&mut sheet, s, i64::from(CHECK_GAP), i64::from(y));
                }
            }
            let lines = self.ocr.read(&sheet)?;
            for (k, text) in texts.iter_mut().enumerate() {
                let band = Bbox {
                    x: 0.0,
                    y: (CHECK_GAP / 2 + pitch * k as u32) as f32,
                    w: sheet.width() as f32,
                    h: pitch as f32,
                };
                *text = clean_name(&text_in(&lines, &band));
            }
        }
        for (&i, text) in cards.iter().zip(texts) {
            let c = &mut self.checks[i];
            c.tries = reads_after(c.tries, c.is_of(&inks[i]));
            c.from = Some(inks[i]);
            c.text = text;
        }
        Ok(())
    }

    /// OCR of one row across the cards, in the frame's coordinates.
    fn ocr_row(
        &self,
        img: Band<'_>,
        screen: &Screen,
        row: Region,
    ) -> Result<Vec<OcrLine>, VisionError> {
        let r = screen.pixels(row);
        let Some(crop) = img.crop_to_read(r) else {
            return Ok(Vec::new());
        };
        let scale = 1.5 / screen.scale;
        let prepared = crate::ocr::prepare(&crop, scale);
        let mut lines = self.ocr.read(&prepared)?;
        for line in &mut lines {
            for word in &mut line.words {
                word.x = r.x as f32 + word.x / scale;
                word.y = r.y as f32 + word.y / scale;
                word.w /= scale;
                word.h /= scale;
            }
        }
        Ok(lines)
    }
}

/// A card's name as read, without the stray marks OCR picks up at its ends (a trailing `.`
/// from the strip's edge) and the space it sees before an apostrophe ("K 'Sante"): no unit's
/// name starts or ends with punctuation, or has a word starting with an apostrophe.
fn clean_name(text: &str) -> String {
    text.trim_matches(|c: char| !c.is_alphanumeric())
        .replace(" '", "'")
}

/// Two reads of a name say the same, ignoring case, spaces and punctuation; nothing never agrees.
fn agrees(a: &str, b: &str) -> bool {
    let fold = |s: &str| -> String {
        s.chars()
            .filter(|c| c.is_alphanumeric())
            .flat_map(char::to_lowercase)
            .collect()
    };
    let a = fold(a);
    !a.is_empty() && a == fold(b)
}

/// A box as fractions of a `width`×`height` frame, clipped to it at both ends: x, y, w, h.
fn norm_rect(b: Bbox, width: u32, height: u32) -> [f32; 4] {
    let (w, h) = (width as f32, height as f32);
    let x0 = (b.x / w).clamp(0.0, 1.0);
    let y0 = (b.y / h).clamp(0.0, 1.0);
    let x1 = ((b.x + b.w) / w).clamp(x0, 1.0);
    let y1 = ((b.y + b.h) / h).clamp(y0, 1.0);
    [x0, y0, x1 - x0, y1 - y0]
}

/// The part of a card the isolated name read looks at: the name strip without the cost digit
/// at its right end.
const CHECK_PART: Region = Region::new(
    layout::CARD_NAME.x,
    layout::CARD_NAME.y,
    layout::CARD_NAME.w * 0.75,
    layout::CARD_NAME.h,
);
/// The isolated read's enlargement, from reference units: names read best at three times
/// their 1440p size once cleaned up.
const CHECK_SCALE: f32 = 3.0;
/// White space around each strip on the isolated read's sheet, px.
const CHECK_GAP: u32 = 30;

/// A name strip cleaned up for the isolated read: its light, unsaturated text black on white
/// and the rest white, rows mostly lit dropped (the plate's edges), enlarged by `scale` without
/// blurring.
fn isolate(crop: &RgbaImage, scale: f32) -> RgbaImage {
    let (w, h) = crop.dimensions();
    let luma =
        |p: &image::Rgba<u8>| 0.299 * p.0[0] as f32 + 0.587 * p.0[1] as f32 + 0.114 * p.0[2] as f32;
    // Text is the brightest grey on the plate; a dimmed screen dims it too.
    let mut lumas: Vec<f32> = crop.pixels().map(luma).collect();
    lumas.sort_by(f32::total_cmp);
    let top = lumas.get(lumas.len() * 99 / 100).copied().unwrap_or(0.0);
    let floor = (top - 60.0).clamp(100.0, 170.0);
    let ink = |x: u32, y: u32| {
        let [r, g, b, _] = crop.get_pixel(x, y).0;
        let (lo, hi) = (r.min(g).min(b), r.max(g).max(b));
        f32::from(lo) >= floor && hi - lo <= 50
    };
    let rows: Vec<bool> = (0..h)
        .map(|y| (0..w).filter(|&x| ink(x, y)).count() * 2 < w as usize)
        .collect();
    let (sw, sh) = (
        ((w as f32 * scale).round() as u32).max(1),
        ((h as f32 * scale).round() as u32).max(1),
    );
    RgbaImage::from_fn(sw, sh, |x, y| {
        let (cx, cy) = (
            ((x as f32 / scale) as u32).min(w - 1),
            ((y as f32 / scale) as u32).min(h - 1),
        );
        if rows[cy as usize] && ink(cx, cy) {
            image::Rgba([0, 0, 0, 255])
        } else {
            image::Rgba([255, 255, 255, 255])
        }
    })
}

/// A card is in this name strip's slot: see [`EMPTY_MAX_MEDIAN`].
fn occupied(img: Band<'_>, screen: &Screen, strip: Region) -> bool {
    let Px { x, y, w, h } = screen.pixels(strip);
    let mut hist = [0u32; 256];
    let mut n = 0u32;
    for yy in (y..y + h).step_by(2) {
        img.lumas(x..x + w, yy, 2, |l| {
            hist[usize::from(level(l))] += 1;
            n += 1;
        });
    }
    if n == 0 {
        return false;
    }
    let at = |share: f32| -> u8 {
        let want = (n as f32 * share).ceil().max(1.0) as u32;
        let mut seen = 0;
        hist.iter()
            .position(|&c| {
                seen += c;
                seen >= want
            })
            .unwrap_or(255) as u8
    };
    let (low, median, high) = (at(0.1), at(0.5), at(0.97));
    median > EMPTY_MAX_MEDIAN || high.saturating_sub(low) >= EMPTY_MAX_SPREAD
}

/// The strip across all five cards, and the gaps between them, that holds that part of each: the
/// names' takes in the cost digits, which aren't read.
fn row_of(part: Region) -> Region {
    Region::new(
        layout::SHOP_CARD.x,
        layout::SHOP_CARD.y + part.y,
        layout::SHOP_CARD_PITCH * SHOP_SLOTS as f32,
        part.h,
    )
}

/// The dark column between card `i` and card `i + 1`, in reference units: the middle of the gap,
/// a few units wide, away from the cards' rounded corners.
fn gap(i: usize) -> Region {
    let card = layout::shop_card(i);
    let gap_w = layout::SHOP_CARD_PITCH - card.w;
    Region::new(
        card.x + card.w + gap_w / 2.0 - 2.0,
        card.y + 24.0,
        4.0,
        card.h - 48.0,
    )
}

/// The rows of a `width`×`height` frame the shop reader looks at: the shop's row, to the
/// bottom of the frame, with a little margin above. A capture that copies only these rows can
/// hand them to [`ShopReader::read_band`].
pub fn rows(width: u32, height: u32) -> Range<u32> {
    let screen = Screen::new(width, height);
    let top = screen.units(layout::SHOP_CARD.y).floor() as u32;
    top.saturating_sub(ROWS_MARGIN).min(height)..height
}

/// Where the bottom HUD sits in a whole frame: reference units right of the window's centre, or
/// `None` when no shop is on screen. Cheap: one pass of edge sums along the shop row.
pub fn hud_offset(frame: &RgbaImage) -> Option<f32> {
    let _span = buddy_perf::span("shop.hud_offset");
    hud_offset_in(Band {
        img: frame,
        top: 0,
        height: frame.height(),
    })
}

/// Rows kept above the shop's row in [`rows`], against rounding.
const ROWS_MARGIN: u32 = 4;

/// Part of a frame: rows `top..top + img.height()` of a frame `height` tall, addressed in the
/// whole frame's coordinates. Pixels outside the band read as black.
#[derive(Clone, Copy)]
struct Band<'a> {
    img: &'a RgbaImage,
    top: u32,
    height: u32,
}

impl Band<'_> {
    fn width(&self) -> u32 {
        self.img.width()
    }

    /// The pixels of a run of a row that are in the band: those past it, right of them, read as
    /// black.
    fn row(&self, columns: &Range<u32>, y: u32) -> &[[u8; 4]] {
        let width = self.img.width();
        match y.checked_sub(self.top) {
            Some(y) if y < self.img.height() => {
                let at = |x: u32| (y as usize * width as usize + x.min(width) as usize) * 4;
                let row = &self.img.as_raw()[at(columns.start)..at(columns.end)];
                row.as_chunks::<4>().0
            }
            _ => &[],
        }
    }

    /// Hands `each` the luma of every `step`th pixel of a row, left to right.
    fn lumas(&self, columns: Range<u32>, y: u32, step: usize, mut each: impl FnMut(f32)) {
        let row = self.row(&columns, y);
        row.iter().step_by(step).for_each(|p| each(luma(p)));
        for _ in row.len().div_ceil(step)..columns.len().div_ceil(step) {
            each(0.0);
        }
    }

    /// Adds the lumas of a run of a row to `out`, left to right.
    fn push_lumas(&self, columns: Range<u32>, y: u32, out: &mut Vec<f32>) {
        let start = out.len();
        out.resize(start + columns.len(), 0.0);
        set_lumas(&mut out[start..], self.row(&columns, y));
    }

    /// The frame's pixels in `r`, clipped at the band's bottom and right edge; `None` when it
    /// starts above the band, or too little is left to hold any text.
    fn crop_to_read(&self, r: Px) -> Option<RgbaImage> {
        let y = r.y.checked_sub(self.top)?;
        let w = r.w.min(self.img.width().saturating_sub(r.x));
        let h = r.h.min(self.img.height().saturating_sub(y));
        (w >= 4 && h >= 4).then(|| image::imageops::crop_imm(self.img, r.x, y, w, h).to_image())
    }
}

/// How far the bottom HUD is drawn from where the layout puts it, in reference units, or `None`
/// when no shop is on screen.
fn hud_offset_in(img: Band<'_>) -> Option<f32> {
    let screen = Screen::new(img.width(), img.height);
    let px = EdgeColumns::of(&screen)?.measure(img).find(img)?;
    Some(px / screen.scale)
}

/// Where the shop's vertical edges are looked for in a frame.
struct EdgeColumns {
    screen: Screen,
    /// The rows they are measured over, every third.
    rows: Range<u32>,
    /// The columns the layout puts the cards' edges (and the Buy XP and Reroll buttons') at.
    layout: Vec<f32>,
}

impl EdgeColumns {
    fn of(screen: &Screen) -> Option<Self> {
        if screen.width < 3 {
            return None;
        }
        let card = layout::shop_card(0);
        let y0 = screen.units(card.y + 10.0) as u32;
        let y1 = (screen.units(card.y + card.h - 10.0) as u32).min(screen.height);
        if y1 <= y0 {
            return None;
        }
        let cards = (0..SHOP_SLOTS).flat_map(|i| {
            let c = layout::shop_card(i);
            [c.x, c.x + c.w]
        });
        let layout = cards
            .chain(HUD_BUTTON_EDGES.iter().map(|e| card.x + e))
            .map(|e| screen.centre_x() + screen.units(e))
            .collect();
        Some(Self {
            screen: *screen,
            rows: y0..y1,
            layout,
        })
    }

    /// The mean horizontal luma step into each of `columns` from the one left of it.
    fn steps(&self, img: Band<'_>, columns: Range<u32>) -> Vec<f32> {
        let mut steps = vec![0f32; columns.len()];
        let mut rows = 0.0;
        // A row's lumas after the one left of it, then their steps: each a loop the compiler does
        // several pixels of at once.
        let mut row = Vec::with_capacity(columns.len() + 1);
        let before = columns.start.saturating_sub(1);
        for y in self.rows.clone().step_by(3) {
            row.clear();
            img.push_lumas(before..before + 1, y, &mut row);
            img.push_lumas(columns.clone(), y, &mut row);
            add_steps(&mut steps, &row);
            rows += 1.0;
        }
        steps.iter_mut().for_each(|s| *s /= rows);
        steps
    }

    /// Every column of the frame measured, to search it.
    fn measure(self, img: Band<'_>) -> Edges {
        let step = self.steps(img, 0..self.screen.width);
        Edges { at: self, step }
    }

    /// How well the layout moved by `dx` pixels lines up with the frame's edges: the mean step
    /// over them, `best` giving the largest in a range of columns. Each edge is matched within a
    /// couple of reference units, so the window is as wide on a small window as on a large one:
    /// ±2 px at 1440p, ±1 at 720p.
    fn mean_best(&self, dx: f32, best: impl Fn(Range<u32>) -> f32) -> f32 {
        let tol = self.screen.units(EDGE_TOL).round().max(1.0) as i64;
        let on_frame = |x: i64| x.clamp(0, i64::from(self.screen.width)) as u32;
        let sum: f32 = self
            .layout
            .iter()
            .map(|e| {
                let x = (e + dx).round() as i64;
                best(on_frame(x - tol)..on_frame(x + tol + 1))
            })
            .sum();
        sum / self.layout.len() as f32
    }

    /// [`Edges::score`] of one shift, measuring only the columns it looks at.
    fn score(&self, img: Band<'_>, dx: f32) -> f32 {
        self.mean_best(dx, |columns| largest(&self.steps(img, columns)))
    }
}

/// The largest of some steps; 0 for none, as off the frame.
fn largest(steps: &[f32]) -> f32 {
    steps.iter().fold(0.0, |best, &s| best.max(s))
}

/// The vertical edges along a frame's shop row, to line the layout's up with.
struct Edges {
    at: EdgeColumns,
    /// Mean horizontal luma step per column.
    step: Vec<f32>,
}

impl Edges {
    /// How well the layout moved by `dx` pixels lines up with the frame's edges.
    fn score(&self, dx: f32) -> f32 {
        self.at.mean_best(dx, |columns| {
            largest(&self.step[columns.start as usize..columns.end as usize])
        })
    }

    /// The shift, in whole pixels, that lines the edges up best and has the shop really there
    /// ([`shop_at`]). The best score alone isn't enough: bright card art can line the edges up
    /// a few units off, where the gaps fall on the art.
    fn find(&self, img: Band<'_>) -> Option<f32> {
        let screen = self.at.screen;
        let reach = screen.units(MAX_HUD_SHIFT) as i64;
        let scores: Vec<(f32, f32)> = (-reach..=reach)
            .map(|dx| (self.score(dx as f32), dx as f32))
            .collect();
        // The local peaks strong enough to be the shop's frames, best first.
        let mut peaks: Vec<(f32, f32)> = (0..scores.len())
            .filter(|&i| {
                let s = scores[i].0;
                s >= MIN_EDGE_STEP
                    && (i == 0 || scores[i - 1].0 < s)
                    && scores.get(i + 1).is_none_or(|n| n.0 <= s)
            })
            .map(|i| scores[i])
            .collect();
        peaks.sort_by(|a, b| b.0.total_cmp(&a.0));
        peaks
            .into_iter()
            .map(|(_, dx)| dx)
            .find(|&dx| shop_at(img, &screen, dx))
    }
}

/// The farthest the bottom HUD is looked for from where the layout puts it, in reference units.
/// It has been seen at 0 and about -90. It must stay under half a card pitch: the cards repeat
/// every pitch, so a wider search can line the layout up one card off (its card 0 on the real
/// card 1, the Reroll button's edges on the real card 0) and flip between the two from frame
/// to frame.
const MAX_HUD_SHIFT: f32 = 130.0;
/// How far from the layout's place an edge may be found, in reference units.
const EDGE_TOL: f32 = 2.0;
const _: () = assert!(MAX_HUD_SHIFT < layout::SHOP_CARD_PITCH / 2.0);
/// Locks the HUD's shift to the pixel it is first found at. The shop doesn't move within a game,
/// but the shift found in each frame does: the edge score is flat for a few pixels around the
/// shop (each edge is matched within ±2px), so card art tips the best shift a pixel either way
/// and a tooltip over the shop can line the edges up on art far off. Marks that follow the finds,
/// averaged or not, shift under the player's eyes. So a locked frame isn't searched, only checked
/// for the shop in its place, and a find near the lock never moves it.
#[derive(Debug, Clone, Default)]
struct HudLock {
    /// The shift, in whole pixels, once the shop has been found.
    at: Option<f32>,
    /// A run of finds away from `at` but near each other: where, since when, and how many.
    away: Option<(f32, Instant, u32)>,
}

/// A find within this many pixels of the lock is the same place.
const HUD_JITTER_PX: f32 = 4.0;
/// How long the shop must be found elsewhere, and in how many finds, before the lock moves. Only
/// a new game or HUD layout moves the shop, so nothing passing over it should.
const HUD_MOVE: Duration = Duration::from_secs(1);
const HUD_MOVE_FINDS: u32 = 3;

impl HudLock {
    /// Looks for the shop in a frame: whether it is on screen at [`HudLock::px`].
    fn see(&mut self, img: Band<'_>, now: Instant) -> bool {
        let screen = Screen::new(img.width(), img.height);
        let Some(columns) = EdgeColumns::of(&screen) else {
            return false;
        };
        let Some(at) = self.at else {
            self.at = columns.measure(img).find(img);
            return self.at.is_some();
        };
        // Nearly every frame ends here, so the rest of the row isn't measured until it's needed.
        let here = columns.score(img, at);
        let away = self.away.take();
        if here >= MIN_EDGE_STEP && shop_at(img, &screen, at) {
            return true;
        }
        let edges = columns.measure(img);
        let Some(dx) = edges.find(img) else {
            return false;
        };
        if (dx - at).abs() <= HUD_JITTER_PX {
            return true;
        }
        // The cards' edges still line up best here: the shop is where it was, under something.
        if here >= edges.score(dx) {
            return false;
        }
        let (since, finds) = match away {
            Some((there, since, n)) if (dx - there).abs() <= HUD_JITTER_PX => (since, n + 1),
            _ => (now, 1),
        };
        if finds >= HUD_MOVE_FINDS && now.saturating_duration_since(since) >= HUD_MOVE {
            self.at = Some(dx);
            return true;
        }
        self.away = Some((dx, since, finds));
        false
    }

    /// The shift to place the HUD at, in pixels: 0 (where the layout puts it) until one is found.
    fn px(&self) -> f32 {
        self.at.unwrap_or(0.0)
    }
}

/// The Buy XP and Reroll buttons' left and right edges, relative to the first card's left edge.
const HUD_BUTTON_EDGES: [f32; 2] = [-268.0, -18.0];
/// The least mean luma step over the layout's edges at the shop's shift. The cards' and
/// buttons' frames are sharp lines on the dark panel, even dimmed under another window; smooth
/// scenery and the flat panel that stands in for the shop while a unit is dragged (Sell for…)
/// have no such lines.
const MIN_EDGE_STEP: f32 = 8.0;
/// The most of the Reroll button's label area that may be one flat shade (within
/// [`BUTTON_FLAT_TOL`] of its median). The label, art and frame are drawn even when the button
/// can't be afforded; the Sell for… bar there is flat panel.
const BUTTON_MAX_FLAT: f32 = 0.85;
const BUTTON_FLAT_TOL: u8 = 6;

/// The shop is on screen, `dx` pixels from where the layout puts it: the Reroll button shows its
/// text, and the gaps between the cards look like the shop's panel. One gap may be covered, by a
/// unit dragged across the shop.
fn shop_at(img: Band<'_>, screen: &Screen, dx: f32) -> bool {
    let screen = screen.with_hud(dx / screen.scale);
    let (_, button_flat) = flatness(img, screen.bbox(reroll_text()), BUTTON_FLAT_TOL);
    if button_flat > BUTTON_MAX_FLAT {
        return false;
    }
    let panel_gaps = (0..SHOP_SLOTS - 1)
        .filter(|&i| {
            let (median, flat) = flatness(img, screen.bbox(gap(i)), GAP_FLAT_TOL);
            median <= GAP_MAX_LUMA && flat >= GAP_MIN_FLAT
        })
        .count();
    panel_gaps + 1 >= SHOP_SLOTS - 1
}

/// The Reroll button's label and cost, the lower of the two buttons left of the cards.
fn reroll_text() -> Region {
    let card = layout::shop_card(0);
    Region::new(
        card.x + HUD_BUTTON_EDGES[0] + 8.0,
        card.y + 110.0,
        150.0,
        76.0,
    )
}

wide! {
    /// Puts each pixel's luma in `out`, which is at least as long.
    fn set_lumas(out: &mut [f32], pixels: &[[u8; 4]]) {
        for (out, p) in out.iter_mut().zip(pixels) {
            *out = luma(p);
        }
    }

    /// Adds the steps between a row's lumas to `steps`.
    fn add_steps(steps: &mut [f32], lumas: &[f32]) {
        for ((step, before), l) in steps.iter_mut().zip(lumas).zip(&lumas[1..]) {
            *step += (l - before).abs();
        }
    }
}

#[inline(always)]
fn luma(p: &[u8; 4]) -> f32 {
    0.299 * p[0] as f32 + 0.587 * p[1] as f32 + 0.114 * p[2] as f32
}

/// The median luminance inside `b` (clipped to the frame), and the share of its pixels within
/// `tol` of it.
fn flatness(img: Band<'_>, b: Bbox, tol: u8) -> (u8, f32) {
    let Px { x, y, w, h } = b.floored(img.width(), img.height);
    if w == 0 || h == 0 {
        return (u8::MAX, 0.0);
    }
    let mut hist = [0u32; 256];
    for yy in y..y + h {
        img.lumas(x..x + w, yy, 1, |l| hist[usize::from(level(l))] += 1);
    }
    let n = w * h;
    let mut seen = 0;
    let median = hist
        .iter()
        .position(|&c| {
            seen += c;
            seen * 2 >= n
        })
        .unwrap_or(0);
    let near: u32 = hist[median.saturating_sub(tol as usize)..=(median + tol as usize).min(255)]
        .iter()
        .sum();
    (median as u8, near as f32 / n as f32)
}

/// The region's mean luminance on a [`SIG_W`]×[`SIG_H`] grid.
fn signature(img: Band<'_>, screen: &Screen, region: Region) -> Sig {
    let Px { x, y, w, h } = screen.pixels(region);
    let mut sig = [0u8; (SIG_W * SIG_H) as usize];
    if w < SIG_W || h < SIG_H {
        return sig;
    }
    for gy in 0..SIG_H {
        for gx in 0..SIG_W {
            let x0 = x + gx * w / SIG_W;
            let x1 = x + (gx + 1) * w / SIG_W;
            let y0 = y + gy * h / SIG_H;
            let y1 = y + (gy + 1) * h / SIG_H;
            // Every other pixel each way is plenty for a mean.
            let (mut sum, mut n) = (0.0f32, 0.0f32);
            for yy in (y0..y1).step_by(2) {
                img.lumas(x0..x1, yy, 2, |l| {
                    sum += l;
                    n += 1.0;
                });
            }
            sig[(gy * SIG_W + gx) as usize] = if n > 0.0 { (sum / n) as u8 } else { 0 };
        }
    }
    sig
}

fn differs(a: &Sig, b: &Sig) -> bool {
    let total: u32 = a
        .iter()
        .zip(b)
        .map(|(x, y)| u32::from(x.abs_diff(*y)))
        .sum();
    total as f32 / a.len() as f32 > CHANGE_THRESHOLD
}

/// Where the letters are in `region`: its pixels nearer the brightest few than the plate, whose
/// shade is the median. None without letters (an empty slot).
fn ink(img: Band<'_>, screen: &Screen, region: Region) -> Ink {
    let Px { x, y, w, h } = screen.pixels(region);
    let mut out = [0u8; INK_W * INK_H];
    let mut hist = [0u32; 256];
    let mut lumas = Vec::with_capacity((w * h) as usize);
    for yy in y..y + h {
        img.lumas(x..x + w, yy, 1, |l| {
            let l = level(l);
            hist[usize::from(l)] += 1;
            lumas.push(l);
        });
    }
    let at = |share: f32| -> usize {
        let want = (lumas.len() as f32 * share).ceil() as u32;
        let mut seen = 0;
        hist.iter()
            .position(|&c| {
                seen += c;
                seen >= want
            })
            .unwrap_or(255)
    };
    let (plate, bright) = (at(0.5), at(0.985));
    if bright < plate + INK_MIN_CONTRAST {
        return out;
    }
    let (w, h) = (w as usize, h as usize);
    for (k, &l) in lumas.iter().enumerate() {
        if usize::from(l) > (plate + bright) / 2 {
            let cell = &mut out[(k / w * INK_H / h) * INK_W + k % w * INK_W / w];
            *cell = cell.saturating_add(1);
        }
    }
    out
}

/// The letters aren't the same ones in the same place.
fn redrawn(a: &Ink, b: &Ink) -> bool {
    let (mut apart, mut total) = (0u32, 0u32);
    for (&x, &y) in a.iter().zip(b) {
        apart += u32::from(x.abs_diff(y));
        total += u32::from(x) + u32::from(y);
    }
    apart as f32 > total as f32 * INK_CHANGE
}

#[cfg(test)]
mod tests {
    use super::*;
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
            // The isolated read's sheet is narrow: one strip a card, stacked.
            if image.width() < 1000 {
                let row = (layout::CARD_NAME.h * CHECK_SCALE).round() as u32;
                let n = ((image.height() - CHECK_GAP) / (row + CHECK_GAP)) as usize;
                self.asked.lock().unwrap().push(Asked::Check(n));
                let texts = self.checks.lock().unwrap().pop_front().unwrap_or_else(|| {
                    if n == SHOP_SLOTS {
                        self.names.clone()
                    } else {
                        vec![""; n]
                    }
                });
                let pitch = (row + CHECK_GAP) as f32;
                return Ok(vec![OcrLine {
                    words: texts
                        .iter()
                        .enumerate()
                        .map(|(k, t)| word(t, 40.0, CHECK_GAP as f32 + pitch * k as f32 + 40.0))
                        .collect(),
                }]);
            }
            // Each row is cropped and scaled; lay one word per card across it.
            let w = image.width() as f32 / SHOP_SLOTS as f32;
            if image.height() > 100 {
                self.asked.lock().unwrap().push(Asked::Traits);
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
            self.asked.lock().unwrap().push(Asked::Names);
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
        let mut fill = |r: Region, colour: Rgba<u8>| paint(&mut img, screen, r, colour);
        if shop {
            let first = layout::shop_card(0);
            let [left, right] = HUD_BUTTON_EDGES;
            fill(
                Region::new(first.x + left, first.y, right - left, first.h),
                Rgba([210, 180, 60, 255]),
            );
            // The Reroll button's label: dark text on the button.
            let label = reroll_text();
            fill(
                Region::new(label.x + 10.0, label.y + 10.0, label.w / 2.0, label.h / 2.0),
                Rgba([30, 20, 10, 255]),
            );
            for (i, shade) in name_shade.iter().enumerate() {
                let card = layout::shop_card(i);
                let gap = Region::new(
                    card.x + card.w,
                    card.y,
                    layout::SHOP_CARD_PITCH - card.w,
                    card.h,
                );
                fill(gap, Rgba([18, 30, 34, 255]));
                fill(
                    layout::card_part(card, layout::CARD_NAME),
                    Rgba([*shade; 4]),
                );
                // The name: a light bar whose place goes with the shade. An empty slot has none.
                if *shade > 0 {
                    fill(name_bar(i, *shade), Rgba([255; 4]));
                }
            }
        }
        img
    }

    /// The bar standing for card `i`'s name at that shade.
    fn name_bar(i: usize, shade: u8) -> Region {
        let strip = layout::card_part(layout::shop_card(i), layout::CARD_NAME);
        Region::new(
            strip.x + 10.0 + f32::from(shade) / 2.0,
            strip.y + 12.0,
            30.0,
            16.0,
        )
    }

    /// Paints `r` of `img` one colour, as `screen` places it.
    fn paint(img: &mut RgbaImage, screen: Screen, r: Region, colour: Rgba<u8>) {
        let Px { x, y, w, h } = screen.pixels(r);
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
        let bar = Region::new(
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
        let unit = Region::new(card.x + card.w - 60.0, card.y - 20.0, 120.0, 120.0);
        paint(&mut img, screen, unit, Rgba([230, 120, 200, 255]));
        assert!(Rig::new(NAMES).read(&img).visible);
        // Two covered gaps are something else on screen.
        let card = layout::shop_card(2);
        let unit = Region::new(card.x + card.w - 60.0, card.y - 20.0, 120.0, 120.0);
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
        assert!(first.visible && first.ocr_ran);
        assert!(
            first.cards.iter().all(|c| c.changed),
            "nothing to compare yet"
        );
        assert_eq!(first.cards[0].name, "Jinx");
        assert!(first.cards.iter().all(|c| c.occupied && !c.confirmed));
        assert!(!first.traits_ran && first.cards.iter().all(|c| c.traits.is_none()));
        assert_eq!(rig.asked(), [Asked::Names]);
        // The first still frame checks every name alone; they agree.
        let second = rig.read(&frame(true, [50; 5]));
        assert!(!second.ocr_ran && second.cards.iter().all(|c| !c.changed));
        assert_eq!(rig.asked(), [Asked::Check(5)]);
        assert!(second.cards.iter().all(|c| c.confirmed));
        assert_eq!(second.cards[4].name, "Nunu");
        // The next reads the trait lines.
        let third = rig.read(&frame(true, [50; 5]));
        assert!(third.traits_ran, "a still shop reads its trait lines");
        assert_eq!(rig.asked(), [Asked::Traits]);
        assert_eq!(
            third.cards[0].traits.as_deref(),
            Some(&["Trait".to_owned(), "Jinx".to_owned()][..])
        );
        // Then nothing, until the trait lines' second read a moment later.
        for _ in 0..10 {
            let quiet = rig.read(&frame(true, [50; 5]));
            assert!(!quiet.ocr_ran && !quiet.traits_ran);
            assert_eq!(quiet.cards[0].traits, third.cards[0].traits);
        }
        assert_eq!(rig.asked(), []);
        assert!(rig.read(&frame(true, [50; 5])).traits_ran);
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
            let strip = layout::card_part(layout::shop_card(2), layout::CARD_NAME);
            paint(&mut img, screen, strip, Rgba([shade, shade, shade, 255]));
            let edge = Region::new(strip.x + glow, strip.y + strip.h - 5.0, 80.0, 5.0);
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
            assert!(!got.ocr_ran && !got.cards[2].changed && got.cards[2].confirmed);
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
        assert!(
            rerolled.ocr_ran && !rerolled.traits_ran,
            "names first, alone"
        );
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
        assert!(settled.traits_ran);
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

    /// The Vi case (dataset match -m1798045965, shop/1798047531003): a card whose name the row
    /// misses is read alone on the same frame; it is a card, not an empty slot, either way.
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
        let lines = layout::card_part(layout::shop_card(1), layout::CARD_TRAITS);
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
        let mut reread = false;
        for _ in 0..11 {
            reread |= rig.read(&shop).traits_ran;
        }
        assert!(reread);
        assert!(rig.read(&shop).cards[1].traits.is_some());
    }

    #[test]
    fn a_hidden_shop_forgets_what_it_read() {
        let mut rig = Rig::new(NAMES);
        for _ in 0..3 {
            rig.read(&frame(true, [50; 5]));
        }
        assert!(!rig.read(&frame(false, [50; 5])).visible);
        let back = rig.read(&frame(true, [50; 5]));
        assert!(back.ocr_ran, "read fresh");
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

    /// Card 0's left edge, in pixels of a 3440-wide frame.
    fn card_x(read: &ShopRead) -> f32 {
        read.cards[0].rect[0] * 3440.0
    }

    /// Where a frame's shop is found to the pixel, from scratch.
    fn found_x(img: &RgbaImage) -> f32 {
        card_x(&Rig::new(NAMES).read(img))
    }

    /// A locked shop's place is checked on its own columns alone: the score is the very one the
    /// whole row would give it, down to the bit, edges off the frame included.
    #[test]
    fn a_shift_scores_the_same_measured_alone() {
        for (width, height) in [
            (3440, 1440),
            (1920, 1080),
            (1281, 719),
            (900, 1440),
            (3, 720),
        ] {
            // Noise, so that every column has a step of its own.
            let mut seed = 1u32;
            let img = RgbaImage::from_fn(width, height, |_, _| {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let [_, r, g, b] = seed.to_le_bytes();
                Rgba([r, g, b, 255])
            });
            let (rows, top) = band(&img);
            let band = Band {
                img: &rows,
                top,
                height,
            };
            let columns = || EdgeColumns::of(&Screen::new(width, height)).unwrap();
            let edges = columns().measure(band);
            let far = width as f32;
            let shifts = (-140..=140).map(|dx| dx as f32);
            for dx in shifts.chain([-3.0 * far, -far, -far / 2.0, far / 2.0, far]) {
                let (alone, whole) = (columns().score(band, dx), edges.score(dx));
                assert_eq!(
                    alone.to_bits(),
                    whole.to_bits(),
                    "{width}x{height} at {dx}: {alone}, {whole}"
                );
            }
            assert!(width < 1000 || edges.score(0.0) > 0.0);
        }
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
        let mut fill = |r: Region, shade: u8| {
            paint(&mut covered, base, r, Rgba([shade, shade, shade, 255]));
        };
        for i in 0..3 {
            let card = layout::shop_card(i);
            let width = layout::SHOP_CARD_PITCH - card.w;
            let gap = Region::new(card.x + card.w, card.y, width, card.h);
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
            100,
            100,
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
            100,
            100,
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
                    let want = screen.bbox(layout::shop_card(i));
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
}
