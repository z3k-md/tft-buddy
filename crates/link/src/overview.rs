//! What the panel is told of the stats.

use std::collections::BTreeMap;

use serde::Serialize;
use ts_rs::TS;

use crate::stats::{StatsComp, StatsEmblem};
use crate::{Holders, Rank, RankedBy, SampleAverage, StatsPack};

/// Where the stats stand.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "snake_case", tag = "kind")]
pub enum StatsStatus {
    /// The server is off in Settings.
    Off,
    /// The server is being asked.
    Loading,
    /// The pack shown is the server's latest.
    Ready,
    /// The last refresh failed; a cached pack, if any, is still shown.
    Error { message: String },
    /// The server's pack is for another set than the catalog; nothing is shown.
    OtherSet { set: u32 },
}

/// What the panel shows of the stats: everything but the ranked builds, which it asks for one unit at
/// a time (`stats_builds`).
#[derive(Debug, Clone, Serialize, TS)]
pub struct StatsOverview {
    pub status: StatsStatus,
    /// When the pack shown was last confirmed current, Unix ms.
    pub fetched_ms: Option<u64>,
    pub pack: Option<OverviewPack>,
}

#[derive(Debug, Clone, Serialize, TS)]
pub struct OverviewPack {
    pub set: u32,
    pub patch: String,
    pub platform: String,
    pub lobby_floor_score: u32,
    /// The lowest rank counted, when the server says.
    pub rank: Option<Rank>,
    /// Whose rank that is.
    pub rank_by: RankedBy,
    /// How all of the pack's boards placed; `None` is an average player's.
    pub average: Option<SampleAverage>,
    pub sampled_boards: u32,
    /// With `emblems`, of the pack `explorer_boards` came with, as its keys are good for no other's.
    pub comps: Vec<StatsComp>,
    /// The craftable completed items the builds count: the Items tab's.
    pub items: Vec<String>,
    /// The three items each champion does best with, by unit id: the tooltips'.
    pub preferred: BTreeMap<String, Vec<String>>,
    /// Who holds each item most, by item id: the tooltips' too. Artifacts and radiants, with whom
    /// they do most for, are in it once the ranked boards are here.
    pub held_by: Holders,
    pub emblems: Vec<StatsEmblem>,
    /// Which ranked boards a search and an opened comp have to work with, as a name that changes
    /// when they do; `None` until they are here.
    pub explorer_boards: Option<String>,
    /// Whether those are this pack's: while they download, or can't be, the ones before it stay.
    pub explorer_status: StatsStatus,
}

impl OverviewPack {
    /// What the server sent, with what the app works out from it and from the ranked boards.
    pub fn new(
        pack: &StatsPack,
        preferred: BTreeMap<String, Vec<String>>,
        held_by: Holders,
        explorer_boards: Option<String>,
        explorer_status: StatsStatus,
    ) -> Self {
        Self {
            set: pack.set,
            patch: pack.patch.clone(),
            platform: pack.platform.clone(),
            lobby_floor_score: pack.lobby_floor_score,
            rank: pack.rank,
            rank_by: pack.rank_by,
            average: pack.average,
            sampled_boards: pack.sampled_boards,
            comps: pack.comps.clone(),
            items: pack.items.clone(),
            preferred,
            held_by,
            emblems: pack.emblems.clone(),
            explorer_boards,
            explorer_status,
        }
    }
}
