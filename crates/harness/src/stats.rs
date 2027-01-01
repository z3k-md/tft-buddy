//! The stats, from the fixture's pack and 7,000 boards of a day's ranked games: whole lobbies, more
//! of them with the comps the browser opens on, so its numbers are real but say nothing of the game.

use std::cell::OnceCell;
use std::sync::Arc;

use buddy_link::{Boards, Builds, OverviewPack, StatsOverview, StatsPack, StatsStatus, holders};
use buddy_set::Catalog;

pub struct Stats {
    pub pack: StatsPack,
    catalog: Arc<Catalog>,
    /// Read when they're first asked: most tests never do.
    boards: OnceCell<Boards>,
}

impl Stats {
    pub fn new(catalog: Arc<Catalog>) -> Self {
        let pack = include_str!("../../link/tests/fixtures/stats.json");
        Self {
            pack: serde_json::from_str(pack).expect("the fixture's pack parses"),
            catalog,
            boards: OnceCell::new(),
        }
    }

    pub fn boards(&self) -> &Boards {
        self.boards.get_or_init(|| {
            let boards = include_bytes!("../fixtures/boards.bin");
            let comps = include_bytes!("../fixtures/comps.bin");
            Boards::from_files(boards, comps, self.catalog.clone())
                .expect("the fixture's boards can be read")
        })
    }

    pub fn overview(&self, now_ms: u64) -> StatsOverview {
        let builds = Builds::all(&self.pack);
        let mut held_by = holders(&builds, &self.pack.emblems);
        held_by.extend(self.boards().special_holders());
        let pack = OverviewPack::new(
            &self.pack,
            Builds::preferred(&builds),
            held_by,
            Some("fixture".into()),
            StatsStatus::Ready,
        );
        StatsOverview {
            status: StatsStatus::Ready,
            fetched_ms: Some(now_ms),
            pack: Some(pack),
        }
    }
}
