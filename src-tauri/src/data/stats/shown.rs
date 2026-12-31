//! The pack in use with what's worked out from it, and the ranked boards that came with it.

use std::collections::BTreeMap;
use std::sync::Arc;

use buddy_link::{
    Boards, Builds, Cached, ExplorerFiles, Holders, Levels, Sample, StatsPack, holders,
};

use super::overview::{OverviewPack, StatsStatus};

pub struct Pack {
    pub cached: Cached<StatsPack>,
    /// [`Builds::preferred`] of it.
    preferred: BTreeMap<String, Vec<String>>,
    /// [`holders`] of it.
    held_by: Holders,
}

impl Pack {
    pub fn new(cached: Cached<StatsPack>) -> Self {
        Self {
            preferred: Builds::preferred(&cached.pack),
            held_by: holders(&cached.pack),
            cached,
        }
    }
}

/// Ranked boards in memory, and what they were read from.
pub struct Loaded {
    pub boards: Boards,
    files: ExplorerFiles,
    sample: Sample,
    /// [`Boards::special_holders`] of them.
    holders: Holders,
}

impl Loaded {
    pub fn new(files: ExplorerFiles, sample: Sample, boards: Boards) -> Self {
        // What Explorer opens on, kept from here: its first ask is the slow one.
        let _ = boards.table(&[], Levels::default());
        let _span = buddy_perf::span("stats.special_holders");
        Self {
            holders: boards.special_holders(),
            files,
            sample,
            boards,
        }
    }

    /// A name that changes when the boards do.
    fn name(&self) -> String {
        if self.sample.is_whole() {
            self.files.comps.clone()
        } else {
            format!("{} {}", self.files.comps, self.sample.name())
        }
    }
}

/// Cheap to clone, so nothing is worked out under a lock.
#[derive(Clone)]
pub struct Shown {
    pub pack: Arc<Pack>,
    /// The boards the pack names, or while they download those of the pack before it.
    pub boards: Option<Arc<Loaded>>,
    /// Why the last ones couldn't be fetched, until some are.
    pub boards_error: Option<String>,
}

impl Shown {
    pub fn new(pack: Pack) -> Self {
        Self {
            pack: Arc::new(pack),
            boards: None,
            boards_error: None,
        }
    }

    /// The files of the pack's boards, unless those are the ones in memory.
    pub fn files_wanted(&self) -> Option<&ExplorerFiles> {
        let files = self.pack.cached.pack.explorer.as_ref()?;
        let here = self.boards.as_ref().is_some_and(|b| b.files == *files);
        (!here).then_some(files)
    }

    /// How far along the pack's boards are.
    pub fn boards_status(&self) -> StatsStatus {
        let message = if self.pack.cached.pack.explorer.is_none() {
            "This catalog server has no ranked boards.".into()
        } else if self.files_wanted().is_none() {
            return StatsStatus::Ready;
        } else if let Some(e) = &self.boards_error {
            format!("Couldn't download the ranked boards: {e}")
        } else {
            return StatsStatus::Loading;
        };
        StatsStatus::Error { message }
    }

    pub fn overview(&self) -> OverviewPack {
        let pack = &self.pack.cached.pack;
        let mut held_by = self.pack.held_by.clone();
        if let Some(loaded) = &self.boards {
            held_by.extend(loaded.holders.clone());
        }
        OverviewPack {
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
            preferred: self.pack.preferred.clone(),
            held_by,
            emblems: pack.emblems.clone(),
            explorer_boards: self.boards.as_ref().map(|b| b.name()),
            explorer_status: self.boards_status(),
        }
    }
}
