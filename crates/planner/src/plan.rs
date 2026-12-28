//! Plans, the hex board and the state the UI renders.
//!
//! # The plan list
//!
//! Every plan is stored, and every edit is written as it happens: there is no working copy to lose
//! when you switch plans mid-game. But only a plan the player named is theirs to keep
//! ([`Plan::saved`]): the others go when the match is over ([`crate::PlanStore::start_empty`]).
//! Exactly one plan is active, the one on screen that edits change, and exactly one is followed, the
//! one the shop marks and the plan strip go by. They are the same plan but while the player looks at
//! a snapshot of their own board. There is always at least one plan.
//!
//! # Loading repairs, it doesn't refuse
//!
//! Edits are checked and refused ([`crate::EditError`]), but a plan read from `plans.json` is
//! repaired, and never loses a unit silently:
//!
//! - the name is trimmed, cut to [`MAX_NAME_CHARS`] characters and trimmed again; an empty
//!   name becomes "Plan";
//! - a unit whose id the catalog doesn't know is dropped, and `PlanState::error` says how many;
//! - copies of a champion past [`MAX_COPIES`] (plans saved before the cap) are dropped, later
//!   ones first, and `PlanState::error` says how many;
//! - a hex off the board, or one a unit earlier in the list already stands on, is dropped,
//!   and the unit is auto-placed like an added one (off the board only when the board is full);
//! - a +1 trait the catalog doesn't know, or that has no emblem, is dropped.
//!
//! # Summons
//!
//! A trait that summons a unit (Rock's Infernal Idol at 3, Beach Pop's Maracas at 3 and Pan Flute
//! at 5, [`crate::CatalogSummon`]) puts it in [`Plan::summons`] by itself after every change,
//! and takes it away when the count drops. Units come first: a summon stands on a hex no unit
//! covers, and when a unit lands on its hex it moves. A summon that empowers its neighbours (an
//! instrument) goes to the free hex next to the most units with its trait; any other, or one with
//! no such hex, goes where auto-placement puts a front-liner. Only
//! [`crate::PlanEdit::PlaceSummon`] moves it by hand; nothing removes it but the trait.

use serde::{Deserialize, Serialize};

use crate::team_code::TeamCodeExport;

/// The version of [`Plan`]'s JSON, in `plans.json`. Bumped on a change an older reader can't
/// parse.
pub const PLAN_SCHEMA: u32 = 2;
/// Rows on the board: 0..=3.
pub const BOARD_ROWS: u8 = 4;
/// Hexes in each row: 0..=6.
pub const BOARD_COLS: u8 = 7;
/// Copies of one champion a plan can hold.
pub const MAX_COPIES: usize = 2;
/// The longest plan name, in characters.
pub const MAX_NAME_CHARS: usize = 60;
/// Auto-placement's column order for front-liners (tanks, fighters, melee): rows 0 then 1, from
/// the middle out.
pub const FRONT_FILL: [u8; 7] = [3, 2, 4, 1, 5, 0, 6];
/// Auto-placement's column order for everyone else: rows 3 then 2, from the corners in.
pub const BACK_FILL: [u8; 7] = [0, 6, 1, 5, 2, 4, 3];

/// A hex on the player's half of the board, as the player sees it: row 0 is the front row (next
/// to the midline, drawn at the top), row 3 the back row; col 0 is the left, 6 the right. Rows 1
/// and 3 are drawn half a hex to the right of rows 0 and 2.
///
/// Invariants: `row < BOARD_ROWS`, `col < BOARD_COLS`. Every unit stands on one hex, Baron
/// Nashor too (he takes two team slots, [`crate::CatalogUnit::slots`], not two hexes).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Hex {
    pub row: u8,
    pub col: u8,
}

/// One unit in a plan. The shop marks every one until it's ticked off. A plan has no star levels:
/// it picks champions, as the game's own planner does.
///
/// Older plans.json files may carry a unit's `marks`, `stars` or shop `goal`; they're ignored.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlanUnit {
    /// A [`crate::CatalogUnit`] id.
    pub unit_id: String,
    /// Where it stands; `None` while the board has no free hex (there is no bench): every board edit
    /// places such a unit as soon as one frees up. Placed units never share a hex.
    pub hex: Option<Hex>,
}

impl PlanUnit {
    pub fn new(unit_id: impl Into<String>, hex: Option<Hex>) -> PlanUnit {
        PlanUnit {
            unit_id: unit_id.into(),
            hex,
        }
    }
}

/// A summon on the board (see the [module docs](self#summons)).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlanSummon {
    /// A [`crate::CatalogSummon`] id.
    pub summon_id: String,
    /// Its hex, free of units and other summons; `None` only when the board has no free hex.
    pub hex: Option<Hex>,
}

/// Who made a plan: always the player. It stays because older versions of the app refuse a
/// `plans.json` without it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlanSource {
    /// Built by the player.
    #[default]
    Mine,
}

/// A comp: units on hexes, and the traits the player's emblems add to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Plan {
    /// Opaque, made by Rust when the plan is created, never reused, and unique among plans.
    pub id: String,
    /// Non-empty, trimmed, at most [`MAX_NAME_CHARS`] characters. Names needn't be unique.
    pub name: String,
    pub source: PlanSource,
    /// The player named it, so it's kept; one that isn't lasts the match. Plans written before this
    /// was known are all kept.
    #[serde(default = "kept")]
    pub saved: bool,
    /// In the order they were added; edits keep the order (a removed unit leaves no gap).
    /// The same unit may appear more than once; trait tallies count each distinct unit once.
    /// Edits address units by their index in this list.
    pub units: Vec<PlanUnit>,
    /// What the units' traits summon, in catalog order, each once. Kept in step with `units`
    /// by Rust (see the [module docs](self#summons)); empty in plans written before summons.
    #[serde(default)]
    pub summons: Vec<PlanSummon>,
    /// "+1" traits: [`crate::CatalogTrait`] ids in catalog order, one per emblem. Each adds one to
    /// its trait's count, as an emblem the player holds would; only traits that have an emblem
    /// ([`crate::Catalog::has_emblem`]). Part of the board: undo and `clear` cover it.
    #[serde(default)]
    pub bonus_traits: Vec<String>,
    /// When the plan last changed (units, +1 traits or name), Unix ms.
    pub updated_ms: u64,
    /// [`PLAN_SCHEMA`] when written.
    pub schema: u32,
}

fn kept() -> bool {
    true
}

/// A plan in the plan list, without its board.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlanSummary {
    pub id: String,
    pub name: String,
    pub source: PlanSource,
    /// As [`Plan::saved`].
    pub saved: bool,
    /// The plan's unit ids in plan order, duplicates included, for portraits in the list.
    pub unit_ids: Vec<String>,
    /// As [`Plan::bonus_traits`]: the same champions with another emblem are another board.
    pub bonus_traits: Vec<String>,
    pub updated_ms: u64,
}

/// Everything the planner UI shows, sent whole after every change (`planner_state`,
/// `planner_edit`, and the `planner://state` event).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlanState {
    /// Goes up by one with each edit Rust applies, and only then: never for a refused edit,
    /// nor when only `dirty` or `error` change. It persists in `plans.json`, so it only
    /// grows over the store's life. `planner_edit` takes the revision the UI last saw and
    /// refuses the edit if it isn't the current one, so an index never points at the wrong unit.
    pub revision: u64,
    /// The active plan, whole.
    pub active: Plan,
    /// The plan the highlights and the strip follow: the active one, but while the player looks at
    /// a snapshot of their own board.
    pub followed_id: String,
    /// Every stored plan, the active one and the ones not [`Plan::saved`] included, in list order:
    /// new plans go at the end. Only the active and the followed one can have no units. Never empty; ids are unique.
    pub saved: Vec<PlanSummary>,
    /// Some change isn't on disk yet (the write is pending, or failed and will be retried).
    pub dirty: bool,
    /// One line the user should see about storage, e.g. "plans.json was damaged; restored the
    /// last good copy". Not for refused edits: those come back from `planner_edit`.
    pub error: Option<String>,
    /// Whether [`crate::PlanEdit::Undo`] has something to undo.
    pub can_undo: bool,
    /// The active plan as a game team code, or why it can't be one.
    pub team_code: TeamCodeExport,
}
