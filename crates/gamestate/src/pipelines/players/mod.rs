//! The player list down the right edge: eight rows at a fixed pitch, ordered by HP, each a name
//! and an HP box. The local player's row is drawn larger, a big HP number and no name, and pushes
//! the rows under it down a little; the row of a player being watched slides left a little.
//!
//! A row's name isn't read each time: the [`Roster`] knows whose it is by its picture, and says
//! their name. The OS engine reads a name only until the roster has settled what it says.

mod badge;
mod list;
mod name;

use std::sync::Arc;

use buddy_vision::ocr::TextReader;

use crate::cut::{Cut, Region};
use crate::layout::{PLAYER_SLOTS, player_row};
use crate::names;
use crate::pipeline::Pipeline;
use crate::roster::{Look, Roster};
use crate::state::{GameState, Player, Reading};
pub(crate) use list::List;
use list::Row;

/// The local player's frame sits this far below the middle of its row's spot, reference units.
const YOU_DY: f32 = 5.0;

/// How much a name's picture is scaled up for the OS engine, from its size at 1440 pixels tall:
/// it slips differently at each, so each read of a name is one of these in turn.
const NAME_SCALES: &[f32] = &[2.5, 3.5, 1.5, 4.0];
/// The height of a name's capitals.
const CAPITALS: f32 = 14.0;
/// Reads of an unsettled name made from one cut.
const READS_PER_CUT: usize = 3;

pub struct PlayersPipeline {
    ocr: Arc<dyn TextReader>,
    roster: Roster,
    /// The capture time of the loading screen the roster was told of.
    loading: Option<u64>,
}

impl PlayersPipeline {
    pub fn new(ocr: Arc<dyn TextReader>) -> Self {
        Self {
            ocr,
            roster: Roster::default(),
            loading: None,
        }
    }

    /// Who the pipeline takes the rows for.
    #[cfg(test)]
    fn roster(&self) -> &Roster {
        &self.roster
    }

    /// Votes on what an unsettled player's name says, off their picture.
    fn read_name(&mut self, id: u32) {
        let _span = buddy_perf::span("players.name");
        let Some(e) = self.roster.get_mut(id) else {
            return;
        };
        let whole = e.picture.whole();
        let image = e.picture.draw();
        for _ in 0..READS_PER_CUT {
            if e.names.settled() {
                break;
            }
            let scale = NAME_SCALES[e.names.tries() % NAME_SCALES.len()];
            e.names.vote(
                names::read(self.ocr.as_ref(), &image, scale, CAPITALS),
                whole,
            );
        }
    }
}

impl Pipeline for PlayersPipeline {
    fn region(&self) -> Region {
        Region::Players
    }

    /// Takes the names off the loading screen, once for each one seen: it comes before every
    /// match, so whoever the roster knew before it is gone.
    fn see(&mut self, state: &GameState) {
        let Some(loading) = &state.loading else {
            return;
        };
        if self.loading != Some(loading.since_ms) {
            self.loading = Some(loading.since_ms);
            self.roster = Roster::default();
        }
        // Later looks at the same screen may have settled a name.
        self.roster.expect(loading.others());
    }

    fn read(&mut self, cut: &Cut) -> Reading {
        let list = List::new(&cut.image, cut.meta.x, &cut.screen());
        let rows = {
            let _span = buddy_perf::span("players.rows");
            list.rows()
        };
        if rows.iter().all(|r| r.you) {
            // The list is off screen or under a panel. The damage chart leaves the local player's
            // row, at the top.
            return Reading::Players { players: None };
        }
        let ids = {
            let _span = buddy_perf::span("players.place");
            let others = rows.iter().filter(|r| !r.you);
            let looks: Vec<Option<Look>> = others.map(|r| name::look(&list, r)).collect();
            self.roster.place(&looks)
        };
        for id in ids.iter().flatten() {
            self.read_name(*id);
        }
        self.roster.pair();
        let mut ids = ids.into_iter();
        let player = |(row, slot): (&Row, usize)| {
            let (id, name) = if row.you {
                (None, Some(""))
            } else {
                let id = ids.next().flatten();
                (id, id.and_then(|id| self.roster.get(id)?.names.text()))
            };
            Player {
                slot,
                name: name.map(str::to_string),
                hp: row.hp,
                you: row.you,
                id,
            }
        };
        let players = rows.iter().zip(slots(&rows, cut)).map(player).collect();
        Reading::Players {
            players: Some(players),
        }
    }

    /// The capture restarted: a new window, or the same match in one that was resized. The rows
    /// to come tell which.
    fn reset(&mut self) {
        self.roster.doubt();
    }

    fn new_match(&mut self) {
        self.roster = Roster::default();
        self.loading = None;
    }
}

/// The slot of each row, top to bottom: the one it's nearest, each row in a slot of its own. A
/// row changing places is between two.
fn slots(rows: &[Row], cut: &Cut) -> Vec<usize> {
    let middles: [f32; PLAYER_SLOTS] = std::array::from_fn(|slot| {
        let spot = cut.spot(player_row(slot));
        spot.y as f32 + spot.h as f32 / 2.0
    });
    let mut out: Vec<usize> = Vec::new();
    for r in rows {
        let lower = if r.you { YOU_DY } else { 0.0 };
        let y = r.y - lower * cut.screen().scale;
        let near = (0..PLAYER_SLOTS)
            .min_by(|&a, &b| (middles[a] - y).abs().total_cmp(&(middles[b] - y).abs()))
            .unwrap_or(0);
        out.push(out.last().map_or(near, |&last| near.max(last + 1)));
    }
    // Rows pushed past the end close up from it.
    let mut end = PLAYER_SLOTS;
    for slot in out.iter_mut().rev() {
        *slot = (*slot).min(end.saturating_sub(1));
        end = *slot;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::badge::{RIM_R, X as BADGE_X};
    use super::list::{BIG_LAYOUT, HP_LAYOUT};
    use super::*;
    use crate::cut::CutMeta;
    use crate::digits;
    use crate::layout::Screen;
    use crate::state::{Loading, LoadingCard};
    use buddy_vision::VisionError;
    use buddy_vision::ocr::{NoOcr, OcrLine, OcrWord};
    use image::imageops::{FilterType, resize};
    use image::{Rgba, RgbaImage};
    use std::sync::atomic::{AtomicUsize, Ordering};

    const GOLD: Rgba<u8> = Rgba([156, 121, 49, 255]);
    const DARK: Rgba<u8> = Rgba([18, 20, 30, 255]);
    const PLATE: Rgba<u8> = Rgba([50, 55, 65, 255]);
    const SCENE: Rgba<u8> = Rgba([90, 120, 170, 255]);
    const NAME: Rgba<u8> = Rgba([235, 230, 215, 255]);
    /// The rows' spots start this far into the cut.
    const LEFT: i32 = 80;

    /// What a drawn row shows.
    #[derive(Clone, Copy)]
    enum Shows {
        You,
        /// The player with this seed's name.
        Player(u32),
        /// Something over their name.
        Popup,
        /// A badge over the last letters of their name.
        Badged(u32),
    }
    use Shows::{Badged, Player as P, Popup, You};

    fn fill(image: &mut RgbaImage, (x, y, w, h): (i32, i32, i32, i32), c: Rgba<u8>) {
        for py in y.max(0)..(y + h).min(image.height() as i32) {
            for px in x.max(0)..(x + w).min(image.width() as i32) {
                image.put_pixel(px as u32, py as u32, c);
            }
        }
    }

    /// The width of a seed's name: tells the fake engine who it is.
    fn width(seed: u32) -> i32 {
        60 + 12 * seed as i32
    }

    fn name(image: &mut RgbaImage, seed: u32, y: i32) {
        let end = LEFT + 155;
        let mut n = seed.wrapping_mul(2_654_435_761);
        let mut x = end - width(seed);
        while x < end {
            n = n.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            let wide = (2 + (n >> 16) as i32 % 4).min(end - x);
            let tall = if (n >> 20) & 1 == 0 { 10 } else { 14 };
            fill(image, (x, y + 6 - tall, wide, tall), NAME);
            x += wide + 2;
        }
    }

    /// A list in a window 1440 pixels tall.
    fn list(rows: &[(Shows, u32)]) -> RgbaImage {
        let mut image = RgbaImage::from_pixel(302, 858, SCENE);
        for (slot, &(shows, hp)) in rows.iter().enumerate() {
            let y = 30 + (107.3 * slot as f32) as i32;
            if let You = shows {
                let y = y + 5;
                fill(&mut image, (LEFT + 135, y - 23, 87, 47), GOLD);
                fill(&mut image, (LEFT + 137, y - 21, 85, 43), DARK);
                digits::BIG.draw(&mut image, (LEFT, y - 11), BIG_LAYOUT, hp as i32);
                continue;
            }
            fill(&mut image, (LEFT + 168, y - 14, 54, 29), GOLD);
            fill(&mut image, (LEFT + 170, y - 12, 52, 25), DARK);
            digits::SMALL.draw(&mut image, (LEFT, y - 6), HP_LAYOUT, hp as i32);
            if let Popup = shows {
                fill(&mut image, (0, y - 40, LEFT + 168, 80), PLATE);
                fill(&mut image, (LEFT - 60, y - 7, 90, 14), NAME);
                continue;
            }
            fill(&mut image, (0, y - 21, LEFT + 168, 43), PLATE);
            if let P(seed) | Badged(seed) = shows {
                name(&mut image, seed, y);
            }
            if let Badged(_) = shows {
                let (cx, cy) = (LEFT as f32 + BADGE_X, y as f32);
                for (px, py, p) in image.enumerate_pixels_mut() {
                    let r = (px as f32 - cx).hypot(py as f32 - cy);
                    if r <= RIM_R + 1.0 {
                        let rim = r >= RIM_R - 1.0;
                        *p = if rim { Rgba([100, 86, 55, 255]) } else { DARK };
                    }
                }
            }
        }
        image
    }

    /// The list's cut in a window `u` times 1440 pixels tall.
    fn cut(rows: &[(Shows, u32)], u: f32) -> Cut {
        let side = |n: f32| (n * u).round() as u32;
        let (frame_width, frame_height) = (side(3440.0), side(1440.0));
        let at = Region::Players.px(&Screen::new(frame_width, frame_height));
        let image = list(rows);
        let image = if u == 1.0 {
            image
        } else {
            resize(&image, at.w, at.h, FilterType::Triangle)
        };
        Cut {
            image,
            meta: CutMeta {
                region: Region::Players,
                t_ms: 1,
                frame_width,
                frame_height,
                hud_dx: 0.0,
                x: at.x,
                y: at.y,
            },
        }
    }

    fn read(p: &mut PlayersPipeline, rows: &[(Shows, u32)], u: f32) -> Vec<Player> {
        match p.read(&cut(rows, u)) {
            Reading::Players { players } => players.unwrap_or_default(),
            r => panic!("{r:?}"),
        }
    }

    fn ids(players: &[Player]) -> Vec<Option<u32>> {
        players.iter().map(|p| p.id).collect()
    }

    const ROWS: [(Shows, u32); 8] = [
        (P(1), 100),
        (P(2), 96),
        (You, 88),
        (P(3), 74),
        (P(4), 51),
        (P(5), 30),
        (P(6), 9),
        (P(7), 0),
    ];

    /// An engine that knows each player by how wide their name is, and counts its reads.
    #[derive(Default)]
    struct Knows(AtomicUsize);

    const NAMES: [&str; 7] = [
        "Moonpie",
        "Iron Lynx",
        "Sir Quack",
        "Boldone",
        "Vexing",
        "Tidepool",
        "Hazelnut",
    ];

    impl TextReader for Knows {
        fn read(&self, image: &RgbaImage) -> Result<Vec<OcrLine>, VisionError> {
            self.0.fetch_add(1, Ordering::Relaxed);
            // The picture is 24 tall and 4 wider than the name, in a margin of 24.
            let (w, h) = (image.width() as f32 - 48.0, image.height() as f32 - 48.0);
            let name_w = w / h * 24.0 - 4.0;
            let seed = ((name_w - 60.0) / 12.0).round() as usize;
            let word = OcrWord {
                text: NAMES[(seed - 1).min(6)].into(),
                x: 24.0,
                y: 24.0,
                w,
                h,
            };
            Ok(vec![OcrLine { words: vec![word] }])
        }
    }

    #[test]
    fn rows_and_their_hp_read_in_a_window_of_any_size() {
        for u in [0.75, 1.0, 1.5] {
            let got = read(&mut PlayersPipeline::new(Arc::new(NoOcr)), &ROWS, u);
            let rows: Vec<_> = got.iter().map(|p| (p.slot, p.hp, p.you)).collect();
            let want: Vec<_> = ROWS
                .iter()
                .enumerate()
                .map(|(slot, r)| (slot, Some(r.1), matches!(r.0, You)))
                .collect();
            assert_eq!(rows, want, "at {u}");
        }
    }

    #[test]
    fn the_local_row_alone_is_no_list() {
        let mut p = PlayersPipeline::new(Arc::new(NoOcr));
        assert!(read(&mut p, &[(You, 88)], 1.0).is_empty());
        assert!(read(&mut p, &[], 1.0).is_empty());
    }

    #[test]
    fn names_are_read_until_settled_and_follow_their_players() {
        let ocr = Arc::new(Knows::default());
        let mut p = PlayersPipeline::new(ocr.clone());
        let mut got = Vec::new();
        for _ in 0..4 {
            got = read(&mut p, &ROWS, 1.0);
        }
        let name = |p: &Player| p.name.clone().unwrap_or_default();
        let names: Vec<String> = got.iter().filter(|p| !p.you).map(name).collect();
        assert_eq!(names, NAMES);
        assert_eq!(got[2].name.as_deref(), Some(""));

        let reads = ocr.0.load(Ordering::Relaxed);
        let mut moved = ROWS;
        moved.swap(0, 7);
        moved[1].0 = Badged(2);
        moved[3].0 = Popup;
        let after = read(&mut p, &moved, 1.0);
        assert_eq!(after[0].name.as_deref(), Some("Hazelnut"));
        assert_eq!((after[0].id, after[7].id), (got[7].id, got[0].id));
        assert_eq!((after[1].id, after[3].id), (got[1].id, got[3].id));
        assert_eq!(
            ocr.0.load(Ordering::Relaxed),
            reads,
            "settled names aren't read"
        );
    }

    #[test]
    fn a_resized_window_keeps_the_players_and_a_new_match_does_not() {
        let mut p = PlayersPipeline::new(Arc::new(NoOcr));
        let mut before = Vec::new();
        for _ in 0..4 {
            before = ids(&read(&mut p, &ROWS, 1.0));
        }
        p.reset();
        assert_eq!(ids(&read(&mut p, &ROWS, 0.75)), before);
        p.reset();
        assert_eq!(ids(&read(&mut p, &ROWS, 1.5)), before);
        p.new_match();
        p.read(&cut(&ROWS, 1.0));
        assert_eq!(p.roster().entries().len(), 7);
        assert!(p.roster().get(0).is_some_and(|e| !e.names.settled()));
    }

    #[test]
    fn the_loading_screens_names_are_the_rows_from_the_first_read() {
        let card = |name: &str, you| LoadingCard {
            name: Some(name.into()),
            you,
        };
        let mut cards: Vec<LoadingCard> = NAMES.iter().map(|n| card(n, false)).collect();
        // What the engine makes of the list's smaller letters is a little off.
        cards[1] = card("lron Lynks", false);
        cards.push(card("Local", true));
        let state = GameState {
            loading: Some(Loading {
                since_ms: 5,
                seen_ms: 9,
                cards,
            }),
            ..GameState::default()
        };
        let mut p = PlayersPipeline::new(Arc::new(Knows::default()));
        p.see(&state);
        let got = read(&mut p, &ROWS, 1.0);
        assert_eq!(got[1].name.as_deref(), Some("lron Lynks"));
        assert_eq!(got[7].name.as_deref(), Some("Hazelnut"));
        // The next match's loading screen comes before anything else says the match is new.
        let mut next = state.clone();
        if let Some(l) = &mut next.loading {
            l.since_ms = 900;
        }
        p.see(&next);
        assert!(p.roster().entries().is_empty());
    }
}
