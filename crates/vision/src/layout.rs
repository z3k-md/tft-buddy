//! Where things are on screen, and the rectangles and screen geometry the game-state reader
//! shares with the shop reader.
//!
//! The game's UI scales with the window height, so regions are written in a 1440-pixel-tall
//! reference frame, with x measured from the centre of the window: on a 3440×1440 window an x of
//! -550 means 1720 − 550 = 1170 pixels.
//!
//! The bottom HUD (the shop) is centred, but the game doesn't always draw it at the same spot: it
//! has been seen ~90 px left of centre on the same window size. Every region is moved by the
//! offset it was found at ([`Screen::hud_dx`]). The shop reader locks that offset
//! (`shop::HudLock`) and then only checks that the shop is still there; the game-state reader
//! looks for it in each frame (`shop::hud_offset`).
//!
//! A rectangle in reference units becomes a [`Bbox`] in frame pixels, then a whole-pixel [`Px`]
//! clipped to the frame by one of two conventions, which callers pick explicitly because their
//! crops were measured with it: [`Bbox::floored`] (the shop reader's) and [`Bbox::rounded`] (the
//! game-state reader's).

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

    /// Whole pixels clipped to a `width`×`height` frame, each edge clamped to the frame and then
    /// rounded down.
    pub fn floored(self, width: u32, height: u32) -> Px {
        let x0 = self.x.max(0.0).min(width as f32) as u32;
        let y0 = self.y.max(0.0).min(height as f32) as u32;
        let x1 = (self.x + self.w).max(0.0).min(width as f32) as u32;
        let y1 = (self.y + self.h).max(0.0).min(height as f32) as u32;
        Px::span(x0, y0, x1, y1)
    }

    /// Whole pixels clipped to a `width`×`height` frame, each edge rounded to the nearest pixel
    /// and then clamped to the frame.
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
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub struct Px {
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
}

impl Px {
    /// The rectangle from `(x0, y0)` to `(x1, y1)`, empty when they're the wrong way round.
    fn span(x0: u32, y0: u32, x1: u32, y1: u32) -> Px {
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

/// A rectangle in reference units, x from the bottom HUD's centre.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Region {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Region {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }

    /// Moves the region by reference units.
    pub const fn offset(self, dx: f32, dy: f32) -> Self {
        Self {
            x: self.x + dx,
            y: self.y + dy,
            ..self
        }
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

    /// The x of the bottom HUD's centre, in pixels: the window's centre moved by the HUD offset.
    pub fn hud_x(&self) -> f32 {
        self.centre_x() + self.hud_dx * self.scale
    }

    /// A rectangle in reference units, `x` from `origin_x` (pixels) and `y` from the top, in
    /// frame pixels.
    pub fn place(&self, origin_x: f32, x: f32, y: f32, w: f32, h: f32) -> Bbox {
        Bbox {
            x: origin_x + x * self.scale,
            y: y * self.scale,
            w: w * self.scale,
            h: h * self.scale,
        }
    }

    /// A HUD region in frame pixels.
    pub fn bbox(&self, r: Region) -> Bbox {
        self.place(self.hud_x(), r.x, r.y, r.w, r.h)
    }

    /// A HUD region in whole pixels clipped to the frame, [`Bbox::floored`].
    pub fn pixels(&self, r: Region) -> Px {
        self.bbox(r).floored(self.width, self.height)
    }

    /// Reference units to pixels.
    pub fn units(&self, u: f32) -> f32 {
        u * self.scale
    }
}

/// The first shop card; the others follow at [`SHOP_CARD_PITCH`].
pub const SHOP_CARD: Region = Region::new(-552.0, 1236.0, 258.0, 204.0);
pub const SHOP_CARD_PITCH: f32 = 270.0;
pub const SHOP_SLOTS: usize = 5;
/// Champion name strip inside a card, relative to the card's top-left corner.
pub const CARD_NAME: Region = Region::new(4.0, 155.0, 205.0, 42.0);
/// The card's trait lines (icon and name, one trait a line, stacked above the name strip),
/// relative to the card's top-left corner. Three lines fit: two of the unit's own and a
/// lobby trait such as Set 19's Collab.
pub const CARD_TRAITS: Region = Region::new(4.0, 30.0, 200.0, 122.0);

pub fn shop_card(index: usize) -> Region {
    SHOP_CARD.offset(SHOP_CARD_PITCH * index as f32, 0.0)
}

/// A part of a card ([`CARD_NAME`], [`CARD_TRAITS`]) placed on that card.
pub fn card_part(card: Region, part: Region) -> Region {
    part.offset(card.x, card.y)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn x_counts_from_the_centre_on_ultrawide() {
        let s = Screen::new(3440, 1440);
        let b = s.bbox(shop_card(0));
        assert_eq!((b.x, b.y), (1168.0, 1236.0));
        let b = s.bbox(shop_card(4));
        assert_eq!(b.x, 1168.0 + 4.0 * 270.0);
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
    fn scales_with_height() {
        let s = Screen::new(1920, 1080);
        let b = s.bbox(SHOP_CARD);
        assert!((b.x - (960.0 - 552.0 * 0.75)).abs() < 0.01);
        assert!((b.y - 1236.0 * 0.75).abs() < 0.01);
    }
}
