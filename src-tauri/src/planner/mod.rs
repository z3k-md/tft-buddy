//! The planner in the running app: it saves the plans, tells them what happens in the match, and
//! tells the windows what changed.
//!
//! Rust is the only writer of plan state. Every applied edit is broadcast as `planner://state`
//! to every window, so no two windows disagree.

mod board;
pub mod commands;
mod marks;
mod news;
mod shop_feed;
mod strip;
mod this_match;

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};

use buddy_planner::{
    Disk, EditError, EditOutcome, Hex, PLANS_FILE, PlanState, PlanStore, PlannerEditArgs,
    PlansFile, Team, Wanted, arrange,
};
use buddy_set::Catalog;
use buddy_system::now_ms;
use tauri::AppHandle;

use crate::data::stats::Stats;
use crate::dev::star_log::StarLog;
use crate::locks::lock;
use crate::threads;
use board::Board;
use marks::Marks;
pub use marks::SentMarks;
use news::{News, Tell};
pub use shop_feed::ShopFeed;
use strip::Strip;
use this_match::{MatchFile, ThisMatch};

/// Its locks are taken in the order they're listed: none while a later one is held.
pub struct Planner {
    tell: Tell,
    catalog: Arc<Catalog>,
    /// Whole teams are placed by who holds items on its ranked boards.
    stats: Arc<Stats>,
    disk: Disk,
    match_file: Mutex<MatchFile>,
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
        let tell = news::to_windows(app, catalog.clone());
        let planner = Arc::new(Self::new(tell, catalog, stats, dir, star_log));
        planner.start_watchdog();
        planner
    }

    fn new(
        tell: Tell,
        catalog: Arc<Catalog>,
        stats: Arc<Stats>,
        dir: &Path,
        star_log: Option<PathBuf>,
    ) -> Self {
        let match_file = MatchFile::open(dir.join(MatchFile::NAME));
        let this_match = ThisMatch::resume(catalog.clone(), match_file.on_disk);
        let (store, disk) = Disk::open(catalog.clone(), dir.join(PLANS_FILE), now_ms());
        let state = store.state();
        log::info!(
            "planner: {} plans, active \"{}\" ({} units), catalog set {} {}",
            state.plans.len(),
            state.active.name,
            state.active.units.len(),
            catalog.set,
            catalog.version
        );
        if let Some(e) = &state.error {
            log::warn!("planner: {e}");
        }
        if this_match.known.collab().is_none() {
            log::info!("planner: no Collab groups for set {}", catalog.set);
        }
        Self {
            tell,
            catalog,
            stats,
            disk,
            match_file: Mutex::new(match_file),
            store: Mutex::new(store),
            this_match: Mutex::new(this_match),
            marks: Mutex::default(),
            strip: Mutex::default(),
            board: Board::default(),
            star_log: star_log.map(|path| Mutex::new(StarLog::new(path, now_ms()))),
        }
    }

    pub fn catalog(&self) -> &Arc<Catalog> {
        &self.catalog
    }

    pub fn state(&self) -> PlanState {
        lock(&self.store).state()
    }

    /// The champions to mark: the lit plans', less those ticked off this match.
    fn wanted(&self) -> Wanted {
        let lit = lock(&self.store).lit();
        Wanted::lit(lit).without(lock(&self.this_match).known.done())
    }

    /// Applies an edit, writes plans.json, then sends the state to every window.
    pub fn edit(&self, args: PlannerEditArgs) -> Result<EditOutcome, EditError> {
        let _span = buddy_perf::span("planner.edit");
        let edit = lock(&self.store).prepare(args);
        // Goes through every ranked board, so not under the lock that the shop's marks wait on.
        let edit = edit.held_by(|team| self.holders(team));
        let (report, state) = self.change(|store| store.edit(edit, now_ms()))?;
        Ok(EditOutcome { state, report })
    }

    /// Where a team would stand as a new board.
    fn arrange(&self, unit_ids: Vec<String>) -> Vec<Option<Hex>> {
        arrange(&self.catalog, unit_ids, |team| self.holders(team))
    }

    fn holders(&self, team: &Team) -> Vec<String> {
        self.stats.holders(&team.unit_ids, &team.bonus_traits)
    }

    /// Lights the plan that's up when none is, so turning the shop marks on shows some. On a thread
    /// of its own: the switch is thrown on the main one, which mustn't wait for the disk.
    pub fn light_active_if_none(self: &Arc<Self>) {
        let planner = self.clone();
        threads::spawn("buddy-light", "lighting the plan", move || {
            planner.change_if(PlanStore::light_active_if_none);
        });
    }

    /// Makes `change` to the plans and [publishes](Planner::publish) it. Called with no lock held.
    fn change<T, E>(
        &self,
        change: impl FnOnce(&mut PlanStore) -> Result<T, E>,
    ) -> Result<(T, PlanState), E> {
        let mut store = lock(&self.store);
        let made = change(&mut store)?;
        Ok((made, self.publish(store)))
    }

    /// [`Planner::change`] for one that says whether it changed anything; `None` when it didn't.
    fn change_if(&self, change: impl FnOnce(&mut PlanStore) -> bool) -> Option<PlanState> {
        let mut store = lock(&self.store);
        if !change(&mut store) {
            return None;
        }
        Some(self.publish(store))
    }

    /// Writes changed plans to plans.json, then sends the state to every window and returns it,
    /// with the write's outcome unless another change came meanwhile. The store is unlocked first,
    /// so shop reads never wait on the disk.
    fn publish(&self, store: MutexGuard<'_, PlanStore>) -> PlanState {
        let (state, unsaved) = (store.state(), store.unsaved());
        drop(store);
        let state = match self.write(unsaved) {
            Some(written) if written.revision == state.revision => written,
            _ => state,
        };
        (self.tell)(News::State(&state));
        state
    }

    /// Writes what isn't on disk yet (a write that failed or is still running, the shop's latest
    /// time), at exit.
    pub fn flush(&self) {
        self.keep_game(MatchFile::write);
        let unsaved = lock(&self.store).unsaved();
        if self.write(unsaved).is_some_and(|state| state.dirty) {
            log::warn!("planner: the last change couldn't be written to plans.json");
        }
    }

    /// Writes plans.json with the store's lock free, and hands back the state with the outcome.
    fn write(&self, unsaved: Option<PlansFile>) -> Option<PlanState> {
        let file = unsaved?;
        let result = {
            let _span = buddy_perf::span("planner.write");
            self.disk.write(&file)
        };
        let mut store = lock(&self.store);
        store.written(file.revision, result);
        Some(store.state())
    }
}

#[cfg(test)]
mod tests;
