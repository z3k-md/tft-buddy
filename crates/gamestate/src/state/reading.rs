//! What the pipelines read off a cut ([`Reading`]). The collector saves readings as JSON, and the
//! locked cases hold them.

use buddy_match::{Stage, Xp};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use ts_rs::TS;

use super::{Augment, BoardRead, units_shown};
use crate::cut::Region;
use crate::matches::{MatchWatch, NewMatch};
use crate::pipelines::board::{Phase, RoundKind};

/// One field as read: the value made of it, if any, and the text recognized in its spot.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Field<T> {
    pub value: Option<T>,
    pub raw: String,
}

impl<T> Field<T> {
    pub fn new(raw: impl Into<String>, value: Option<T>) -> Self {
        Self {
            value,
            raw: raw.into(),
        }
    }
}

/// A value whose text isn't kept, or that isn't text.
impl<T> From<T> for Field<T> {
    fn from(value: T) -> Self {
        Self::new("", Some(value))
    }
}

/// What one pipeline read from one cut. A field is `None` when its spot showed nothing to read
/// (the element is off screen), and a [`Field`] without a value when the text made no sense.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "region", rename_all = "snake_case")]
pub enum Reading {
    Stage {
        stage: Option<Field<Stage>>,
    },
    Timer {
        timer: Option<Field<u32>>,
    },
    Level {
        level: Option<Field<u32>>,
    },
    Xp {
        xp: Option<Field<Xp>>,
    },
    Gold {
        gold: Option<Field<u32>>,
    },
    Streak {
        streak: Option<Field<u32>>,
    },
    Shop {
        /// Left to right; `None` while the shop isn't on screen.
        shop: Option<Vec<ShopSlot>>,
    },
    Players {
        /// Top to bottom; `None` while the list isn't on screen.
        players: Option<Vec<Player>>,
    },
    Loading {
        /// `None` when the cut shows no loading screen.
        loading: Option<Loading>,
    },
    Traits {
        /// `None` while no trait is on screen.
        traits: Option<TraitsRead>,
    },
    Augments {
        /// In the order they came; `None` while there are none, or something covers them.
        augments: Option<Vec<Augment>>,
    },
    TraitTip {
        /// Everyone in the tooltip, `None` for one who isn't known; `None` without a tooltip.
        portraits: Option<Vec<Option<String>>>,
    },
    UnitTip {
        /// The same.
        portraits: Option<Vec<Option<String>>>,
    },
    UnitPanel {
        /// `None` when its name couldn't be read.
        unit: Option<PanelUnit>,
    },
    Board {
        /// `None` unless the cut shows the player's planning board.
        board: Option<BoardRead>,
        /// What the board pipeline made of the cut, and why when it isn't the planning board.
        phase: Phase,
        /// The kind of round it was read in, as the stage lane last saw it.
        round: RoundKind,
    },
}

/// What was read of a cut, before the state has it ([`super::GameState::take`]).
pub(crate) struct Fresh {
    pub reading: Reading,
    /// When the cut was captured, Unix ms.
    pub t_ms: u64,
    /// How long it took to read, ms.
    pub ms: f32,
    /// The match that it showed to have begun.
    pub new_match: Option<NewMatch>,
}

impl Fresh {
    /// `watch` looks at every player list, for a new match.
    pub fn new(reading: Reading, t_ms: u64, ms: f32, watch: &mut MatchWatch) -> Self {
        let new_match = match &reading {
            Reading::Players { players } => watch.observe(players.as_deref(), t_ms),
            _ => None,
        };
        Self {
            reading,
            t_ms,
            ms,
            new_match,
        }
    }
}

impl Reading {
    pub fn region(&self) -> Region {
        match self {
            Reading::Stage { .. } => Region::Stage,
            Reading::Timer { .. } => Region::Timer,
            Reading::Level { .. } => Region::Level,
            Reading::Xp { .. } => Region::Xp,
            Reading::Gold { .. } => Region::Gold,
            Reading::Streak { .. } => Region::Streak,
            Reading::Shop { .. } => Region::Shop,
            Reading::Players { .. } => Region::Players,
            Reading::Loading { .. } => Region::Loading,
            Reading::Board { .. } => Region::Board,
            Reading::Traits { .. } => Region::Traits,
            Reading::Augments { .. } => Region::Augments,
            Reading::TraitTip { .. } => Region::TraitTip,
            Reading::UnitTip { .. } => Region::UnitTip,
            Reading::UnitPanel { .. } => Region::UnitPanel,
        }
    }

    /// Whether a value was read off the match's HUD. A board says nothing here: it's found by its
    /// units' health bars, which other scenery can pass for.
    pub fn shows_match(&self) -> bool {
        fn read<T>(f: &Option<Field<T>>) -> bool {
            f.as_ref().is_some_and(|f| f.value.is_some())
        }
        match self {
            Reading::Stage { stage } => read(stage),
            Reading::Timer { timer } => read(timer),
            Reading::Level { level } => read(level),
            Reading::Xp { xp } => read(xp),
            Reading::Gold { gold } => read(gold),
            Reading::Streak { streak } => read(streak),
            Reading::Shop { shop } => shop.is_some(),
            Reading::Players { players } => players.is_some(),
            Reading::Loading { .. }
            | Reading::Board { .. }
            | Reading::Traits { .. }
            | Reading::Augments { .. }
            | Reading::TraitTip { .. }
            | Reading::UnitTip { .. }
            | Reading::UnitPanel { .. } => false,
        }
    }

    /// The values read, without the raw text: what a case expects, and what tells one
    /// reading from the next.
    pub fn values(&self) -> Value {
        match self {
            Reading::Stage { stage } => json!({ "stage": value(stage) }),
            Reading::Timer { timer } => json!({ "timer": value(timer) }),
            Reading::Level { level } => json!({ "level": value(level) }),
            Reading::Xp { xp } => json!({ "xp": value(xp) }),
            Reading::Gold { gold } => json!({ "gold": value(gold) }),
            Reading::Streak { streak } => json!({ "streak": value(streak) }),
            Reading::Shop { shop } => json!({ "shop": shop }),
            Reading::Players { players } => {
                json!({ "players": players.as_deref().map(player_values) })
            }
            Reading::Loading { loading } => {
                json!({ "cards": loading.as_ref().map(|l| &l.cards) })
            }
            Reading::Board { board, .. } => json!({ "units": board.as_ref().map(board_values) }),
            Reading::Traits { traits } => json!({
                "traits": traits.as_ref().map(|t| &t.rows),
                "more": traits.as_ref().and_then(|t| t.more),
            }),
            Reading::Augments { augments } => json!({
                "augments": augments
                    .as_ref()
                    .map(|a| a.iter().map(|a| &a.name).collect::<Vec<_>>()),
            }),
            Reading::TraitTip { portraits } | Reading::UnitTip { portraits } => {
                json!({ "portraits": portraits })
            }
            Reading::UnitPanel { unit } => json!({ "unit": unit }),
        }
    }
}

/// A field's value alone, or null.
fn value<T: Serialize>(f: &Option<Field<T>>) -> Value {
    json!(f.as_ref().and_then(|f| f.value.as_ref()))
}

/// A player list as its rows show it: without who each player is taken for, which no
/// one cut says.
fn player_values(players: &[Player]) -> Value {
    players
        .iter()
        .map(|p| json!({ "slot": p.slot, "name": p.name, "hp": p.hp, "you": p.you }))
        .collect()
}

fn board_values(b: &BoardRead) -> Value {
    units_shown(b)
        .into_iter()
        .map(|(place, star, unit_id)| json!({ "place": place, "star": star, "unit_id": unit_id }))
        .collect()
}

/// One row of the player list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Player {
    /// The row, 0 at the top: the list is ordered by HP, so this is the player's place.
    pub slot: usize,
    /// Empty for the local player, whose row shows no name; `None` when the name is covered or
    /// couldn't be read.
    pub name: Option<String>,
    pub hp: Option<u32>,
    /// The local player's row.
    pub you: bool,
    /// Which of the other players this is ([`crate::players`]): theirs for the whole match,
    /// whatever their place and whether or not their name reads. `None` for the local player,
    /// and for a row whose name is covered.
    pub id: Option<u32>,
}

impl Player {
    /// The local player's row, its name as saved lists have it.
    pub(crate) fn local(slot: usize, hp: Option<u32>) -> Self {
        Self {
            slot,
            name: Some(String::new()),
            hp,
            you: true,
            id: None,
        }
    }
}

/// The loading screen before a match: a card for each player.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Loading {
    /// When this loading screen was first and last seen, Unix ms.
    pub since_ms: u64,
    pub seen_ms: u64,
    /// Its cards, the top row left to right, then the bottom one.
    pub cards: Vec<LoadingCard>,
}

/// One player on the loading screen.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct LoadingCard {
    /// `None` when it couldn't be read (another script).
    pub name: Option<String>,
    /// The local player's card, its name in gold.
    pub you: bool,
}

impl Loading {
    /// The names of every player but the local one.
    pub fn others(&self) -> Vec<Option<String>> {
        let others = self.cards.iter().filter(|c| !c.you);
        others.map(|c| c.name.clone()).collect()
    }
}

/// One shop slot: the champion's name as read, or `None` for an empty (bought) slot.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct ShopSlot {
    pub name: Option<String>,
    /// A card is there though its name didn't read: not a bought slot. Not a value to label.
    #[serde(skip)]
    pub unread: bool,
    /// The slot looks different from the frame before: still turning over. Not a value either.
    #[serde(skip)]
    pub changed: bool,
}

/// The trait list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct TraitsRead {
    /// Top to bottom.
    pub rows: Vec<TraitRow>,
    /// How many traits there are besides, when the list is full; `None` when that couldn't be read.
    pub more: Option<u8>,
}

impl TraitsRead {
    /// Every row was read, and how many there are besides.
    pub fn whole(&self) -> bool {
        self.more.is_some() && self.rows.iter().all(|r| r.name.is_some())
    }
}

/// A row of the trait list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct TraitRow {
    /// The trait's name, as the set pack spells it; `None` when the row couldn't be read.
    pub name: Option<String>,
    /// How many different champions with it are on the board, emblems counted; K/DA counts their
    /// stars. 0 when the row couldn't be read.
    pub count: u8,
    /// It has reached its first tier; `false` when the row couldn't be read.
    pub active: bool,
}

impl TraitRow {
    /// One with something over it, or that couldn't be read.
    pub fn hidden() -> Self {
        TraitRow {
            name: None,
            count: 0,
            active: false,
        }
    }
}

/// The unit whose panel is open.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PanelUnit {
    pub unit_id: String,
    /// Whether its traits have Collab among them; `None` when they can't tell.
    pub collab: Option<bool>,
}

#[cfg(test)]
mod tests {
    use buddy_match::Spot;

    use super::*;
    use crate::pipelines::board::NotPlanning;
    use crate::testing::unit;

    #[test]
    fn values_leave_out_the_raw_text() {
        let gold = |raw, value| {
            let gold = Some(Field::new(raw, value));
            Reading::Gold { gold }.values()
        };
        assert_eq!(gold("P 15", Some(15)), json!({ "gold": 15 }));
        assert_eq!(gold("??", None), json!({ "gold": null }));
    }

    #[test]
    fn board_values_leave_out_pixels_and_order() {
        let board = |stars: [u8; 2], x| {
            let mut units = stars.map(|star| unit(Spot::Hex { row: 0, column: 0 }, star));
            units[0].bar.x = x;
            let board = BoardRead {
                units: units.into(),
                ..BoardRead::default()
            };
            Reading::Board {
                board: Some(board),
                phase: Phase::Planning,
                round: RoundKind::Unknown,
            }
        };
        let values = json!({ "units": [
            { "place": "board", "star": 1, "unit_id": null },
            { "place": "board", "star": 2, "unit_id": null },
        ] });
        assert_eq!(board([1, 2], 0).values(), values);
        assert_eq!(board([2, 1], 99).values(), values);
        let none = Reading::Board {
            board: None,
            phase: Phase::Not(NotPlanning::Dark),
            round: RoundKind::Unknown,
        };
        assert_eq!(none.values(), json!({ "units": null }));
    }

    #[test]
    fn who_a_player_is_taken_for_is_not_a_value_to_label() {
        let player = Player {
            slot: 3,
            name: Some("Moonpie".into()),
            hp: Some(40),
            you: false,
            id: Some(5),
        };
        let players = Some(vec![player]);
        assert_eq!(
            Reading::Players { players }.values(),
            json!({ "players": [{ "slot": 3, "name": "Moonpie", "hp": 40, "you": false }] })
        );
    }

    /// The dataset and the locked cases are full of them.
    #[test]
    fn a_saved_reading_is_read_as_it_was() {
        let mut saved = json!({
            "region": "board",
            "board": {
                "t_ms": 7, "enemies": false, "covered": false, "dragging": true, "in_hand": 0,
                "units": [{
                    "place": "board", "spot": "B4", "star": 2, "unit_id": "DA_Jinx19",
                    "bar": { "x": 1, "y": 2, "w": 3, "h": 4 },
                    "body": { "x": 5, "y": 6, "w": 7, "h": 8 },
                }],
                "instruments": [{ "spot": "A1", "band": 2 }],
            },
            "phase": { "not": "pvp_fight" },
            "round": "pvp",
        });
        let reading: Reading = serde_json::from_value(saved.clone()).expect("a reading");
        // Older ones don't say how large a unit was.
        saved["board"]["units"][0]["size"] = json!(100);
        assert_eq!(json!(reading), saved);
        let Reading::Board { board: Some(b), .. } = reading else {
            panic!("{reading:?}");
        };
        assert_eq!(b.units[0].spot, Spot::Hex { row: 1, column: 3 });
    }
}
