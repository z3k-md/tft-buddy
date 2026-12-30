//! The stats pack: what the catalog server knows from ranked games, in one file the app reads
//! offline. All of it is the same for every player (docs/compliance.md).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::cache::{Cached, Payload};
use crate::sample::{Rank, RankedBy, Sample};

/// The variance of placements in a lobby (1 to 8, one each).
pub(crate) const PLACEMENT_VARIANCE: f64 = 5.25;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StatsLineup {
    pub level: u8,
    /// Sorted unit ids; each unit once.
    pub unit_ids: Vec<String>,
    /// Boards that fielded exactly these units at this level.
    pub count: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StatsComp {
    /// Stable within one comp generation only.
    pub key: String,
    pub name: String,
    pub core: Vec<String>,
    pub carries: Vec<String>,
    pub trait_ids: Vec<String>,
    /// Boards assigned to the comp.
    pub count: u32,
    pub avg_place: f64,
    pub top4_rate: f64,
    pub win_rate: f64,
    pub play_rate: f64,
    /// The most common board at each level 7 to 10, ascending; may be empty.
    pub lineups: Vec<StatsLineup>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EmblemComp {
    pub key: String,
    /// The comp's boards holding the emblem.
    pub count: u32,
    /// Against the comp's other boards at the same final level. Lower is better.
    pub delta: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EmblemHolder {
    pub unit_id: String,
    /// Boards where this unit held it.
    pub count: u32,
    /// Against boards at the same level where the unit stood without it. Lower is better.
    pub delta: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StatsEmblem {
    pub item_id: String,
    /// Boards holding at least one.
    pub count: u32,
    pub avg_place: f64,
    /// Against every board at the same final level without it; `None` when no level compares.
    pub delta: Option<f64>,
    pub comps: Vec<EmblemComp>,
    pub holders: Vec<EmblemHolder>,
}

/// How boards that ran one of the set's Collab groups placed, in the games that rolled it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StatsCollab {
    /// The group's champions, sorted, without the ones that have Collab every game.
    pub unit_ids: Vec<String>,
    /// By breakpoint, ascending; one no board reached is left out.
    pub steps: Vec<CollabStep>,
}

/// The boards at a breakpoint and short of the next.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct CollabStep {
    pub at: u32,
    pub count: u32,
    pub avg_place: f64,
}

impl CollabStep {
    /// Boards as an average player places them, mixed in with the step's own: the last breakpoint is
    /// seldom reached, and a dozen boards alone say more about luck than about the group.
    const PRIOR: f64 = 20.0;

    /// The average placement to show.
    pub fn average(&self) -> f64 {
        let boards = f64::from(self.count);
        (self.avg_place * boards + 4.5 * Self::PRIOR) / (boards + Self::PRIOR)
    }
}

/// The copies of a unit that finished with the same three items: in the JSON, five numbers in a row.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(from = "[u32; 5]", into = "[u32; 5]")]
pub struct StatsBuild {
    /// Ascending indexes into [`StatsPack::items`].
    pub items: [u32; 3],
    pub copies: u32,
    /// Their final places added up.
    pub place_sum: u32,
}

impl From<[u32; 5]> for StatsBuild {
    fn from([a, b, c, copies, place_sum]: [u32; 5]) -> Self {
        let mut items = [a, b, c];
        items.sort_unstable();
        Self {
            items,
            copies,
            place_sum,
        }
    }
}

impl From<StatsBuild> for [u32; 5] {
    fn from(build: StatsBuild) -> Self {
        let [a, b, c] = build.items;
        [a, b, c, build.copies, build.place_sum]
    }
}

/// How all of a pack's boards placed: 4.5, a half and an eighth for whole lobbies, and better for
/// the higher ranks alone.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SampleAverage {
    pub avg_place: f64,
    pub top4_rate: f64,
    pub win_rate: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StatsPack {
    pub schema: u32,
    pub set: u32,
    pub patch: String,
    pub platform: String,
    pub lobby_floor_score: u32,
    /// The lowest rank counted; `None`, as with `average`, from a server that has
    /// only the whole sample.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rank: Option<Rank>,
    /// Whose rank that is.
    #[serde(default)]
    pub rank_by: RankedBy,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub average: Option<SampleAverage>,
    // Nothing reads these three, so a pack without them is as good.
    #[serde(default)]
    pub patch_start_ms: u64,
    #[serde(default)]
    pub newest_game_ms: u64,
    /// When the server last grouped comps; the pack only changes then.
    #[serde(default)]
    pub generated_ms: u64,
    pub sampled_boards: u32,
    /// Best first.
    pub comps: Vec<StatsComp>,
    /// Craftable completed item ids.
    pub items: Vec<String>,
    /// By unit id.
    pub builds: BTreeMap<String, Vec<StatsBuild>>,
    pub emblems: Vec<StatsEmblem>,
    /// By Collab group, whatever the sample; `None` from a server that has none, or in a copy kept by a build that didn't
    /// know of them.
    #[serde(default)]
    pub collab: Option<Vec<StatsCollab>>,
    /// The board files Explorer runs on; `None` from a server that has none.
    #[serde(default)]
    pub explorer: Option<ExplorerFiles>,
}

/// The names of the files at `GET /api/boards/<name>` ([`crate::boards`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExplorerFiles {
    /// Oldest first.
    pub boards: Vec<String>,
    /// The comp of every board in them, in the same order.
    pub comps: String,
    /// The region of every board, and its player's and lobby's rank, the same way; `None` from a server that has only
    /// the whole sample.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub samples: Option<String>,
}

impl ExplorerFiles {
    /// The ones that hold `sample`: the whole one doesn't need to know whose boards are whose.
    pub(crate) fn listed(&self, sample: &Sample) -> impl Iterator<Item = &String> {
        let samples = self.samples.iter().filter(|_| !sample.is_whole());
        self.boards.iter().chain([&self.comps]).chain(samples)
    }
}

impl Cached<StatsPack> {
    /// Whether it came from where `server` has the pack of `sample`.
    pub fn is_from(&self, server: &str, sample: &Sample) -> bool {
        self.server.as_deref() == Some(server)
            && self.route.as_deref().unwrap_or(StatsPack::ROUTE) == StatsPack::route(sample)
    }
}

impl StatsPack {
    /// Where the server has the pack of `sample`.
    pub fn route(sample: &Sample) -> String {
        if sample.is_whole() {
            Self::ROUTE.to_owned()
        } else {
            format!("/api/packs/{}", sample.name())
        }
    }
}

impl Payload for StatsPack {
    const ROUTE: &str = "/api/pack";
    const SCHEMA: u32 = 1;
    const FILE: &str = "stats.json";
    /// A pack is only ever shown for its own server.
    const NOTES_SERVER: bool = true;

    fn schema(&self) -> u32 {
        self.schema
    }

    fn complete(&self) -> bool {
        self.collab.is_some()
    }

    /// Rows pointing past `items`.
    fn problem(&self) -> Option<String> {
        let n = self.items.len() as u32;
        self.builds
            .iter()
            .find(|(_, builds)| builds.iter().any(|b| b.items.iter().any(|&i| i >= n)))
            .map(|(unit, _)| format!("{unit}'s builds point past the item list"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_collab_average_leans_on_its_boards_only_once_there_are_enough() {
        let average = |count, avg_place| {
            let at = 5;
            let step = CollabStep {
                at,
                count,
                avg_place,
            };
            (step.average() * 100.0).round() / 100.0
        };
        assert_eq!(average(3, 7.33), 4.87);
        assert_eq!(average(19, 5.05), 4.77);
        assert_eq!(average(1005, 4.14), 4.15);
    }
}
