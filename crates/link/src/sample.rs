//! Which ranked players the stats count: the player's choice, in Settings.

use serde::{Deserialize, Serialize};

/// The lowest rank counted. Emerald counts everyone in the games the server collects.
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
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

/// Players of a rank and above, in some regions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Sample {
    pub rank: Rank,
    pub regions: Vec<Region>,
}

/// Everyone, everywhere.
impl Default for Sample {
    fn default() -> Self {
        Self {
            rank: Rank::default(),
            regions: Region::ALL.to_vec(),
        }
    }
}

impl Sample {
    /// Each region once, in the server's order; none means all.
    pub fn sanitized(mut self) -> Self {
        self.regions.sort_unstable();
        self.regions.dedup();
        if self.regions.is_empty() {
            self.regions = Region::ALL.to_vec();
        }
        self
    }

    /// All the server has.
    pub fn is_whole(&self) -> bool {
        *self == Self::default()
    }

    /// As the server names it: "master-na-kr".
    pub fn name(&self) -> String {
        let regions = self.regions.iter().map(|r| r.id());
        let parts: Vec<&str> = [self.rank.id()].into_iter().chain(regions).collect();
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
        };
        assert_eq!(sample.sanitized().name(), "master-na-kr");
        assert_eq!(Sample::default().name(), "emerald-na-euw-kr");
        let nowhere = Sample {
            regions: vec![],
            ..Sample::default()
        };
        assert!(nowhere.sanitized().is_whole());
    }
}
