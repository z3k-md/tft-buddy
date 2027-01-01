//! What was read at each moment of a recording, and how it's saved: a line of JSON, with the units'
//! pictures in a file beside.

use std::io::{BufRead, Write};

use image::RgbImage;
use serde::{Deserialize, Serialize};

use crate::cut::{Cut, Region};
use crate::engine::Fresh;
use crate::matches::NewMatch;
use crate::sight::{self, Glances, PORTRAIT};
use crate::state::{BoardRead, BoardUnit, GameState, Reading, ShopSlot};

/// What one frame of a recording showed.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Moment {
    /// When it was captured, Unix ms.
    pub t_ms: u64,
    pub file: String,
    /// The regions the gate let nothing through of.
    pub closed: Vec<Region>,
    pub reads: Vec<Read>,
}

/// What one region showed.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Read {
    pub reading: Reading,
    /// The match that this read showed to have begun.
    pub new_match: Option<NewMatch>,
    /// How long it took to read, ms.
    #[serde(skip)]
    pub ms: f32,
    /// A board's units as they looked ([`sight::portrait`]), in its order; `None` for one that
    /// wasn't looked at.
    #[serde(skip)]
    pub portraits: Vec<Option<RgbImage>>,
    /// What a saved reading leaves out: whether each unit was looked at, and of each of the shop's
    /// cards.
    looked: Vec<bool>,
    cards: Vec<Card>,
}

/// A card of the shop, saved as a pair.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(from = "(bool, bool)", into = "(bool, bool)")]
struct Card {
    unread: bool,
    changed: bool,
}

impl From<(bool, bool)> for Card {
    fn from((unread, changed): (bool, bool)) -> Self {
        Self { unread, changed }
    }
}

impl From<Card> for (bool, bool) {
    fn from(card: Card) -> Self {
        (card.unread, card.changed)
    }
}

impl Moment {
    /// Has `state` take it in, each reading as `how` gives it, or not at all.
    pub fn show(&self, state: &mut GameState, how: impl Fn(&Reading) -> Option<Reading>) {
        for region in &self.closed {
            state.out_of_sight(*region);
        }
        for read in &self.reads {
            read.show(state, self.t_ms, &how);
        }
    }

    /// The player's board, if it showed one.
    pub fn board(&self) -> Option<(&BoardRead, &Read)> {
        self.reads.iter().find_map(|read| match &read.reading {
            Reading::Board { board, .. } => Some((board.as_ref()?, read)),
            _ => None,
        })
    }

    /// Writes it as a line of `lines`, and its pictures to `pictures`.
    pub fn save(&self, lines: &mut impl Write, pictures: &mut impl Write) -> Result<(), String> {
        let line = serde_json::to_string(self).map_err(|e| e.to_string())?;
        writeln!(lines, "{line}").map_err(|e| e.to_string())?;
        for picture in self.reads.iter().flat_map(|r| r.portraits.iter().flatten()) {
            pictures.write_all(picture).map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    /// Every moment saved to `lines` and `pictures`, one after the other. Its units are looked at
    /// again, by the network in use now.
    pub fn saved<L: BufRead, P: std::io::Read>(
        lines: L,
        mut pictures: P,
    ) -> impl Iterator<Item = Result<Moment, String>> {
        let mut glances = Glances::default();
        lines.lines().map(move |line| {
            let line = line.map_err(|e| e.to_string())?;
            let mut moment: Moment = serde_json::from_str(&line).map_err(|e| e.to_string())?;
            for read in &mut moment.reads {
                read.restore(&mut pictures, moment.t_ms, &mut glances)?;
            }
            Ok(moment)
        })
    }
}

impl Read {
    pub(super) fn new(fresh: Fresh, cut: &Cut) -> Self {
        let mut read = Read {
            reading: fresh.reading,
            new_match: fresh.new_match,
            ms: fresh.ms,
            portraits: Vec::new(),
            looked: Vec::new(),
            cards: Vec::new(),
        };
        match &read.reading {
            Reading::Board { board: Some(b), .. } => {
                let looked = |u: &BoardUnit| u.look.is_some();
                let portrait = |u| looked(u).then(|| sight::portrait(cut, u.bar));
                read.portraits = b.units.iter().map(portrait).collect();
                read.looked = b.units.iter().map(looked).collect();
            }
            Reading::Shop { shop: Some(slots) } => {
                let card = |s: &ShopSlot| Card {
                    unread: s.unread,
                    changed: s.changed,
                };
                read.cards = slots.iter().map(card).collect();
            }
            _ => {}
        }
        read
    }

    /// Puts back what a saved reading leaves out.
    fn restore(
        &mut self,
        pictures: &mut impl std::io::Read,
        t_ms: u64,
        glances: &mut Glances,
    ) -> Result<(), String> {
        match &mut self.reading {
            Reading::Board { board: Some(b), .. } => {
                for (unit, looked) in b.units.iter_mut().zip(&self.looked) {
                    let portrait = looked.then(|| next_portrait(pictures)).transpose()?;
                    let look = |p| glances.look_at(p, unit.bar, t_ms);
                    unit.look = portrait.as_ref().map(look);
                    let champion = unit.look.as_ref().and_then(|l| l.champion());
                    unit.unit_id = champion.map(str::to_owned);
                    self.portraits.push(portrait);
                }
                glances.end_board();
            }
            Reading::Shop { shop: Some(slots) } => {
                for (slot, card) in slots.iter_mut().zip(&self.cards) {
                    (slot.unread, slot.changed) = (card.unread, card.changed);
                }
            }
            _ => {}
        }
        Ok(())
    }

    pub(super) fn show(
        &self,
        state: &mut GameState,
        t_ms: u64,
        how: impl Fn(&Reading) -> Option<Reading>,
    ) {
        if let Some(m) = self.new_match {
            state.new_match(m);
        }
        let region = self.reading.region().name();
        let lane = state.lanes.entry(region).or_default();
        (lane.t_ms, lane.seen_ms) = (t_ms, t_ms);
        if let Some(reading) = how(&self.reading) {
            state.apply(reading, t_ms);
        }
    }
}

fn next_portrait(pictures: &mut impl std::io::Read) -> Result<RgbImage, String> {
    let mut portrait = RgbImage::new(PORTRAIT, PORTRAIT);
    let bytes: &mut [u8] = &mut portrait;
    pictures.read_exact(bytes).map_err(|e| e.to_string())?;
    Ok(portrait)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::Px;
    use crate::pipelines::board::{Phase, RoundKind};
    use crate::sight::Sight;
    use crate::state::Spot;

    #[test]
    fn a_saved_moment_comes_back_as_it_was_read() {
        let portrait = RgbImage::from_fn(PORTRAIT, PORTRAIT, |x, y| {
            image::Rgb([(x * 2) as u8, (y * 2) as u8, (x + y) as u8])
        });
        let unit = |spot: Spot, looked: bool| {
            let look = looked.then(|| Sight::shared().look_at(&portrait));
            BoardUnit {
                place: spot.place(),
                spot,
                star: Some(2),
                unit_id: look.as_ref().and_then(|l| l.champion()).map(str::to_owned),
                look,
                bar: Px::default(),
                body: Px::default(),
            }
        };
        let hidden = unit(Spot::Hex { row: 1, column: 6 }, false);
        let board = Reading::Board {
            board: Some(BoardRead {
                t_ms: 5,
                enemies: false,
                covered: false,
                dragging: false,
                in_hand: None,
                units: vec![hidden, unit(Spot::Bench(3), true)],
                instruments: None,
            }),
            phase: Phase::Planning,
            round: RoundKind::Unknown,
        };
        let shop = Reading::Shop {
            shop: Some(vec![ShopSlot {
                name: None,
                unread: true,
                changed: true,
            }]),
        };
        let read = |reading: &Reading| Read {
            reading: reading.clone(),
            new_match: None,
            ms: 0.0,
            portraits: Vec::new(),
            looked: Vec::new(),
            cards: Vec::new(),
        };
        let moment = Moment {
            t_ms: 5,
            file: "5.png".into(),
            closed: vec![Region::Level],
            reads: vec![
                Read {
                    cards: vec![(true, true).into()],
                    ..read(&shop)
                },
                Read {
                    portraits: vec![None, Some(portrait.clone())],
                    looked: vec![false, true],
                    ..read(&board)
                },
            ],
        };
        let (mut lines, mut pictures) = (Vec::new(), Vec::new());
        moment.save(&mut lines, &mut pictures).unwrap();
        moment.save(&mut lines, &mut pictures).unwrap();
        let back: Vec<Moment> = Moment::saved(&lines[..], &pictures[..])
            .collect::<Result<_, _>>()
            .unwrap();
        assert_eq!(back.len(), 2);
        let saved = String::from_utf8(lines).unwrap();
        assert!(saved.contains(r#""cards":[[true,true]]"#), "{saved}");
        for back in &back {
            assert_eq!(back.closed, moment.closed);
            assert_eq!(back.reads[0].reading, shop);
            assert_eq!(back.reads[1].reading, board);
            assert_eq!(back.reads[1].portraits, moment.reads[1].portraits);
        }
    }
}
