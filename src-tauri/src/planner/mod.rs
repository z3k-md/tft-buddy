//! The planner in the app: the plans and what the live match means for them, for the windows
//! (`buddy_planner::api` lists the commands and events).
//!
//! Rust is the only writer of plan state. Every applied edit is broadcast as `planner://state`
//! to every window, so no two windows disagree.

mod board;
pub mod commands;
mod marks;
mod shop_feed;
mod strip;
mod this_match;

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use buddy_planner::api::events;
use buddy_planner::{
    EditError, EditOutcome, Hex, PLANS_FILE, PendingWrite, PlanState, PlanStore, PlannerEditArgs,
    Team, Wanted,
};
use buddy_set::{Catalog, CollabGroups};
use tauri::{AppHandle, Emitter};

use crate::data::stats::Stats;
use crate::dev::star_log::StarLog;
use crate::locks::lock;
use crate::status::now_ms;
use board::Board;
use marks::Marks;
pub use shop_feed::ShopFeed;
use strip::Strip;
use this_match::{MATCH_FILE, ThisMatch};

/// Its locks are taken in the order they're listed: none while a later one is held.
pub struct Planner {
    app: AppHandle,
    catalog: Arc<Catalog>,
    /// Whole teams are placed by who holds items on its ranked boards.
    stats: Arc<Stats>,
    /// The set's Collab groups, when the bundled list fits the catalog.
    collab_groups: Option<CollabGroups>,
    /// Where [`MATCH_FILE`] is.
    match_path: PathBuf,
    store: Mutex<PlanStore>,
    this_match: Mutex<ThisMatch>,
    marks: Mutex<Marks>,
    strip: Mutex<Strip>,
    board: Board,
    /// Dev builds' star log.
    star_log: Option<Mutex<StarLog>>,
}

impl Planner {
    /// `dir`: where its files are. `star_log`: where to write the star log, if at all.
    pub fn start(
        app: AppHandle,
        catalog: Arc<Catalog>,
        stats: Arc<Stats>,
        dir: &Path,
        star_log: Option<PathBuf>,
    ) -> Arc<Self> {
        let match_path = dir.join(MATCH_FILE);
        let this_match = ThisMatch::resume(&match_path);
        let store = PlanStore::open(catalog.clone(), dir.join(PLANS_FILE), now_ms());
        let state = store.state();
        log::info!(
            "planner: {} plans, active \"{}\" ({} units), catalog set {} {}",
            state.saved.len(),
            state.active.name,
            state.active.units.len(),
            catalog.set,
            catalog.version
        );
        if let Some(e) = &state.error {
            log::warn!("planner: {e}");
        }
        let collab_groups = CollabGroups::for_catalog(&catalog);
        if collab_groups.is_none() {
            log::info!("planner: no Collab groups for set {}", catalog.set);
        }
        let planner = Arc::new(Self {
            app,
            catalog,
            stats,
            collab_groups,
            match_path,
            store: Mutex::new(store),
            this_match: Mutex::new(this_match),
            marks: Mutex::default(),
            strip: Mutex::default(),
            board: Board::default(),
            star_log: star_log.map(|path| Mutex::new(StarLog::new(path, now_ms()))),
        });
        planner.start_watchdog();
        planner
    }

    pub fn catalog(&self) -> &Arc<Catalog> {
        &self.catalog
    }

    pub fn state(&self) -> PlanState {
        lock(&self.store).state()
    }

    /// The champions to mark: the lit plans', less those ticked off this match.
    fn wanted(&self) -> Wanted {
        let lit = {
            let store = lock(&self.store);
            Wanted::lit(&store.lit(), store.revision())
        };
        lit.without(lock(&self.this_match).known.done())
    }

    /// Applies an edit, writes plans.json, then sends the state to every window.
    pub fn edit(&self, args: PlannerEditArgs) -> Result<EditOutcome, EditError> {
        let _span = buddy_perf::span("planner.edit");
        let team = lock(&self.store).team_of(&args.edit);
        // Goes through every ranked board, so not under the lock that the shop's marks wait on.
        let holders = team.map_or_else(Vec::new, |team| {
            self.stats.holders(&team.unit_ids, &team.bonus_traits)
        });
        let (outcome, state) =
            self.change(|store| store.edit(args.expected_revision, args.edit, &holders, now_ms()))?;
        Ok(EditOutcome { state, ..outcome })
    }

    /// Where a team would stand as a new board.
    fn arrange(&self, unit_ids: &[String]) -> Vec<Option<Hex>> {
        let team = Team {
            unit_ids,
            bonus_traits: &[],
            holders: &self.stats.holders(unit_ids, &[]),
        };
        buddy_planner::arrange(&self.catalog, &team)
    }

    /// Lights the plan that's up when none is, so turning the highlights on shows some.
    pub fn light_active_if_none(&self) {
        self.change_if(PlanStore::light_active_if_none);
    }

    /// Makes `change` to the plans, writes plans.json, then sends the state to every window and
    /// returns it, with the write's outcome unless another change came meanwhile. Called with no
    /// lock held: the write and the sending are off the store's too, so shop reads never wait on
    /// the disk.
    fn change<T, E>(
        &self,
        change: impl FnOnce(&mut PlanStore) -> Result<T, E>,
    ) -> Result<(T, PlanState), E> {
        let (made, state, pending) = {
            let mut store = lock(&self.store);
            let made = change(&mut store)?;
            (made, store.state(), store.pending_write())
        };
        let state = match self.write(pending) {
            Some(written) if written.revision == state.revision => written,
            _ => state,
        };
        let _ = self.app.emit(events::STATE, &state);
        Ok((made, state))
    }

    /// [`Planner::change`] for one that says whether it changed anything; `None` when it didn't.
    fn change_if(&self, change: impl FnOnce(&mut PlanStore) -> bool) -> Option<PlanState> {
        let made = self.change(|store| change(store).then_some(()).ok_or(()));
        made.ok().map(|((), state)| state)
    }

    /// Writes what isn't on disk yet (a write that failed, or one still running), at exit.
    pub fn flush(&self) {
        let pending = lock(&self.store).pending_write();
        self.write(pending);
        if lock(&self.store).pending_write().is_some() {
            log::warn!("planner: the last change couldn't be written to plans.json");
        }
    }

    /// Runs a write taken from the store, off its lock, and hands back the state with its
    /// outcome.
    fn write(&self, pending: Option<PendingWrite>) -> Option<PlanState> {
        let pending = pending?;
        let result = {
            let _span = buddy_perf::span("planner.write");
            pending.write()
        };
        let mut store = lock(&self.store);
        store.written(pending.revision(), result);
        Some(store.state())
    }
}
