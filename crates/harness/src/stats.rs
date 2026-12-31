//! The stats, from the fixture's pack and 7,000 boards of a day's ranked games: whole lobbies, more
//! of them with the comps the browser opens on, so its numbers are real but say nothing of the game.

use std::cell::OnceCell;
use std::sync::Arc;

use buddy_link::{Boards, Builds, StatsPack, holders};
use buddy_planner::Team;
use buddy_set::Catalog;
use serde_json::{Value, json};

/// The items of a full build.
const FULL_BUILD: usize = 3;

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

    /// `stats_overview`'s pack: what the server sent, and what the app works out from it.
    pub fn overview(&self) -> Value {
        let mut held_by = holders(&self.pack);
        held_by.extend(self.boards().special_holders());
        let mut pack = json!(self.pack);
        pack["preferred"] = json!(Builds::preferred(&self.pack));
        pack["held_by"] = json!(held_by);
        pack["explorer_boards"] = json!("fixture");
        pack["explorer_status"] = json!({ "kind": "ready" });
        pack
    }

    /// Who of a team has a full build on them.
    pub fn holders(&self, team: &Team) -> Vec<String> {
        let found = self.boards().breakdown(&team.unit_ids, &team.bonus_traits);
        let units = found.into_iter().flat_map(|b| b.units);
        units
            .filter(|u| u.item_ids.len() >= FULL_BUILD)
            .map(|u| u.unit_id)
            .collect()
    }
}
