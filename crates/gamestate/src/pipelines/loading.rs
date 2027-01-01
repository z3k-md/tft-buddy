//! The loading screen before a match: a card for each of the eight players, in two rows of four,
//! with their little legend's art, their name and, under it, its portrait in a small gold ring.
//! The local player's card is among them, its name in gold; the others' are cream.
//!
//! The names are the ones the player list shows, larger, and on screen for a good while before
//! the match with nothing drawn over them. So they're read here, once, and the list's rows are
//! held to them ([`crate::players`]).

use std::sync::Arc;

use buddy_vision::Frame;
use buddy_vision::ocr::TextReader;
use image::{Rgba, RgbaImage};

use crate::cut::{Cut, Region};
use crate::layout::{
    LOADING_COLUMNS, LOADING_NAME, LOADING_PORTRAIT_DY, LOADING_PORTRAIT_R, LOADING_ROWS, Screen,
    Spot,
};
use crate::pipeline::Pipeline;
use crate::pixel;
use crate::players::{Extent, NameVotes, name};
use crate::state::{Loading, LoadingCard, Reading};

const CARDS: usize = LOADING_ROWS.len() * LOADING_COLUMNS.len();

/// The gold of the local player's name, and the cream of the others'.
const GOLD: [f32; 3] = [200.0, 157.0, 60.0];
const CREAM: [f32; 3] = [242.0, 230.0, 210.0];
/// How far a colour may be from another and be the same.
const NEAR: f32 = 45.0;
/// How far from a name's colour a pixel holds none of its ink.
const FAR: f32 = 150.0;

/// Points looked at around each portrait's rim, the share that must be gold there and the most
/// that may be just outside it, and the portraits that must have one: nothing else in the game
/// puts gold rings in all these places.
const RIM_POINTS: usize = 24;
const RIM_SHARE: f32 = 0.55;
const RIM_OUTSIDE: f32 = 0.35;
const RIM_GAP: f32 = 7.0;
const RIMS: usize = 7;
/// The least red of a portrait's gold rim, lit or in shade.
const GOLD_RED: i32 = 100;

/// The height of a name's capitals, reference units.
const CAPITALS: f32 = 17.0;
/// How much a name is scaled up for the OS engine, from its size at 1440 pixels tall.
const SCALES: [f32; 4] = [2.0, 1.5, 2.5, 3.0];
/// Longer than this without a loading screen, and the next one is another match's.
const SAME_SCREEN_MS: u64 = 45_000;

/// Whether a frame shows the loading screen, by the gold rims of its portraits. Cheap: a few
/// hundred pixels.
pub fn shown(frame: Frame<'_>, screen: &Screen) -> bool {
    let gold_at = |x: f32, y: f32| {
        let p = Spot::new(LOADING_NAME.anchor, x, y, 1.0, 1.0).bbox(screen);
        pixel::at(frame, p.x, p.y).is_some_and(|p| pixel::is_gold(p, GOLD_RED))
    };
    // The share of the points around a portrait, a few pixels either way, that are gold.
    let gold = |(x, y): (f32, f32), r: f32, either_way: i32| {
        let points = (0..RIM_POINTS).filter(|&i| {
            let a = i as f32 / RIM_POINTS as f32 * std::f32::consts::TAU;
            (-either_way..=either_way).any(|d| {
                let r = r + d as f32;
                gold_at(x + r * a.cos(), y + LOADING_PORTRAIT_DY + r * a.sin())
            })
        });
        points.count() as f32 / RIM_POINTS as f32
    };
    let rims = middles().filter(|&at| {
        gold(at, LOADING_PORTRAIT_R, 2) >= RIM_SHARE
            && gold(at, LOADING_PORTRAIT_R + RIM_GAP, 0) <= RIM_OUTSIDE
    });
    rims.count() >= RIMS
}

/// The middle of every card's name, the top row left to right, then the bottom one.
fn middles() -> impl Iterator<Item = (f32, f32)> {
    LOADING_ROWS
        .into_iter()
        .flat_map(|y| LOADING_COLUMNS.into_iter().map(move |x| (x, y)))
}

pub struct LoadingPipeline {
    ocr: Arc<dyn TextReader>,
    showing: Option<Showing>,
}

struct Showing {
    /// When it was first and last seen.
    since_ms: u64,
    seen_ms: u64,
    /// On what each card's name says.
    votes: [NameVotes; CARDS],
}

impl LoadingPipeline {
    pub fn new(ocr: Arc<dyn TextReader>) -> Self {
        Self { ocr, showing: None }
    }

    fn showing(&mut self, t_ms: u64) -> &mut Showing {
        let same = |s: &Showing| t_ms.saturating_sub(s.seen_ms) < SAME_SCREEN_MS;
        let last = self.showing.take().filter(same);
        let (since_ms, votes) = last.map_or((t_ms, Default::default()), |s| (s.since_ms, s.votes));
        self.showing.insert(Showing {
            since_ms,
            seen_ms: t_ms,
            votes,
        })
    }
}

impl Pipeline for LoadingPipeline {
    fn region(&self) -> Region {
        Region::Loading
    }

    fn read(&mut self, cut: &Cut) -> Reading {
        let u = cut.screen().scale;
        let ocr = self.ocr.clone();
        let showing = self.showing(cut.meta.t_ms);
        let spots: Vec<RgbaImage> = middles()
            .map(|(x, y)| cut.crop(cut.spot(LOADING_NAME.offset(x, y))))
            .collect();
        // The one name in gold.
        let mut gold = (0..CARDS).filter(|&card| in_gold(&spots[card]));
        let your_card = gold.next().filter(|_| gold.next().is_none());
        let mut cards = Vec::new();
        for (card, (spot, votes)) in spots.iter().zip(&mut showing.votes).enumerate() {
            let you = your_card == Some(card);
            if votes.wants(Extent::Whole) {
                let image = ink(spot, if you { GOLD } else { CREAM });
                let read = |n| {
                    let scale = SCALES[n % SCALES.len()] / u;
                    name::read(ocr.as_ref(), &image, scale, CAPITALS * u)
                };
                votes.ask(SCALES.len(), Extent::Whole, read);
            }
            cards.push(LoadingCard {
                name: votes.text().map(str::to_string),
                you,
            });
        }
        Reading::Loading {
            loading: Some(Loading {
                since_ms: showing.since_ms,
                seen_ms: showing.seen_ms,
                cards,
            }),
        }
    }

    fn reset(&mut self) {
        self.showing = None;
    }
}

fn distance(p: &Rgba<u8>, c: [f32; 3]) -> f32 {
    let d = |i: usize| (p[i] as f32 - c[i]).powi(2);
    (d(0) + d(1) + d(2)).sqrt()
}

/// Whether a card's name is in gold: more of its spot is that than cream.
fn in_gold(spot: &RgbaImage) -> bool {
    let near = |c: [f32; 3]| spot.pixels().filter(|p| distance(p, c) < NEAR).count();
    near(GOLD) > near(CREAM)
}

/// A name's ink, white on black: how near each pixel is to its colour.
fn ink(spot: &RgbaImage, colour: [f32; 3]) -> RgbaImage {
    RgbaImage::from_fn(spot.width(), spot.height(), |x, y| {
        let far = distance(spot.get_pixel(x, y), colour);
        let v = ((1.0 - (far - NEAR * 0.5).max(0.0) / (FAR - NEAR * 0.5)) * 255.0).max(0.0) as u8;
        Rgba([v, v, v, 255])
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ingress::Ingress;
    use crate::testing::Says;
    use buddy_vision::ocr::NoOcr;

    /// A loading screen in a window `w` by `h`, the card at `you` with a gold name.
    fn screen(w: u32, h: u32, you: usize) -> RgbaImage {
        let at = Screen::new(w, h);
        let colour = |c: [f32; 3]| Rgba([c[0] as u8, c[1] as u8, c[2] as u8, 255]);
        let mut frame = RgbaImage::from_pixel(w, h, Rgba([12, 24, 40, 255]));
        for (i, (x, y)) in middles().enumerate() {
            let middle = LOADING_NAME.anchor;
            let name = Spot::new(middle, x - 50.0, y - 9.0, 100.0, 18.0).px(&at);
            let c = colour(if i == you { GOLD } else { CREAM });
            for py in name.y..name.y + name.h {
                for px in name.x..name.x + name.w {
                    frame.put_pixel(px, py, c);
                }
            }
            let r = LOADING_PORTRAIT_R + 2.0;
            let face = Spot::new(middle, x - r, y + LOADING_PORTRAIT_DY - r, 2.0 * r, 2.0 * r);
            let face = face.px(&at);
            for py in face.y..face.y + face.h {
                for px in face.x..face.x + face.w {
                    let half = (face.w as f32 / 2.0, face.h as f32 / 2.0);
                    let far = (px as f32 - face.x as f32 - half.0)
                        .hypot(py as f32 - face.y as f32 - half.1);
                    if (far - LOADING_PORTRAIT_R * at.scale).abs() <= 2.0 {
                        frame.put_pixel(px, py, Rgba([170, 130, 60, 255]));
                    }
                }
            }
        }
        frame
    }

    fn loading_cut(frame: &RgbaImage, t_ms: u64) -> Option<Cut> {
        let cuts = Ingress::new().cut(frame, t_ms);
        cuts.into_iter().find(|c| c.region() == Region::Loading)
    }

    fn read(p: &mut LoadingPipeline, frame: &RgbaImage, t_ms: u64) -> Loading {
        match p.read(&loading_cut(frame, t_ms).expect("a loading screen")) {
            Reading::Loading { loading: Some(l) } => l,
            r => panic!("{r:?}"),
        }
    }

    #[test]
    fn a_loading_screen_is_known_by_its_portraits_at_any_size() {
        for (w, h) in [(3440, 1440), (1920, 1080), (2560, 1440), (3840, 2160)] {
            assert!(loading_cut(&screen(w, h, 2), 1).is_some(), "{w}x{h}");
        }
        for shade in [Rgba([0, 0, 0, 255]), Rgba([170, 130, 60, 255])] {
            let flat = RgbaImage::from_pixel(3440, 1440, shade);
            assert!(loading_cut(&flat, 1).is_none());
        }
    }

    #[test]
    fn the_card_with_its_name_in_gold_is_yours() {
        let mut p = LoadingPipeline::new(Arc::new(Says("Moonpie")));
        let l = read(&mut p, &screen(1920, 1080, 5), 1);
        let you: Vec<usize> = (0..8).filter(|&i| l.cards[i].you).collect();
        assert_eq!(you, [5]);
        assert_eq!(l.others(), vec![Some("Moonpie".to_string()); 7]);
    }

    #[test]
    fn a_later_screen_is_another_matchs() {
        let mut p = LoadingPipeline::new(Arc::new(NoOcr));
        let frame = screen(2560, 1440, 0);
        assert_eq!(read(&mut p, &frame, 1_000).since_ms, 1_000);
        let l = read(&mut p, &frame, 5_000);
        assert_eq!((l.since_ms, l.seen_ms), (1_000, 5_000));
        let next = 5_000 + SAME_SCREEN_MS;
        assert_eq!(read(&mut p, &frame, next).since_ms, next);
    }
}
