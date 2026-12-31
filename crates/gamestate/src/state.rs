//! What the pipelines read ([`Reading`]), and the game state made of it ([`GameState`]).

use std::collections::BTreeMap;
use std::time::Instant;

// What every source of match state has in common with this one.
use buddy_match::Stars;
pub use buddy_match::{Place, Spot, Stage, Xp};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::augments::{self, Pack, Tier};
use crate::cut::Region;
use crate::gate::Scene;
use crate::known::{Known, Sight};
use crate::layout::Px;
use crate::matches::{Cause, Epoch, NewMatch};
use crate::odds::{self, Odds};
use crate::pipelines::board::instruments::{Instrument, Instruments};
use crate::pipelines::board::{Phase, RoundKind};
use crate::players::standings::{self, Standings};
use crate::rules;
use crate::set;
use crate::sight::Look;
use crate::units::{Beside, Followed, Units};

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

/// The round as the stage lane last saw it, and when: what tells a PvE round's monsters from
/// another player's units on the board.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoundSeen {
    /// The round read, or `None` when the lane read none: the round bar can be covered or
    /// garbled, or not yet shown at a match's opening.
    pub stage: Option<Stage>,
    /// The capture time of the newest stage cut the lane took, read or skipped as unchanged,
    /// Unix ms.
    pub t_ms: u64,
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

/// One of the player's units, found by its health bar.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct BoardUnit {
    pub place: Place,
    #[ts(type = "string")]
    pub spot: Spot,
    /// 1 to 3, or `None` when the bar's emblem couldn't be read.
    pub star: Option<u8>,
    /// Which champion it is, by its set pack id; `None` when that isn't sure. In a [`Reading`]
    /// it's what the one picture says, in the [`GameState`] what the match so far does
    /// ([`crate::units`]).
    pub unit_id: Option<String>,
    /// What its picture says; `None` when no one looked.
    #[serde(skip)]
    pub look: Option<Look>,
    /// The health bar, emblem to frame end, in frame pixels.
    pub bar: Px,
    /// Where its model is drawn, around and below the bar, in frame pixels: what identifies it.
    pub body: Px,
}

/// The player's units on a planning board.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct BoardRead {
    /// The capture time of the frame it was read from, Unix ms.
    pub t_ms: u64,
    /// Another player's units (red bars) are in sight: a PvE round's monsters, or a fight's first
    /// moments.
    pub enemies: bool,
    /// A panel (a tooltip) lies over part of it: units under it aren't among these. Live, the gate
    /// keeps such a board from being read; only the tools that read cuts by themselves see one.
    pub covered: bool,
    /// The player has a unit in the hand: the hexes are outlined.
    #[serde(default)]
    pub dragging: bool,
    /// Its place among `units`, where that's known.
    #[serde(default)]
    pub in_hand: Option<usize>,
    /// Board first, then bench; each top to bottom, left to right.
    pub units: Vec<BoardUnit>,
    /// The instruments on it, which have no bar; `None` when they couldn't be told.
    #[serde(default)]
    pub instruments: Option<Vec<Instrument>>,
}

impl BoardRead {
    /// How many units there are of each star level, or `None` when one's stars couldn't be read.
    pub fn stars(&self) -> Option<Stars> {
        Stars::count(self.units.iter().map(|u| u.star))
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

/// One of the player's augments.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Augment {
    /// Riot's id. More than one when several augments share the icon and the round it came in
    /// doesn't say which it is; none for an icon that isn't known.
    pub ids: Vec<String>,
    /// Of several, the first's: the plain version's, mostly.
    pub name: Option<String>,
    pub tier: Option<Tier>,
    /// The round it first showed in; `None` when it was there before the reader was.
    pub since: Option<Stage>,
    /// Its icon's place in the [`Pack`].
    #[serde(skip)]
    pub icon: Option<usize>,
}

impl Augment {
    /// One whose icon isn't known, or has something over it.
    pub fn unknown() -> Self {
        Self {
            ids: Vec::new(),
            name: None,
            tier: None,
            since: None,
            icon: None,
        }
    }

    /// The one with the pack's icon `icon`, first seen in the round `since`.
    pub fn of(icon: usize, since: Option<Stage>) -> Self {
        let picks = augments::PICKS.into_iter();
        let pick = since.and_then(|since| picks.rev().find(|&p| p <= since));
        let fits = Pack::bundled().icons[icon].at(pick);
        Self {
            ids: fits.iter().map(|a| a.id.clone()).collect(),
            name: fits.first().map(|a| a.name.clone()),
            tier: fits.first().map(|a| a.tier),
            since,
            icon: Some(icon),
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

/// Who has Collab, as the game's own panels have shown it this match, each with when, Unix ms.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, TS)]
pub struct CollabSeen {
    /// Everyone with it, off its tooltip.
    pub everyone: Option<(Vec<String>, u64)>,
    /// Whether a unit has it, off the unit's panel.
    pub units: BTreeMap<String, (bool, u64)>,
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

/// A field's value alone, or null.
fn value<T: Serialize>(f: &Option<Field<T>>) -> serde_json::Value {
    f.as_ref()
        .and_then(|f| f.value.as_ref())
        .map_or(serde_json::Value::Null, |v| {
            serde_json::to_value(v).unwrap_or_default()
        })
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
    pub fn values(&self) -> serde_json::Value {
        use serde_json::json;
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

/// A player list as its rows show it: without who each player is taken for, which no
/// one cut says.
fn player_values(players: &[Player]) -> serde_json::Value {
    players
        .iter()
        .map(|p| serde_json::json!({ "slot": p.slot, "name": p.name, "hp": p.hp, "you": p.you }))
        .collect()
}

/// A board's units without their pixels, sorted, so two reads of the same units match however
/// they stand.
pub(crate) fn units_shown(b: &BoardRead) -> Vec<(Place, Option<u8>, Option<&str>)> {
    let units = b.units.iter();
    let mut shown: Vec<_> = units
        .map(|u| (u.place, u.star, u.unit_id.as_deref()))
        .collect();
    shown.sort();
    shown
}

fn board_values(b: &BoardRead) -> serde_json::Value {
    units_shown(b)
        .into_iter()
        .map(|(place, star, unit_id)| serde_json::json!({ "place": place, "star": star, "unit_id": unit_id }))
        .collect()
}

/// How one region's pipeline is doing.
#[derive(Debug, Clone, Default, PartialEq, Serialize, TS)]
pub struct Lane {
    /// The capture time of the frame its latest reading came from, Unix ms.
    pub t_ms: u64,
    /// The capture time of the newest cut it took, read or skipped as unchanged, Unix ms.
    pub seen_ms: u64,
    /// How long its latest read took, ms.
    pub ms: f32,
    /// Cuts read, and cuts skipped because they hadn't changed since the last read.
    pub reads: u64,
    pub skipped: u64,
    /// Reads that panicked; the pipeline is made anew after each.
    pub panics: u32,
    /// Why the lane last failed, if it has; it stops reading once it keeps failing.
    pub error: Option<String>,
    /// When its value last became another here, for the performance log.
    #[serde(skip)]
    pub landed: Option<Instant>,
}

/// When a field last changed, and since when it has been read as something not trusted yet, if it
/// has: by capture time, Unix ms, the first 0 without a value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Since {
    pub changed_ms: u64,
    pub doubt_ms: Option<u64>,
}

/// What a reading did to a field.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Same,
    /// It has another value.
    Changed,
    /// It was read as something not trusted yet.
    Doubted,
    /// What was doubted is trusted now: it was first read from the frame of then, Unix ms.
    Seconded(u64),
}

impl Since {
    /// What happened since it was `was`.
    pub fn after(&self, was: &Self) -> Outcome {
        let changed = self.changed_ms > 0 && self.changed_ms != was.changed_ms;
        // A value taken at its second reading counts from the first.
        match was.doubt_ms {
            Some(first) if changed && self.changed_ms == first => Outcome::Seconded(first),
            _ if changed => Outcome::Changed,
            _ if self.doubt_ms.is_some() && self.doubt_ms != was.doubt_ms => Outcome::Doubted,
            _ => Outcome::Same,
        }
    }
}

impl<T> From<&Known<T>> for Since {
    fn from(field: &Known<T>) -> Self {
        Self {
            changed_ms: field.changed_ms,
            doubt_ms: field.doubt.as_ref().map(|d| d.t_ms),
        }
    }
}

impl Lane {
    /// Notes a read of the cut captured at `t_ms` that took `ms`.
    pub(crate) fn took(&mut self, t_ms: u64, ms: f32) {
        self.t_ms = t_ms;
        self.seen_ms = t_ms;
        self.ms = ms;
        self.reads += 1;
    }
}

/// How long units missing from the board can be held as only out of sight: far longer than a
/// tooltip stays up or a fight's start takes, so no misread can freeze the board.
const OUT_OF_SIGHT_MS: u64 = 60_000;

/// How long ago the trait list may have been read and still be the one beside a board.
const LIST_MS: u64 = 1_500;

/// The game state: what is known of every field, by the readings so far ([`Known`]).
#[derive(Debug, Clone, Default, PartialEq, Serialize, TS)]
pub struct GameState {
    /// What the newest frame showed.
    pub scene: Scene,
    /// When that frame was captured, Unix ms.
    pub scene_ms: u64,
    pub stage: Known<Stage>,
    /// Seconds left in the current phase. Never held: out of sight, it has no value.
    pub timer: Known<u32>,
    pub level: Known<u32>,
    pub xp: Known<Xp>,
    /// The shop odds by cost, percent, 1-cost first: by the trusted level, so as good as it is.
    pub odds: Option<Odds>,
    pub gold: Known<u32>,
    /// The streak shown by the flame, as a count.
    pub streak: Known<u32>,
    pub shop: Known<Vec<ShopSlot>>,
    /// The player list, a row for each place from the top.
    pub players: Standings,
    /// The loading screen this match began with, if it was seen: every player and their name.
    pub loading: Option<Loading>,
    /// The player's units as last seen on a planning board: held through fights, scouting and
    /// anything else that hides it.
    pub board: Known<BoardRead>,
    /// The player's trait list, as last read whole.
    pub traits: Known<TraitsRead>,
    /// The player's augments, in the order they came.
    pub augments: Known<Vec<Augment>>,
    /// Who has Collab this match, so far as the game has shown it.
    pub collab: CollabSeen,
    /// The newest round in which it was known which augments the player had.
    #[serde(skip)]
    pub(crate) augments_in: Option<Stage>,
    /// Which champion each unit is, followed from board to board.
    #[serde(skip)]
    pub(crate) units: Units,
    /// The instruments on the board, followed the same way.
    #[serde(skip)]
    pub(crate) instruments: Instruments,
    /// Each region's pipeline, by region name.
    pub lanes: BTreeMap<&'static str, Lane>,
    /// When and why the readings last started over: a capture restart or a new match.
    pub epoch: Epoch,
}

impl GameState {
    /// A new match began in the same run: forget every reading, the board too, and keep the
    /// lanes' counts. A loading screen seen since the old match was last under way is the new
    /// match's: the new match only shows in the player list, after it.
    pub fn new_match(&mut self, m: NewMatch) {
        let lanes = std::mem::take(&mut self.lanes);
        let loading = self.loading.take().filter(|l| l.since_ms > m.since_ms);
        *self = Self {
            lanes,
            loading,
            epoch: Epoch {
                generation: self.epoch.generation + 1,
                cause: Cause::NewMatch(m),
            },
            ..Self::default()
        };
    }

    /// The units of the last planning board, with what the shop and their pictures say of each.
    pub fn followed(&self) -> impl Iterator<Item = Followed> {
        self.units.followed()
    }

    /// The player's units, each with where it stands: what [`rules::BOARD`] calls the same board may
    /// have them elsewhere.
    pub(crate) fn placed(&self) -> Vec<(Spot, Option<u8>, Option<String>)> {
        let units = self.board.value.iter().flat_map(|b| &b.units);
        units.map(|u| (u.spot, u.star, u.unit_id.clone())).collect()
    }

    /// Since when each field `region` gives has been as it is: one for each place in the player
    /// list, and none for what's kept as something else (the loading screen, the tooltips).
    pub fn since(&self, region: Region) -> Vec<Since> {
        match region {
            Region::Stage => vec![(&self.stage).into()],
            Region::Timer => vec![(&self.timer).into()],
            Region::Level => vec![(&self.level).into()],
            Region::Xp => vec![(&self.xp).into()],
            Region::Gold => vec![(&self.gold).into()],
            Region::Streak => vec![(&self.streak).into()],
            Region::Shop => vec![(&self.shop).into()],
            Region::Players => self.players.iter().map(Since::from).collect(),
            Region::Board => vec![(&self.board).into()],
            Region::Traits => vec![(&self.traits).into()],
            Region::Augments => vec![(&self.augments).into()],
            Region::Loading | Region::TraitTip | Region::UnitTip | Region::UnitPanel => vec![],
        }
    }

    /// Whether the screen showed a match less than `within_ms` ago: by its scene
    /// ([`crate::gate`]), a round, or a row of the player list. The lobby and the loading screen
    /// have none of them, though TFT keeps its window open between matches; a held round says nothing.
    pub fn in_match(&self, now_ms: u64, within_ms: u64) -> bool {
        (self.scene != Scene::Off && now_ms.saturating_sub(self.scene_ms) < within_ms)
            || self.stage.fresh(now_ms, within_ms).is_some()
            || self
                .players
                .iter()
                .any(|p| p.fresh(now_ms, within_ms).is_some())
    }

    /// Whether a loading screen was up less than `within_ms` ago.
    pub fn loading_shown(&self, now_ms: u64, within_ms: u64) -> bool {
        let lane = self.lanes.get(Region::Loading.name());
        lane.is_some_and(|l| now_ms.saturating_sub(l.seen_ms) < within_ms)
    }

    /// The round as the stage lane last saw it, once it has taken a cut. It's what the lane sees
    /// now, not a round held from before: none while the bar is covered, and nothing at all while
    /// the round is in doubt.
    pub fn round_seen(&self) -> Option<RoundSeen> {
        let lane = self.lanes.get(Region::Stage.name())?;
        (self.stage.sight != Sight::Doubted).then(|| RoundSeen {
            stage: self.stage.now().copied(),
            t_ms: lane.seen_ms,
        })
    }

    /// Takes in a pipeline's newest reading, of a cut captured at `t_ms`. Says whether it left a
    /// field in doubt: the region's next cut should be read even if it looks unchanged, for the
    /// second read that settles it.
    pub fn apply(&mut self, reading: Reading, t_ms: u64) -> bool {
        match reading {
            Reading::Stage { stage } => self.stage.read(stage, t_ms, &rules::ROUND),
            Reading::Timer { timer } => {
                let doubt = self.timer.read(timer, t_ms, &rules::free());
                self.timer.drop_unseen();
                doubt
            }
            Reading::Level { level } => {
                let doubt = self.level.read(level, t_ms, &rules::LEVEL);
                self.odds = self.level.value.and_then(odds::at);
                doubt
            }
            Reading::Xp { xp } => {
                let xp = xp.map(|f| Field {
                    value: f.value.filter(rules::possible_xp),
                    raw: f.raw,
                });
                self.xp.read(xp, t_ms, &rules::XP)
            }
            Reading::Gold { gold } => self.gold.read(gold, t_ms, &rules::free()),
            Reading::Streak { streak } => self.streak.read(streak, t_ms, &rules::STREAK),
            Reading::Shop { shop } => {
                // A card that's changing is bought, or still coming in: the next read says which.
                let mut changing = false;
                if let Some(slots) = &shop {
                    self.units.shop(slots, t_ms);
                    changing = slots.iter().any(|s| s.changed);
                }
                let shop = shop.map(|s| Field::new("", Some(s)));
                self.shop.read(shop, t_ms, &rules::free()) || changing
            }
            // A list with a row covered says too little to replace a whole one.
            Reading::Traits { traits } => {
                let traits = traits.map(|t| Field::new("", t.whole().then_some(t)));
                self.traits.read(traits, t_ms, &rules::free())
            }
            Reading::Augments { augments } => self.read_augments(augments, t_ms),
            Reading::Players { players } => standings::read(&mut self.players, players, t_ms),
            // It stands for the match it leads into.
            Reading::Loading { loading } => {
                self.loading = loading.or(self.loading.take());
                false
            }
            Reading::Board { board, phase, .. } => self.read_board(board, phase, t_ms),
            // Another trait's tooltip shows no group.
            Reading::TraitTip { portraits } | Reading::UnitTip { portraits } => {
                let group = set::collab()
                    .zip(portraits)
                    .and_then(|(groups, shown)| groups.shown_by(&shown).map(|i| &groups.groups[i]));
                if let Some(group) = group {
                    self.collab.everyone = Some((group.clone(), t_ms));
                }
                false
            }
            Reading::UnitPanel { unit } => {
                if let Some(PanelUnit {
                    unit_id,
                    collab: Some(has),
                }) = unit
                {
                    self.collab.units.insert(unit_id, (has, t_ms));
                }
                false
            }
        }
    }

    /// Takes in the strip of augments. An augment keeps the round it was first seen in, which also
    /// tells the versions with one icon apart, so a round is given only when it's sure: when no
    /// more than one pick has come since the strip was last known.
    fn read_augments(&mut self, read: Option<Vec<Augment>>, t_ms: u64) -> bool {
        let now = self.stage.value;
        let Some(read) = read else {
            // Nothing there means no augments only before the first pick: later, it's covered.
            if now.is_some_and(|now| now < augments::PICKS[0]) {
                self.augments_in = now;
            }
            return self.augments.read(None, t_ms, &rules::AUGMENTS);
        };
        let since = now.filter(|&now| {
            let missed = |&p: &Stage| p <= now && self.augments_in.is_none_or(|known| known < p);
            now == augments::PICKS[0]
                || self.augments_in.is_some()
                    && augments::PICKS.iter().filter(|p| missed(p)).count() <= 1
        });
        let held = self.augments.value.as_deref().unwrap_or_default();
        let merge = |(i, seen): (usize, Augment)| match (held.get(i), seen.icon) {
            // The same, or something lies over it.
            (Some(held), icon) if icon.is_none() || icon == held.icon => held.clone(),
            // Its name can be read at last.
            (Some(held), Some(icon)) if held.icon.is_none() => Augment::of(icon, held.since),
            (_, Some(icon)) => Augment::of(icon, since),
            (_, None) => Augment { since, ..seen },
        };
        let read = read.into_iter().enumerate().map(merge).collect();
        let read = Some(Field::new("", Some(read)));
        let doubt = self.augments.read(read, t_ms, &rules::AUGMENTS);
        if !doubt {
            self.augments_in = now.or(self.augments_in);
        }
        doubt
    }

    /// Takes in a board's reading, and names its units. The board pipeline decided, before it
    /// remembered anything, that this is the planning board, or that it can't tell: the round it
    /// was read in included. Says whether the next cut should be read even if it looks unchanged.
    fn read_board(&mut self, board: Option<BoardRead>, phase: Phase, t_ms: u64) -> bool {
        if board.as_ref().is_some_and(|b| self.hides_units(b, t_ms)) {
            self.board.lost(Sight::Unreadable, String::new());
            return false;
        }
        let Some(mut board) = board else {
            let unsure = matches!(phase, Phase::Held | Phase::Unsure);
            let unread = unsure.then(|| Field::new("", None));
            return self.board.read(unread, t_ms, &rules::BOARD);
        };
        let mut unsettled = self.units.board(&mut board);
        let list = self.traits.fresh(t_ms, LIST_MS).map(|list| Beside {
            list,
            changed_ms: self.traits.changed_ms,
        });
        unsettled |= self.units.fit(&mut board, list, self.level.value);
        self.units.log_names(t_ms);
        unsettled |= self.instruments.see(board.instruments.as_deref(), t_ms);
        let board = Some(Field::new("", Some(board)));
        self.board.read(board, t_ms, &rules::BOARD) || unsettled
    }

    /// Units held from before are missing from the board just read, and are as likely out of
    /// sight as gone: a panel lies over it, or every fielded unit is missing at once and none
    /// went to the bench. That is a fight starting: they leave for the arena before the board
    /// looks like a fight's.
    fn hides_units(&self, read: &BoardRead, t_ms: u64) -> bool {
        let Some(held) = &self.board.value else {
            return false;
        };
        let count = |b: &BoardRead, place| b.units.iter().filter(|u| u.place == place).count();
        let away = count(read, Place::Board) == 0
            && count(held, Place::Board) > 0
            && count(read, Place::Bench) <= count(held, Place::Bench);
        t_ms.saturating_sub(self.board.confirmed_ms) < OUT_OF_SIGHT_MS
            && (away || read.covered && read.units.len() < held.units.len())
    }

    /// Notes a cut of `region` captured at `t_ms` that looks the same as the last one read: what
    /// that one showed is still so. Not for the timer, which moves on by itself: a digit's
    /// change can be too small to see, so only a read confirms it.
    pub(crate) fn still(&mut self, region: Region, t_ms: u64) {
        match region {
            Region::Stage => self.stage.still(t_ms),
            Region::Timer => {}
            Region::Level => self.level.still(t_ms),
            Region::Xp => self.xp.still(t_ms),
            Region::Gold => self.gold.still(t_ms),
            Region::Streak => self.streak.still(t_ms),
            Region::Shop => self.shop.still(t_ms),
            Region::Players => self.players.iter_mut().for_each(|p| p.still(t_ms)),
            Region::Loading | Region::TraitTip | Region::UnitTip | Region::UnitPanel => {}
            Region::Board => self.board.still(t_ms),
            Region::Traits => self.traits.still(t_ms),
            Region::Augments => self.augments.still(t_ms),
        }
    }

    /// Notes that `region` wasn't worth reading in the newest frame: covered, or not on screen.
    pub fn out_of_sight(&mut self, region: Region) {
        self.lose(region, Sight::Hidden);
    }

    /// Notes a cut of `region` whose read failed: it showed something, and nothing came of it.
    pub(crate) fn failed(&mut self, region: Region) {
        self.lose(region, Sight::Unreadable);
    }

    fn lose(&mut self, region: Region, sight: Sight) {
        fn lost<T>(field: &mut Known<T>, sight: Sight) {
            field.lost(sight, String::new());
        }
        match region {
            Region::Stage => lost(&mut self.stage, sight),
            Region::Timer => {
                lost(&mut self.timer, sight);
                self.timer.drop_unseen();
            }
            Region::Level => lost(&mut self.level, sight),
            Region::Xp => lost(&mut self.xp, sight),
            Region::Gold => lost(&mut self.gold, sight),
            Region::Streak => lost(&mut self.streak, sight),
            Region::Shop => lost(&mut self.shop, sight),
            Region::Players => self.players.iter_mut().for_each(|p| lost(p, sight)),
            Region::Loading | Region::TraitTip | Region::UnitTip | Region::UnitPanel => {}
            Region::Board => lost(&mut self.board, sight),
            Region::Traits => lost(&mut self.traits, sight),
            Region::Augments => lost(&mut self.augments, sight),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pipelines::board::NotPlanning;

    #[test]
    fn a_loading_screen_counts_for_a_moment_after_it_was_seen() {
        let mut s = GameState::default();
        assert!(!s.loading_shown(5_000, 2_000));
        let loading = Region::Loading.name();
        s.lanes.entry(loading).or_default().seen_ms = 5_000;
        assert!(s.loading_shown(6_999, 2_000));
        assert!(!s.loading_shown(7_000, 2_000));
    }

    #[test]
    fn a_reading_leaves_a_field_the_same_changed_doubted_or_settled() {
        let mut s = GameState::default();
        let mut read = |level, t_ms| {
            let was = s.since(Region::Level)[0];
            let level = Some(Field::new("", Some(level)));
            s.apply(Reading::Level { level }, t_ms);
            s.since(Region::Level)[0].after(&was)
        };
        assert_eq!(read(4, 1_000), Outcome::Changed);
        assert_eq!(read(4, 1_100), Outcome::Same);
        // Three levels up at once.
        assert_eq!(read(7, 2_000), Outcome::Doubted);
        assert_eq!(read(7, 2_100), Outcome::Seconded(2_000));
        assert_eq!(read(7, 2_200), Outcome::Same);
        assert_eq!(read(4, 3_000), Outcome::Doubted);
        assert_eq!(read(7, 3_100), Outcome::Same);
    }

    #[test]
    fn values_leave_out_the_raw_text() {
        let r = Reading::Gold {
            gold: Some(Field::new("P 15", Some(15))),
        };
        assert_eq!(r.values(), serde_json::json!({ "gold": 15 }));
        let r = Reading::Gold {
            gold: Some(Field::new("??", None)),
        };
        assert_eq!(r.values(), serde_json::json!({ "gold": null }));
    }

    fn board(enemies: bool, stars: &[u8]) -> Reading {
        Reading::Board {
            board: Some(BoardRead {
                t_ms: 0,
                enemies,
                covered: false,
                dragging: false,
                in_hand: None,
                units: stars
                    .iter()
                    .zip(0..)
                    .map(|(&s, column)| BoardUnit {
                        place: Place::Board,
                        spot: Spot::Hex { row: 0, column },
                        star: Some(s),
                        unit_id: None,
                        look: None,
                        bar: Px::default(),
                        body: Px::default(),
                    })
                    .collect(),
                instruments: None,
            }),
            phase: Phase::Planning,
            round: RoundKind::Unknown,
        }
    }

    fn no_board(phase: Phase) -> Reading {
        Reading::Board {
            board: None,
            phase,
            round: RoundKind::Unknown,
        }
    }

    fn stage(stage: u8, round: u8) -> Reading {
        Reading::Stage {
            stage: Some(Field::new("", Some(Stage { stage, round }))),
        }
    }

    fn level(level: u32) -> Reading {
        Reading::Level {
            level: Some(Field::new("", Some(level))),
        }
    }

    fn list(hp: u32) -> Reading {
        Reading::Players {
            players: Some(vec![Player {
                slot: 0,
                name: Some(String::new()),
                hp: Some(hp),
                you: true,
                id: None,
            }]),
        }
    }

    #[test]
    fn only_what_is_on_screen_now_shows_a_match() {
        let garbled = Reading::Stage {
            stage: Some(Field::new("?-?", None)),
        };
        let mut s = GameState::default();
        assert!(!s.in_match(0, 2_000));
        s.apply(garbled, 1_000);
        assert!(!s.in_match(1_000, 2_000), "a garbled read is no round");
        s.apply(stage(2, 1), 2_000);
        assert!(s.in_match(2_100, 2_000));
        assert!(!s.in_match(4_000, 2_000), "the lane stopped");
        s.apply(Reading::Stage { stage: None }, 2_200);
        assert_eq!(s.stage.value, Some(Stage { stage: 2, round: 1 }));
        assert!(!s.in_match(2_200, 2_000), "a held round is no evidence");
        s.apply(list(100), 2_300);
        assert!(s.in_match(2_300, 2_000));
        s.apply(Reading::Players { players: None }, 2_400);
        assert!(s.players[0].value.is_some());
        assert!(!s.in_match(2_400, 2_000), "nor is a held player list");
    }

    #[test]
    fn who_has_collab_comes_off_its_tooltip_and_the_panels() {
        let mut s = GameState::default();
        let shown = |ids: &[String]| ids.iter().cloned().map(Some).collect::<Vec<_>>();
        let groups = set::collab().expect("the set's groups");
        let group = &groups.groups[4];
        // Another trait's.
        let portraits = Some(shown(&group[1..]));
        s.apply(Reading::TraitTip { portraits }, 1);
        assert_eq!(s.collab, CollabSeen::default());
        let portraits = Some(shown(&[group.as_slice(), &groups.always].concat()));
        s.apply(Reading::UnitTip { portraits }, 2);
        s.apply(Reading::TraitTip { portraits: None }, 3);
        assert_eq!(s.collab.everyone, Some((group.clone(), 2)));
        for (collab, t_ms) in [(None, 4), (Some(true), 5)] {
            let unit_id = "DA_Zeri19".to_owned();
            let unit = Some(PanelUnit { unit_id, collab });
            s.apply(Reading::UnitPanel { unit }, t_ms);
        }
        assert_eq!(s.collab.units, [("DA_Zeri19".into(), (true, 5))].into());
    }

    #[test]
    fn a_shop_with_a_card_changing_is_read_again() {
        let mut s = GameState::default();
        let shop = |changed| Reading::Shop {
            shop: Some(vec![ShopSlot {
                name: None,
                unread: false,
                changed,
            }]),
        };
        assert!(s.apply(shop(true), 1));
        assert!(!s.apply(shop(false), 2));
    }

    #[test]
    fn the_board_stands_until_the_next_planning_board() {
        let mut s = GameState::default();
        let fielded = |s: &GameState| s.board.value.as_ref().map(|b| b.units.len());
        s.apply(board(false, &[1, 2]), 1);
        s.apply(no_board(Phase::Unsure), 2);
        assert_eq!((fielded(&s), s.board.sight), (Some(2), Sight::Unreadable));
        s.apply(no_board(Phase::Not(NotPlanning::PvpFight)), 3);
        assert_eq!((fielded(&s), s.board.sight), (Some(2), Sight::Hidden));
        assert_eq!(s.board.confirmed_ms, 1);
        s.apply(board(false, &[1, 2, 3]), 4);
        assert_eq!((fielded(&s), s.board.sight), (Some(3), Sight::Seen));
        // The same units again, monsters in sight or not, are no change.
        s.apply(board(true, &[3, 2, 1]), 5);
        assert_eq!((s.board.changed_ms, s.board.confirmed_ms), (4, 5));
    }

    #[test]
    fn a_unit_under_a_tooltip_is_not_gone() {
        let covered = |stars: &[u8]| {
            let mut r = board(false, stars);
            if let Reading::Board { board: Some(b), .. } = &mut r {
                b.covered = true;
            }
            r
        };
        let mut s = GameState::default();
        let fielded = |s: &GameState| s.board.value.as_ref().map(|b| b.units.len());
        // Better than nothing at first.
        s.apply(covered(&[1]), 1);
        assert_eq!((fielded(&s), s.board.sight), (Some(1), Sight::Seen));
        s.apply(board(false, &[1, 1, 2]), 2);
        assert!(!s.apply(covered(&[1, 2]), 3));
        assert_eq!((fielded(&s), s.board.sight), (Some(3), Sight::Unreadable));
        // As many or more are in sight: a star-up, a new unit.
        s.apply(covered(&[1, 2, 2, 1]), 4);
        assert_eq!((fielded(&s), s.board.sight), (Some(4), Sight::Seen));
        // In the clear again, a unit missing is gone.
        s.apply(board(false, &[2, 2, 1]), 5);
        assert_eq!(fielded(&s), Some(3));
        // And nothing stays covered for a minute.
        s.apply(covered(&[2]), 5 + OUT_OF_SIGHT_MS);
        assert_eq!(fielded(&s), Some(1));
    }

    #[test]
    fn units_away_at_a_fight_are_not_gone() {
        // The first `fielded` units on the board, the rest on the bench.
        let split = |fielded: usize, stars: &[u8]| {
            let mut r = board(false, stars);
            if let Reading::Board { board: Some(b), .. } = &mut r {
                for (u, slot) in b.units[fielded..].iter_mut().zip(0..) {
                    (u.place, u.spot) = (Place::Bench, Spot::Bench(slot));
                }
            }
            r
        };
        let mut s = GameState::default();
        let units = |s: &GameState| s.board.value.as_ref().map(|b| b.units.len());
        s.apply(split(2, &[2, 2, 1, 1]), 1);
        assert!(!s.apply(split(0, &[1, 1]), 2));
        assert_eq!((units(&s), s.board.sight), (Some(4), Sight::Unreadable));
        // Taken off the board, they are on the bench.
        s.apply(split(0, &[2, 2, 1, 1]), 3);
        assert_eq!((units(&s), s.board.sight), (Some(4), Sight::Seen));
        // Sold, all of them: believed once no fight's start can explain it.
        s.apply(split(2, &[2, 2, 1]), 4);
        s.apply(split(0, &[1]), 4 + OUT_OF_SIGHT_MS);
        assert_eq!(units(&s), Some(1));
    }

    #[test]
    fn the_round_seen_is_the_one_on_screen_with_the_lanes_newest_cut() {
        let mut s = GameState::default();
        assert_eq!(s.round_seen(), None, "no stage cut taken yet");
        s.apply(stage(3, 7), 5_000);
        s.lanes.entry("stage").or_default().seen_ms = 5_000;
        assert_eq!(
            s.round_seen(),
            Some(RoundSeen {
                stage: Some(Stage { stage: 3, round: 7 }),
                t_ms: 5_000
            })
        );
        // Held, but not seen.
        s.apply(Reading::Stage { stage: None }, 5_100);
        assert_eq!(s.round_seen().map(|r| r.stage), Some(None));
        s.apply(stage(2, 1), 5_200);
        assert_eq!(s.round_seen(), None, "in doubt, it's no round and no blank");
    }

    #[test]
    fn a_tooltip_over_the_gold_leaves_it_as_it_was() {
        let mut s = GameState::default();
        let gold = |raw: &str, value| Reading::Gold {
            gold: Some(Field::new(raw, value)),
        };
        s.apply(gold("15", Some(15)), 1);
        s.apply(Reading::Gold { gold: None }, 2);
        assert_eq!((s.gold.value, s.gold.sight), (Some(15), Sight::Hidden));
        s.apply(gold("l5 g", None), 3);
        assert_eq!((s.gold.value, s.gold.sight), (Some(15), Sight::Unreadable));
        assert_eq!(s.gold.raw, "l5 g");
        // Any amount follows any other: spent at once.
        assert!(!s.apply(gold("3", Some(3)), 4));
        assert_eq!(s.gold.now(), Some(&3));
    }

    #[test]
    fn a_wrong_first_round_and_level_are_put_right_by_two_reads() {
        let mut s = GameState::default();
        s.apply(stage(7, 1), 1);
        assert!(s.apply(stage(2, 1), 2));
        assert_eq!(s.stage.value, Some(Stage { stage: 7, round: 1 }));
        assert!(!s.apply(stage(2, 1), 3));
        assert_eq!(s.stage.now(), Some(&Stage { stage: 2, round: 1 }));
        s.apply(level(9), 1);
        s.apply(level(4), 2);
        s.apply(level(4), 3);
        assert_eq!(s.level.now(), Some(&4));
        // And they go on from there at once.
        assert!(!s.apply(stage(2, 2), 4));
        assert!(!s.apply(level(5), 4));
    }

    #[test]
    fn xp_that_fills_its_bar_is_no_value() {
        let xp = |current, needed| Reading::Xp {
            xp: Some(Field::new("", Some(Xp { current, needed }))),
        };
        let mut s = GameState::default();
        s.apply(xp(2, 18), 1);
        for t in [2, 3] {
            assert!(!s.apply(xp(18, 18), t));
        }
        assert_eq!(s.xp.sight, Sight::Unreadable);
        assert_eq!(s.xp.value.map(|x| x.current), Some(2));
    }

    #[test]
    fn the_timer_is_gone_once_out_of_sight() {
        let timer = |value| Reading::Timer {
            timer: Some(Field::new("", value)),
        };
        let mut s = GameState::default();
        s.apply(timer(Some(12)), 1_000);
        // A new phase starts anywhere.
        assert!(!s.apply(timer(Some(30)), 1_100));
        // A cut that looks the same doesn't say the same second is still on.
        s.still(Region::Timer, 2_500);
        assert_eq!((s.timer.now(), s.timer.confirmed_ms), (Some(&30), 1_100));
        s.apply(Reading::Timer { timer: None }, 2_600);
        assert_eq!(s.timer, Known::default());
        s.apply(timer(Some(28)), 2_700);
        s.apply(timer(None), 2_800);
        assert_eq!((s.timer.value, s.timer.sight), (None, Sight::Unreadable));
    }

    #[test]
    fn the_odds_follow_the_trusted_level() {
        let mut s = GameState::default();
        assert_eq!(s.odds, None);
        s.apply(level(5), 1);
        assert_eq!(s.odds, odds::at(5));
        s.apply(Reading::Level { level: None }, 2);
        s.apply(level(8), 3);
        assert_eq!(s.odds, odds::at(5), "held, and 8 is in doubt");
        s.apply(level(8), 4);
        assert_eq!(s.odds, odds::at(8));
    }

    #[test]
    fn a_failed_read_confirms_nothing() {
        let mut s = GameState::default();
        s.apply(level(5), 1);
        s.failed(Region::Level);
        s.still(Region::Level, 9);
        assert_eq!((s.level.value, s.level.confirmed_ms), (Some(5), 1));
        assert_eq!(s.level.sight, Sight::Unreadable);
    }

    #[test]
    fn a_new_match_forgets_everything_but_the_lanes() {
        let mut s = GameState::default();
        s.apply(stage(6, 5), 1);
        s.apply(level(9), 1);
        s.apply(level(2), 2);
        s.apply(list(12), 1);
        s.apply(board(false, &[3]), 1);
        s.lanes.entry("level").or_default().reads = 2;
        let m = NewMatch {
            since_ms: 1,
            at_ms: 2,
        };
        s.new_match(m);
        let lanes = s.lanes.clone();
        assert_eq!(lanes["level"].reads, 2);
        assert_eq!(
            s,
            GameState {
                lanes,
                epoch: Epoch {
                    generation: 1,
                    cause: Cause::NewMatch(m),
                },
                ..GameState::default()
            }
        );
        // The new match's first reads are trusted at once, and no old doubt seconds them.
        assert!(!s.apply(stage(1, 1), 3) && !s.apply(list(100), 3));
        assert_eq!(s.players[0].now().and_then(|p| p.hp), Some(100));
    }

    #[test]
    fn a_field_is_sent_with_its_value_its_times_and_how_it_looks_now() {
        let mut s = GameState::default();
        s.apply(level(4), 1_000);
        s.apply(Reading::Level { level: None }, 2_000);
        assert_eq!(
            serde_json::to_value(&s).expect("json")["level"],
            serde_json::json!({
                "value": 4,
                "confirmed_ms": 1_000,
                "changed_ms": 1_000,
                "sight": "hidden",
                "raw": "",
                "doubt": null,
            })
        );
    }

    #[test]
    fn a_spot_is_written_as_guides_write_it() {
        let hex = |row, column| Spot::Hex { row, column };
        let written = [hex(0, 0), hex(3, 6), Spot::Bench(8)].map(|s| s.to_string());
        assert_eq!(written, ["A1", "D7", "bench9"]);
        assert_eq!(serde_json::json!(hex(1, 3)), "B4");
    }

    #[test]
    fn board_values_leave_out_pixels_and_order() {
        let mut a = board(false, &[2, 1]);
        let b = board(false, &[1, 2]);
        assert_eq!(a.values(), b.values());
        if let Reading::Board { board: Some(r), .. } = &mut a {
            r.units[0].bar.x = 99;
        }
        assert_eq!(a.values(), b.values());
        assert_eq!(
            b.values(),
            serde_json::json!({ "units": [
                { "place": "board", "star": 1, "unit_id": null },
                { "place": "board", "star": 2, "unit_id": null },
            ] })
        );
        assert_eq!(
            no_board(Phase::Not(NotPlanning::Dark)).values(),
            serde_json::json!({ "units": null })
        );
    }

    #[test]
    fn a_new_match_keeps_the_loading_screen_that_led_into_it() {
        let loading = |since_ms| Reading::Loading {
            loading: Some(Loading {
                since_ms,
                seen_ms: since_ms,
                cards: Vec::new(),
            }),
        };
        // The old match was last under way at 5 000.
        let new_match = NewMatch {
            since_ms: 5_000,
            at_ms: 9_000,
        };
        for (since_ms, kept) in [(7_000, true), (1_000, false)] {
            let mut s = GameState::default();
            s.apply(loading(since_ms), since_ms);
            // A cut without one doesn't undo it.
            s.apply(Reading::Loading { loading: None }, since_ms + 1);
            s.new_match(new_match);
            assert_eq!(s.loading.is_some(), kept, "seen at {since_ms}");
        }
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
        let reading = Reading::Players {
            players: Some(vec![player]),
        };
        assert_eq!(
            reading.values(),
            serde_json::json!({ "players": [
                { "slot": 3, "name": "Moonpie", "hp": 40, "you": false },
            ] })
        );
    }

    /// The pack's icon an augment has.
    fn icon(name: &str) -> usize {
        let icons = &Pack::bundled().icons;
        let has = |i: &augments::Icon| i.augments.iter().any(|a| a.name == name);
        icons.iter().position(has).expect("an augment")
    }

    /// A round, and the strip then: its augments' names.
    type Step<'a> = ((u8, u8), Option<&'a [Option<&'a str>]>);
    /// An augment's name, how many it could be, and the round it came in.
    type Told<'a> = (&'a str, usize, Option<(u8, u8)>);

    /// A match as the lanes saw it.
    fn picked(steps: &[Step]) -> GameState {
        let mut s = GameState::default();
        for (&((stage, round), strip), t_ms) in steps.iter().zip(1..) {
            let stage = Field::new("", Some(Stage { stage, round }));
            // Twice, as a round that doesn't follow takes a second look.
            for t in [t_ms * 10, t_ms * 10 + 1] {
                let stage = Some(stage.clone());
                s.apply(Reading::Stage { stage }, t);
            }
            let read = |name: &Option<&str>| {
                name.map_or_else(Augment::unknown, |n| Augment::of(icon(n), None))
            };
            let augments = strip.map(|names| names.iter().map(read).collect());
            s.apply(Reading::Augments { augments }, t_ms * 10 + 2);
        }
        s
    }

    fn known(s: &GameState) -> Vec<Told<'_>> {
        let augments = s.augments.value.as_deref().unwrap_or_default();
        let told = augments.iter().map(|a| {
            let since = a.since.map(|s| (s.stage, s.round));
            (a.name.as_deref().unwrap_or("?"), a.ids.len(), since)
        });
        told.collect()
    }

    const TREE: Option<&str> = Some("The Trait Tree");
    const TRACK: Option<&str> = Some("Management Track");
    const STATS: Option<&str> = Some("TONS of Stats!");

    #[test]
    fn an_augment_keeps_the_round_it_came_in_and_goes_by_it() {
        let pack = Pack::bundled();
        let first = &pack.icons[icon("The Trait Tree")];
        assert!(first.augments.len() > 1, "two versions with one icon");
        let version = |pick| first.at(Some(pick))[0].name.as_str();
        let [early, late, _] = augments::PICKS;
        assert_ne!(version(early), version(late));

        let s = picked(&[
            ((1, 4), None),
            ((2, 1), Some(&[TREE])),
            ((2, 5), Some(&[TREE])),
        ]);
        assert_eq!(known(&s), [(version(early), 1, Some((2, 1)))]);
        // Not seen until the round after the pick, it's still that pick's.
        let s = picked(&[
            ((2, 1), Some(&[STATS])),
            ((2, 7), None),
            ((3, 3), Some(&[STATS, TREE])),
        ]);
        assert_eq!(known(&s)[1], (version(late), 1, Some((3, 3))));
    }

    #[test]
    fn an_augment_there_before_the_reader_has_no_round() {
        let s = picked(&[((4, 5), Some(&[TREE, TRACK]))]);
        let told = known(&s);
        assert!(told.iter().all(|a| a.1 == 2 && a.2.is_none()), "{told:?}");
        // Nor has one that came while two picks went unseen; the next to come has.
        let s = picked(&[
            ((2, 1), Some(&[TREE])),
            ((4, 3), Some(&[TREE, TRACK])),
            ((4, 5), Some(&[TREE, TRACK, STATS])),
        ]);
        let rounds: Vec<_> = known(&s).iter().map(|a| a.2).collect();
        assert_eq!(rounds, [Some((2, 1)), None, Some((4, 5))]);
    }

    #[test]
    fn a_covered_augment_keeps_its_name_and_an_unknown_one_gets_it() {
        let covered = [None, STATS];
        let s = picked(&[((2, 1), Some(&[TREE])), ((3, 2), Some(&covered))]);
        assert_eq!(known(&s)[0].2, Some((2, 1)));
        assert_ne!(known(&s)[0].0, "?");
        let s = picked(&[((2, 1), Some(&[None])), ((2, 2), Some(&[STATS]))]);
        assert_eq!(known(&s), [("TONS of Stats!", 1, Some((2, 1)))]);
    }

    #[test]
    fn augments_that_go_missing_take_a_second_look() {
        let both: &[_] = &[TREE, STATS];
        let mut s = picked(&[((2, 1), Some(&[TREE])), ((3, 2), Some(both))]);
        let one = || Reading::Augments {
            augments: Some(vec![Augment::of(icon("The Trait Tree"), None)]),
        };
        assert!(s.apply(one(), 100), "in doubt");
        assert_eq!(known(&s).len(), 2);
        assert!(!s.apply(one(), 200));
        assert_eq!(known(&s).len(), 1);
    }
}
