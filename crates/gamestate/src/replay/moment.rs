//! What was read at each moment of a recording, and how it's saved: a line of JSON, with the units'
//! pictures in a file beside.

use std::io::{BufRead, Write};

use image::RgbImage;
use serde::{Deserialize, Serialize};

use crate::cut::{Cut, Region};
use crate::matches::NewMatch;
use crate::sight::{self, Glances, PORTRAIT};
use crate::state::{BoardRead, BoardUnit, Fresh, GameState, Reading};

/// What one frame of a recording showed.
#[derive(Debug, Clone)]
pub struct Moment {
    /// When it was captured, Unix ms.
    pub t_ms: u64,
    pub file: String,
    /// The regions the gate let nothing through of.
    pub closed: Vec<Region>,
    pub reads: Vec<Read>,
}

/// What one region showed.
#[derive(Debug, Clone)]
pub struct Read {
    pub reading: Reading,
    /// The match that this read showed to have begun.
    pub new_match: Option<NewMatch>,
    /// How long it took to read, ms. It isn't saved.
    pub ms: f32,
    /// A board's units as they looked ([`sight::portrait`]), in its order; `None` for one that
    /// wasn't looked at.
    pub portraits: Vec<Option<RgbImage>>,
}

/// A [`Moment`] as its line has it.
#[derive(Serialize, Deserialize)]
struct SavedMoment {
    t_ms: u64,
    file: String,
    closed: Vec<Region>,
    reads: Vec<SavedRead>,
}

/// A [`Read`] as its moment's line has it, with what a saved [`Reading`] leaves out.
#[derive(Serialize, Deserialize)]
struct SavedRead {
    reading: Reading,
    new_match: Option<NewMatch>,
    /// Whether each of a board's units was looked at: its picture is the next in the file beside.
    looked: Vec<bool>,
    /// Whether each of a shop's cards is unread, and whether it's changed.
    cards: Vec<(bool, bool)>,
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
        let saved = SavedMoment {
            t_ms: self.t_ms,
            file: self.file.clone(),
            closed: self.closed.clone(),
            reads: self.reads.iter().map(SavedRead::of).collect(),
        };
        let line = serde_json::to_string(&saved).map_err(|e| e.to_string())?;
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
            let saved: SavedMoment = serde_json::from_str(&line).map_err(|e| e.to_string())?;
            let reads = saved.reads.into_iter();
            let restored = reads.map(|read| read.restore(&mut pictures, saved.t_ms, &mut glances));
            Ok(Moment {
                t_ms: saved.t_ms,
                file: saved.file,
                closed: saved.closed,
                reads: restored.collect::<Result<_, String>>()?,
            })
        })
    }
}

impl Read {
    pub(super) fn new(fresh: &Fresh, cut: &Cut) -> Self {
        let portrait = |u: &BoardUnit| {
            let looked = u.look.is_some();
            looked.then(|| sight::portrait(cut, u.bar, u.size))
        };
        let portraits = match &fresh.reading {
            Reading::Board { board: Some(b), .. } => b.units.iter().map(portrait).collect(),
            _ => Vec::new(),
        };
        Read {
            reading: fresh.reading.clone(),
            new_match: fresh.new_match,
            ms: fresh.ms,
            portraits,
        }
    }

    fn show(&self, state: &mut GameState, t_ms: u64, how: impl Fn(&Reading) -> Option<Reading>) {
        if let Some(reading) = how(&self.reading) {
            state.take(Fresh {
                reading,
                t_ms,
                ms: self.ms,
                new_match: self.new_match,
            });
        } else if let Some(m) = self.new_match {
            state.new_match(m);
        }
    }
}

impl SavedRead {
    fn of(read: &Read) -> Self {
        let cards = match &read.reading {
            Reading::Shop { shop: Some(slots) } => {
                slots.iter().map(|s| (s.unread, s.changed)).collect()
            }
            _ => Vec::new(),
        };
        Self {
            reading: read.reading.clone(),
            new_match: read.new_match,
            looked: read.portraits.iter().map(Option::is_some).collect(),
            cards,
        }
    }

    fn restore(
        self,
        pictures: &mut impl std::io::Read,
        t_ms: u64,
        glances: &mut Glances,
    ) -> Result<Read, String> {
        let mut read = Read {
            reading: self.reading,
            new_match: self.new_match,
            ms: 0.0,
            portraits: Vec::new(),
        };
        match &mut read.reading {
            Reading::Board { board: Some(b), .. } => {
                for (unit, looked) in b.units.iter_mut().zip(self.looked) {
                    let portrait = looked.then(|| next_portrait(pictures)).transpose()?;
                    let look = |p| glances.look_at(p, unit.bar, t_ms);
                    unit.look = portrait.as_ref().map(look);
                    let champion = unit.look.as_ref().and_then(|l| l.champion());
                    unit.unit_id = champion.map(str::to_owned);
                    read.portraits.push(portrait);
                }
                glances.end_board();
            }
            Reading::Shop { shop: Some(slots) } => {
                for (slot, card) in slots.iter_mut().zip(self.cards) {
                    (slot.unread, slot.changed) = card;
                }
            }
            _ => {}
        }
        Ok(read)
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
    use crate::state::{ShopSlot, Spot};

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
                size: 180,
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
        let read = |reading: &Reading, portraits| Read {
            reading: reading.clone(),
            new_match: None,
            ms: 0.0,
            portraits,
        };
        let moment = Moment {
            t_ms: 5,
            file: "5.png".into(),
            closed: vec![Region::Level],
            reads: vec![
                read(&shop, Vec::new()),
                read(&board, vec![None, Some(portrait.clone())]),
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
        assert!(saved.contains(r#""looked":[],"cards":[[true,true]]"#));
        assert!(saved.contains(r#""looked":[false,true],"cards":[]"#));
        for back in &back {
            assert_eq!(back.closed, moment.closed);
            assert_eq!(back.reads[0].reading, shop);
            assert_eq!(back.reads[1].reading, board);
            assert_eq!(back.reads[1].portraits, moment.reads[1].portraits);
        }
    }
}
