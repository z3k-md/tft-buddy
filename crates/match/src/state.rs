//! What is known of a match ([`MatchState`]).

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// The last a source knew of something, and when that was. The value stands while its source
/// can't see it (the screen reader's board through a fight), and [`Latest::since`] tells one that is
/// current from one that isn't.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
pub struct Latest<T> {
    pub value: T,
    /// When the source last saw that it was so, Unix ms. It moves on while the value stays the
    /// same and in sight.
    pub as_of_ms: u64,
}

impl<T> Latest<T> {
    /// The value, if it was still so at `t_ms` or later.
    pub fn since(&self, t_ms: u64) -> Option<&T> {
        (self.as_of_ms >= t_ms).then_some(&self.value)
    }
}

/// What is known of the match being played. A field is `None` until its source has known it this
/// match, and stays so when the source has no way to know it: a feature does without.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MatchState {
    /// Another number means that everything known before it is over: a new match began, or the
    /// source lost the game and started again.
    pub id: u64,
    pub stage: Option<Latest<Stage>>,
    /// Seconds left in the current phase.
    pub timer: Option<Latest<u32>>,
    pub level: Option<Latest<u32>>,
    pub xp: Option<Latest<Xp>>,
    pub gold: Option<Latest<u32>>,
    /// Wins or losses in a row, whichever it is.
    pub streak: Option<Latest<u32>>,
    /// Left to right.
    pub shop: Option<Latest<Vec<ShopSlot>>>,
    /// The player's own units, on the board and the bench.
    pub units: Option<Latest<Vec<Unit>>>,
    /// The player's own traits.
    pub traits: Option<Latest<Vec<TraitCount>>>,
    /// The player's own, in the order they came.
    pub augments: Option<Latest<Vec<Augment>>>,
    /// Everyone in the match, the player too, from first place down. A place nothing is known of
    /// is left out.
    pub players: Vec<Latest<Player>>,
    /// Who has Collab, the trait each game gives to other champions: what the game has told of it
    /// so far, each sign once.
    pub collab: Vec<Latest<CollabSign>>,
}

/// The stage and round, "2-1".
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, TS)]
pub struct Stage {
    pub stage: u8,
    pub round: u8,
}

impl Stage {
    /// The last round of every stage but the first, whose length differs from set to set.
    pub const LAST_ROUND: u8 = 7;

    /// The round after this one. Stage 1 may be over sooner than this says.
    pub fn next(self) -> Self {
        let (stage, round) = match self.round {
            Self::LAST_ROUND.. => (self.stage + 1, 1),
            round => (self.stage, round + 1),
        };
        Self { stage, round }
    }
}

impl fmt::Display for Stage {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{}-{}", self.stage, self.round)
    }
}

/// XP toward the next level, "2/6".
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Xp {
    pub current: u32,
    pub needed: u32,
}

/// Slots in the shop.
pub const SHOP_SLOTS: usize = 5;

/// One slot of the shop.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ShopSlot {
    /// Bought.
    Empty,
    /// A card, by the units it could be: one, both Akalis, or none when it isn't known.
    Card { unit_ids: Vec<String> },
}

impl ShopSlot {
    /// The units its card could be, once its name is known.
    pub fn named(&self) -> Option<&[String]> {
        match self {
            ShopSlot::Card { unit_ids } if !unit_ids.is_empty() => Some(unit_ids),
            _ => None,
        }
    }
}

/// One of the player's units: a champion, what a trait summoned, or a dummy an augment gave.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unit {
    /// `None` while it isn't known who it is.
    pub unit_id: Option<String>,
    /// 1 to 3; `None` while it isn't known.
    pub star: Option<u8>,
    pub spot: Spot,
}

/// Where one of the player's units stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Place {
    /// Fielded, on one of the board's hexes.
    Board,
    /// Waiting on the bench.
    Bench,
}

/// Exactly where one of the player's units stands. Written as the game's guides do: "A1" to "D7"
/// for a hex, the row nearest the middle of the board first and each from the left; "bench1" to
/// "bench9" for a bench slot, from the left.
///
/// One the player drags is on the spot it was picked up from until it's let go.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Spot {
    /// Both from 0.
    Hex { row: u8, column: u8 },
    /// From 0.
    Bench(u8),
}

impl Spot {
    const ROWS: u8 = 4;
    const COLUMNS: u8 = 7;
    const BENCH: u8 = 9;

    /// Whether the board or the bench has it.
    pub fn exists(self) -> bool {
        match self {
            Spot::Hex { row, column } => row < Self::ROWS && column < Self::COLUMNS,
            Spot::Bench(slot) => slot < Self::BENCH,
        }
    }

    pub fn place(self) -> Place {
        match self {
            Spot::Hex { .. } => Place::Board,
            Spot::Bench(_) => Place::Bench,
        }
    }
}

impl fmt::Display for Spot {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Spot::Hex { row, column } => write!(f, "{}{}", char::from(b'A' + row), column + 1),
            Spot::Bench(slot) => write!(f, "bench{}", slot + 1),
        }
    }
}

impl Serialize for Spot {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.collect_str(self)
    }
}

impl FromStr for Spot {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, String> {
        let bench = |slot: &str| Some(Spot::Bench(slot.parse::<u8>().ok()?.checked_sub(1)?));
        let hex = || match *s.as_bytes() {
            [row, column] => Some(Spot::Hex {
                row: row.checked_sub(b'A')?,
                column: column.checked_sub(b'1')?,
            }),
            _ => None,
        };
        s.strip_prefix("bench")
            .map_or_else(hex, bench)
            .filter(|spot| spot.exists())
            .ok_or_else(|| format!("no spot \"{s}\""))
    }
}

impl<'de> Deserialize<'de> for Spot {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let s = String::deserialize(d)?;
        s.parse().map_err(serde::de::Error::custom)
    }
}

/// One of the player's traits.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TraitCount {
    pub trait_id: String,
    /// How many different champions with it are on the board, emblems counted; K/DA counts their
    /// stars.
    pub count: u8,
    /// It has reached its first tier.
    pub active: bool,
}

/// One of the player's augments.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Augment {
    /// The augments it could be: one, several that look the same, or none when it isn't known.
    pub ids: Vec<String>,
    /// The round it was picked in; `None` when it isn't known.
    pub since: Option<Stage>,
}

/// Something the game told of Collab.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CollabSign {
    /// Everyone it was given to this game, by unit id, in any order. Those who have it every game
    /// may be among them.
    Everyone(Vec<String>),
    /// Whether one champion has it.
    Unit { unit_id: String, has: bool },
}

/// Someone in the match.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Player {
    /// From 1.
    pub place: u8,
    pub you: bool,
    /// Which of the others this is, the same all match whatever their place; `None` for the player,
    /// and while it can't be told.
    pub id: Option<u32>,
    /// `None` for the player, and while it isn't known.
    pub name: Option<String>,
    pub hp: Option<u32>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_value_is_current_from_when_it_was_last_seen_so() {
        let gold = Latest {
            value: 30,
            as_of_ms: 1_000,
        };
        assert_eq!(gold.since(900), Some(&30));
        assert_eq!(gold.since(1_000), Some(&30));
        assert_eq!(gold.since(1_001), None);
    }

    #[test]
    fn rounds_and_spots_are_written_as_the_game_does() {
        assert_eq!(Stage { stage: 4, round: 2 }.to_string(), "4-2");
        assert_eq!(Spot::Hex { row: 3, column: 6 }.to_string(), "D7");
        assert_eq!(Spot::Bench(0).to_string(), "bench1");
        for spot in ["A1", "D7", "bench1", "bench9"] {
            assert_eq!(spot.parse::<Spot>().unwrap().to_string(), spot);
        }
        for not in ["", "E1", "A8", "A", "bench0", "bench10", "bench"] {
            assert!(not.parse::<Spot>().is_err(), "{not}");
        }
    }
}
