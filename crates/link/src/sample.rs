//! Whose ranked games the stats count: the player's choice, in Settings.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// The lowest rank counted. Emerald counts everyone in the games the server collects, all of them
/// Emerald lobbies.
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, TS,
)]
#[serde(rename_all = "lowercase")]
pub enum Rank {
    #[default]
    Emerald,
    Diamond,
    Master,
    Grandmaster,
    Challenger,
}

impl Rank {
    /// As the server names it.
    pub fn id(self) -> &'static str {
        match self {
            Rank::Emerald => "emerald",
            Rank::Diamond => "diamond",
            Rank::Master => "master",
            Rank::Grandmaster => "grandmaster",
            Rank::Challenger => "challenger",
        }
    }
}

/// Whose rank it is.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
pub enum RankedBy {
    /// Each board's own player.
    #[default]
    Player,
    /// The average of everyone in the game, so all eight boards count or none do.
    Lobby,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
pub enum Region {
    Na,
    Euw,
    Kr,
}

impl Region {
    /// In the order the server names a sample's.
    pub const ALL: [Region; 3] = [Region::Na, Region::Euw, Region::Kr];

    pub fn id(self) -> &'static str {
        match self {
            Region::Na => "na",
            Region::Euw => "euw",
            Region::Kr => "kr",
        }
    }
}

/// Players or lobbies of a rank and above, in some regions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(default)]
pub struct Sample {
    pub by: RankedBy,
    pub rank: Rank,
    pub regions: Vec<Region>,
}

/// Everyone, everywhere.
impl Default for Sample {
    fn default() -> Self {
        Self {
            by: RankedBy::default(),
            rank: Rank::default(),
            regions: Region::ALL.to_vec(),
        }
    }
}

impl Sample {
    /// Each region once, in the server's order; none means all. No lobby averages Challenger, so
    /// those stop at Grandmaster.
    pub fn sanitized(mut self) -> Self {
        if self.by == RankedBy::Lobby {
            self.rank = self.rank.min(Rank::Grandmaster);
        }
        self.regions.sort_unstable();
        self.regions.dedup();
        if self.regions.is_empty() {
            self.regions = Region::ALL.to_vec();
        }
        self
    }

    /// All the server has.
    pub fn is_whole(&self) -> bool {
        self.rank == Rank::Emerald && self.regions == Region::ALL
    }

    /// Everyone in its regions; `None` when it is that already.
    pub(crate) fn every_rank(&self) -> Option<Self> {
        (self.rank != Rank::Emerald).then(|| Self {
            regions: self.regions.clone(),
            ..Self::default()
        })
    }

    /// Whether lobbies are picked by their average: at Emerald, that is everyone either way.
    pub(crate) fn picks_lobbies(&self) -> bool {
        self.by == RankedBy::Lobby && self.rank != Rank::Emerald
    }

    /// As the server names it: "master-na-kr", or "lobby-master-na-kr".
    pub fn name(&self) -> String {
        let by = self.picks_lobbies().then_some("lobby");
        let regions = self.regions.iter().map(|r| r.id());
        let parts: Vec<&str> = by
            .into_iter()
            .chain([self.rank.id()])
            .chain(regions)
            .collect();
        parts.join("-")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sample_is_named_as_the_server_names_it() {
        let sample = Sample {
            rank: Rank::Master,
            regions: vec![Region::Kr, Region::Na, Region::Kr],
            ..Sample::default()
        };
        assert_eq!(sample.clone().sanitized().name(), "master-na-kr");
        let lobbies = |rank| Sample {
            by: RankedBy::Lobby,
            rank,
            ..sample.clone()
        };
        let named = |rank| lobbies(rank).sanitized().name();
        assert_eq!(named(Rank::Master), "lobby-master-na-kr");
        assert_eq!(named(Rank::Challenger), "lobby-grandmaster-na-kr");
        assert_eq!(named(Rank::Emerald), "emerald-na-kr");
        assert_eq!(Sample::default().name(), "emerald-na-euw-kr");
        let nowhere = Sample {
            regions: vec![],
            ..Sample::default()
        };
        assert!(nowhere.sanitized().is_whole());
    }
}
