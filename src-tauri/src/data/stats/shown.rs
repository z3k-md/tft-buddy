//! The pack in use with what's worked out from it, and the ranked boards that came with it.

use std::collections::BTreeMap;
use std::sync::Arc;

use buddy_link::{
    Boards, Builds, Cached, ExplorerFiles, Holders, Levels, OverviewPack, Sample, StatsPack,
    StatsStatus, holders,
};

pub struct Pack {
    pub cached: Cached<StatsPack>,
    /// [`Builds::preferred`] of it.
    preferred: BTreeMap<String, Vec<String>>,
    /// [`holders`] of it.
    held_by: Holders,
}

impl Pack {
    pub fn new(cached: Cached<StatsPack>) -> Self {
        let builds = Builds::all(&cached.pack);
        Self {
            preferred: Builds::preferred(&builds),
            held_by: holders(&builds, &cached.pack.emblems),
            cached,
        }
    }
}

/// Ranked boards in memory, and what they were read from.
pub struct Loaded {
    pub boards: Boards,
    /// The one that named them.
    pack: Arc<Pack>,
    files: ExplorerFiles,
    sample: Sample,
    /// [`Boards::special_holders`] of them.
    holders: Holders,
}

impl Loaded {
    pub fn new(pack: Arc<Pack>, files: ExplorerFiles, sample: Sample, boards: Boards) -> Self {
        // What Explorer opens on, kept from here: its first ask is the slow one.
        let _ = boards.table(&[], Levels::default());
        let _span = buddy_perf::span("stats.special_holders");
        Self {
            holders: boards.special_holders(),
            pack,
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
    /// Why the pack's couldn't be fetched, until they are.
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

    /// Shows a newer pack. The boards of the one before stay until its own are here, if it names any.
    pub fn take(&mut self, pack: Pack) {
        let files = &pack.cached.pack.explorer;
        if *files != self.pack.cached.pack.explorer {
            self.boards_error = None;
        }
        if files.is_none() {
            self.boards = None;
        }
        self.pack = Arc::new(pack);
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
        let mut held_by = self.pack.held_by.clone();
        if let Some(loaded) = &self.boards {
            held_by.extend(loaded.holders.clone());
        }
        let mut overview = OverviewPack::new(
            &self.pack.cached.pack,
            self.pack.preferred.clone(),
            held_by,
            self.boards.as_ref().map(|b| b.name()),
            self.boards_status(),
        );
        // A comp's key is good for one pack and its boards: while those of the pack before answer,
        // so do its comps.
        if let (Some(loaded), Some(_)) = (&self.boards, self.files_wanted()) {
            let theirs = &loaded.pack.cached.pack;
            overview.comps = theirs.comps.clone();
            overview.emblems = theirs.emblems.clone();
        }
        overview
    }
}
