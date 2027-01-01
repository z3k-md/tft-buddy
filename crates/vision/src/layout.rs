//! Where things are on screen, for the shop reader and the game-state reader.
//!
//! The game's UI scales with the window's height, so places are written in **reference units**: the
//! pixels of a 1440-pixel-tall window. A spot's x is measured from the place the element hangs from,
//! its [`Anchor`], which stays put as the window gets wider or narrower. The game doesn't always draw
//! the bottom HUD at the window's centre (it has been seen ~90 px left of it on the same window
//! size), so how far off it is has to be found on screen first ([`Screen::hud_dx`]).

/// A rectangle in frame pixels.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Bbox {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Bbox {
    /// Whether a point falls inside, edges included.
    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.x && x <= self.x + self.w && y >= self.y && y <= self.y + self.h
    }

    /// Whole pixels clipped to a `width`×`height` frame, each edge rounded down: what the shop
    /// reader's areas were measured with.
    pub(crate) fn floored(self, width: u32, height: u32) -> Px {
        let x0 = self.x.max(0.0).min(width as f32) as u32;
        let y0 = self.y.max(0.0).min(height as f32) as u32;
        let x1 = (self.x + self.w).max(0.0).min(width as f32) as u32;
        let y1 = (self.y + self.h).max(0.0).min(height as f32) as u32;
        Px::span(x0, y0, x1, y1)
    }

    /// Whole pixels clipped to a `width`×`height` frame, each edge rounded to the nearest: what the
    /// game-state reader's spots were measured with.
    pub fn rounded(self, width: u32, height: u32) -> Px {
        let clamp = |v: f32, max: u32| v.round().clamp(0.0, max as f32) as u32;
        let (x0, y0) = (clamp(self.x, width), clamp(self.y, height));
        let (x1, y1) = (
            clamp(self.x + self.w, width),
            clamp(self.y + self.h, height),
        );
        Px::span(x0, y0, x1, y1)
    }
}

/// A rectangle in whole frame pixels.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize, ts_rs::TS,
)]
pub struct Px {
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
}

impl Px {
    /// The rectangle from `(x0, y0)` to `(x1, y1)`, empty when they're the wrong way round.
    pub fn span(x0: u32, y0: u32, x1: u32, y1: u32) -> Px {
        Px {
            x: x0,
            y: y0,
            w: x1.saturating_sub(x0),
            h: y1.saturating_sub(y0),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.w == 0 || self.h == 0
    }

    /// The column just past its last, and the row.
    pub fn right(&self) -> u32 {
        self.x + self.w
    }

    pub fn bottom(&self) -> u32 {
        self.y + self.h
    }

    /// The rectangle around both.
    pub fn union(self, o: Px) -> Px {
        Px::span(
            self.x.min(o.x),
            self.y.min(o.y),
            self.right().max(o.right()),
            self.bottom().max(o.bottom()),
        )
    }
}

impl From<Px> for Bbox {
    fn from(r: Px) -> Bbox {
        Bbox {
            x: r.x as f32,
            y: r.y as f32,
            w: r.w as f32,
            h: r.h as f32,
        }
    }
}

/// Height of the reference frame all layout numbers are written for.
pub const REF_HEIGHT: f32 = 1440.0;

/// What a spot's x is measured from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Anchor {
    Left,
    Center,
    Hud,
    Right,
}

/// A rectangle in reference units: x from its [`Anchor`], y from the window's top.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Spot {
    pub anchor: Anchor,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Spot {
    pub const fn new(anchor: Anchor, x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { anchor, x, y, w, h }
    }

    /// A spot on the bottom HUD, as all of the shop is.
    pub(crate) const fn hud(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self::new(Anchor::Hud, x, y, w, h)
    }

    /// The same spot moved by reference units.
    pub const fn offset(self, dx: f32, dy: f32) -> Self {
        Self {
            x: self.x + dx,
            y: self.y + dy,
            ..self
        }
    }

    /// The spot in frame pixels.
    pub fn bbox(self, screen: &Screen) -> Bbox {
        let origin = match self.anchor {
            Anchor::Left => 0.0,
            Anchor::Center => screen.centre_x(),
            Anchor::Hud => screen.centre_x() + screen.units(screen.hud_dx),
            Anchor::Right => screen.width as f32,
        };
        Bbox {
            x: origin + screen.units(self.x),
            y: screen.units(self.y),
            w: screen.units(self.w),
            h: screen.units(self.h),
        }
    }

    /// The spot in whole frame pixels, clipped to the frame (empty when wholly outside it): each
    /// edge rounded to the nearest pixel ([`Bbox::rounded`]).
    pub fn px(self, screen: &Screen) -> Px {
        self.bbox(screen).rounded(screen.width, screen.height)
    }

    /// [`Spot::px`] with each edge rounded down ([`Bbox::floored`]).
    pub(crate) fn floored(self, screen: &Screen) -> Px {
        self.bbox(screen).floored(screen.width, screen.height)
    }
}

/// One frame size's geometry: turns reference units into its pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Screen {
    pub width: u32,
    pub height: u32,
    /// Pixels per reference unit.
    pub scale: f32,
    /// How far the bottom HUD sits right of the window's centre, in reference units.
    pub hud_dx: f32,
}

impl Screen {
    pub fn new(width: u32, height: u32) -> Self {
        Self {
            width,
            height,
            scale: height as f32 / REF_HEIGHT,
            hud_dx: 0.0,
        }
    }

    /// The same screen with the bottom HUD moved by `dx` reference units.
    pub fn with_hud(self, dx: f32) -> Self {
        Self { hud_dx: dx, ..self }
    }

    /// The x of the window's centre, in pixels.
    pub fn centre_x(&self) -> f32 {
        self.width as f32 / 2.0
    }

    /// Reference units to pixels.
    pub(crate) fn units(&self, u: f32) -> f32 {
        u * self.scale
    }
}

pub const SHOP_SLOTS: usize = 5;
/// The first shop card; the others follow at [`SHOP_CARD_PITCH`].
pub(crate) const SHOP_CARD: Spot = Spot::hud(-552.0, 1236.0, 258.0, 204.0);
pub(crate) const SHOP_CARD_PITCH: f32 = 270.0;

/// A part of a shop card, in reference units from the card's top-left corner.
#[derive(Clone, Copy)]
pub(crate) struct CardPart {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl CardPart {
    const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }

    /// Where that slot's card has it.
    pub fn of(self, slot: usize) -> Spot {
        let card = shop_card(slot);
        Spot::hud(card.x + self.x, card.y + self.y, self.w, self.h)
    }
}

/// A card's name strip.
pub(crate) const CARD_NAME: CardPart = CardPart::new(4.0, 155.0, 205.0, 42.0);
/// The name strip without the cost at its right end.
pub(crate) const CARD_NAME_TEXT: CardPart = CardPart {
    w: CARD_NAME.w * 0.75,
    ..CARD_NAME
};
/// A card's trait lines: one trait a line, stacked above the name strip. Three fit: two of the
/// unit's own and a lobby trait such as Set 19's Collab.
pub(crate) const CARD_TRAITS: CardPart = CardPart::new(4.0, 30.0, 200.0, 122.0);

pub(crate) fn shop_card(slot: usize) -> Spot {
    SHOP_CARD.offset(SHOP_CARD_PITCH * slot as f32, 0.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn x_counts_from_the_anchor() {
        let s = Screen::new(3440, 1440);
        let x = |anchor, x, s: &Screen| Spot::new(anchor, x, 0.0, 5.0, 5.0).px(s).x;
        assert_eq!(x(Anchor::Left, 10.0, &s), 10);
        assert_eq!(x(Anchor::Center, -10.0, &s), 1710);
        assert_eq!(x(Anchor::Right, -10.0, &s), 3430);
        assert_eq!(x(Anchor::Hud, 0.0, &s.with_hud(-86.0)), 1634);
        let card = shop_card(4).bbox(&s);
        assert_eq!((card.x, card.y), (1168.0 + 4.0 * 270.0, 1236.0));
    }

    #[test]
    fn the_two_conventions_differ_only_in_rounding() {
        let b = Bbox {
            x: 10.6,
            y: -3.0,
            w: 20.0,
            h: 5.4,
        };
        let px = |x, y, w, h| Px { x, y, w, h };
        assert_eq!(b.floored(100, 100), px(10, 0, 20, 2));
        assert_eq!(b.rounded(100, 100), px(11, 0, 20, 2));
        let past = Bbox {
            x: 95.0,
            y: 0.0,
            w: 20.0,
            h: 1.0,
        };
        assert_eq!(past.floored(100, 100), px(95, 0, 5, 1));
        assert!(Bbox::from(px(1, 2, 3, 4)).contains(4.0, 6.0));
    }

    #[test]
    fn spots_scale_with_height_and_clip() {
        let s = Screen::new(1920, 1080);
        let p = Spot::new(Anchor::Right, -100.0, 100.0, 200.0, 40.0).px(&s);
        assert_eq!((p.x, p.y, p.w, p.h), (1845, 75, 75, 30));
    }
}
