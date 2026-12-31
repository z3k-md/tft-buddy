//! The planner host: the catalog, the plan store, the shop matcher, and the Tauri commands and
//! events the planner windows speak (`buddy_planner::api`).
//!
//! Rust is the only writer of plan state. Every applied edit is broadcast as `planner://state`
//! to every window, so no two windows disagree. Shop changes become `planner://marks` for
//! the overlay ([`marks`]), and the live match's units the plan strip and Snapshot ([`board`]).
//!
//! The shop's frames also say which champions have Collab this game (`buddy_planner::collab`: the
//! cards' trait lines against the set's known groups), and so do the panels the live match's state
//! tells of; it's sent as `planner://collab`.
//!
//! Ticks and Collab are forgotten when the match is over (`buddy_planner::this_match`), the units held
//! when the next one starts, and an empty plan becomes active when the last one is over and when a
//! new game process opens; the last game seen is kept in `MATCH_FILE` for the app's next
//! start. Frames come tagged with the game process they were captured from, and a read of an ended
//! capture never arrives (`crate::live::handoff`), so the last game's reads can't land in the next one's.

mod board;
mod marks;

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use buddy_match::{CollabSign, Latest, Sight};
use buddy_planner::api::events;
use buddy_planner::{
    BoardSeen, CollabPickArgs, CollabStatus, DoneArgs, EditError, EditErrorCode, EditOutcome, Hex,
    LastGame, Match, PLANS_FILE, PendingWrite, PlanState, PlanStore, PlannerEditArgs, Said,
    SnapshotOutcome, Team, Wanted,
};
use buddy_set::{Catalog, CollabGroups};
use tauri::{AppHandle, Emitter, Manager, State};

use crate::data::stats::Stats;
use crate::dev::star_log::StarLog;
use crate::locks::lock;
use crate::status::now_ms;
use board::{Board, Strip};
use marks::Marks;
pub use marks::MarksFeed;

/// The last game process seen and whether a match is under way in it ([`LastGame`]), beside
/// `plans.json`.
const MATCH_FILE: &str = "match-in-play";

pub struct Planner {
    app: AppHandle,
    catalog: Arc<Catalog>,
    /// Whole teams are placed by who holds items on its ranked boards.
    stats: Arc<Stats>,
    /// The set's Collab groups, when the bundled list fits the catalog.
    collab_groups: Option<CollabGroups>,
    store: Mutex<PlanStore>,
    /// This match's Collab and ticks. Taken after the store's lock, before the matcher's.
    this_match: Mutex<ThisMatch>,
    /// Where [`MATCH_FILE`] is.
    match_path: PathBuf,
    marks: Mutex<Marks>,
    /// The plan strip. Taken after the match's lock, and none is taken under it.
    strip: Mutex<Strip>,
    board: Board,
    /// Dev builds' star log; taken last of all the locks.
    star_log: Option<Mutex<StarLog>>,
}

#[derive(Default)]
struct ThisMatch {
    known: Match,
    /// The Collab status last sent as `planner://collab`.
    collab_sent: Option<CollabStatus>,
    /// The game [`MATCH_FILE`] has.
    on_disk: Option<LastGame>,
}

/// The champions to mark: the lit plans', less those ticked off this match.
fn wanted(store: &PlanStore, this_match: &Match) -> Wanted {
    Wanted::lit(&store.lit(), store.revision()).without(this_match.done())
}

/// When [`Planner::sync_collab`] sends.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Notify {
    Always,
    IfChanged,
}

impl Planner {
    /// `star_log`: where to write the star log, if at all.
    pub fn start(
        app: AppHandle,
        catalog: Arc<Catalog>,
        stats: Arc<Stats>,
        plans_path: PathBuf,
        star_log: Option<PathBuf>,
    ) -> Arc<Self> {
        let match_path = plans_path.with_file_name(MATCH_FILE);
        let on_disk = std::fs::read_to_string(&match_path)
            .ok()
            .and_then(|text| text.parse().ok());
        let this_match = ThisMatch {
            known: Match::resume(on_disk, now_ms()),
            collab_sent: None,
            on_disk,
        };
        let store = PlanStore::open(catalog.clone(), plans_path, now_ms());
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
            store: Mutex::new(store),
            this_match: Mutex::new(this_match),
            match_path,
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

    /// Writes what isn't on disk yet (a write that failed, or one still running), at exit.
    pub fn flush(&self) {
        let pending = lock(&self.store).pending_write();
        self.write(pending);
        if lock(&self.store).pending_write().is_some() {
            log::warn!("planner: the last change couldn't be written to plans.json");
        }
    }

    /// Applies an edit, writes plans.json, then sends the state to every window.
    pub fn edit(&self, args: PlannerEditArgs) -> Result<EditOutcome, EditError> {
        let _span = buddy_perf::span("planner.edit");
        let team = lock(&self.store).team_of(&args.edit);
        // Goes through every ranked board, so not under the lock that the shop's marks wait on.
        let holders = team.map_or_else(Vec::new, |team| {
            self.stats.holders(&team.unit_ids, &team.bonus_traits)
        });
        let (mut outcome, pending) = {
            let mut store = lock(&self.store);
            let outcome = store.edit(args.expected_revision, args.edit, &holders, now_ms())?;
            (outcome, store.pending_write())
        };
        outcome.state = self.publish(outcome.state, pending);
        Ok(outcome)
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
        let (state, pending) = {
            let mut store = lock(&self.store);
            if !store.light_active_if_none() {
                return;
            }
            (store.state(), store.pending_write())
        };
        self.publish(state, pending);
    }

    /// The game process the follow thread sees (`None`: no game window). A new one starts a new
    /// match at once, whether or not the shop is being read, so nothing the player set last game
    /// carries over and nothing set early in this one is forgotten at its first read.
    pub fn note_game(&self, game: Option<u32>) {
        {
            let mut this_match = lock(&self.this_match);
            if game.is_none() {
                this_match.known.no_game(now_ms());
            }
            if this_match.known.new_game(game) {
                self.match_began(&mut this_match, now_ms());
            }
        }
        self.follow_match();
    }

    /// Whether a match is under way: from its first shop until that has been gone a while.
    pub fn match_on(&self) -> bool {
        let last = lock(&self.this_match).known.last_game();
        last.is_some_and(|game| game.in_play)
    }

    /// Brings [`MATCH_FILE`] in step with the match, and makes an empty plan active once the
    /// active one's match is over or a new game process opened. Called with no lock held, after anything that may end a match.
    fn follow_match(&self) {
        let over = {
            let mut this_match = lock(&self.this_match);
            let last = this_match.known.last_game();
            if let Some(game) = last
                && last != this_match.on_disk
            {
                this_match.on_disk = last;
                self.write_match(game);
            }
            let over = this_match.known.take_over();
            if over {
                self.sync_collab(&mut this_match, Notify::IfChanged);
                self.send_done(&this_match.known);
            }
            over
        };
        if !over {
            return;
        }
        self.forget_board(now_ms());
        let (state, pending) = {
            let mut store = lock(&self.store);
            if !store.start_empty(now_ms()) {
                return;
            }
            (store.state(), store.pending_write())
        };
        log::info!(
            "planner: a match is over or a new game opened; \"{}\" is active",
            state.active.name
        );
        self.publish(state, pending);
    }

    fn write_match(&self, game: LastGame) {
        if let Err(e) = std::fs::write(&self.match_path, game.to_string()) {
            log::warn!("planner: couldn't update {MATCH_FILE}: {e}");
        }
    }

    /// The last match was just forgotten: the windows hear so, and the strip, the board Snapshot
    /// copies and the star log start over.
    fn match_began(&self, this_match: &mut ThisMatch, t_ms: u64) {
        this_match.known.began(t_ms);
        self.sync_collab(this_match, Notify::IfChanged);
        self.send_done(&this_match.known);
        lock(&self.strip).holding.clear();
        self.forget_board(t_ms);
        if let Some(log) = &self.star_log {
            lock(log).new_match(t_ms);
        }
    }

    /// The champions the player ticked off this match.
    pub fn done(&self) -> Vec<String> {
        lock(&self.this_match)
            .known
            .done()
            .iter()
            .cloned()
            .collect()
    }

    /// Ticks a champion off, or takes the tick back. The next shop read, moments away, has the
    /// marks to match.
    pub fn set_done(&self, args: DoneArgs) -> Vec<String> {
        let this_match = &mut lock(&self.this_match).known;
        let known = self.catalog.unit(&args.unit_id).is_some();
        if known && this_match.done().contains(&args.unit_id) != args.done {
            log::info!(
                "planner: {} ticked {}",
                args.unit_id,
                if args.done { "off" } else { "back on" }
            );
            if let Some(log) = &self.star_log {
                lock(log).tick(&args.unit_id, args.done, now_ms());
            }
            this_match.say(Said::Done(args));
        }
        self.send_done(this_match)
    }

    /// Sends `planner://done`, and returns it, and shows it on the plan strip. Called with the match's lock held, as
    /// [`Planner::sync_collab`] is.
    fn send_done(&self, this_match: &Match) -> Vec<String> {
        let done: Vec<String> = this_match.done().iter().cloned().collect();
        let _ = self.app.emit(events::DONE, &done);
        self.tick_strip(this_match.done());
        done
    }

    /// What's seen of the live match, for the plan strip, Snapshot, the Collab badge and the star log.
    /// `show_strip`: the strip may show now.
    pub fn sight(&self, sight: Sight<'_>, show_strip: bool) {
        crate::windows::collab_badge::match_on(matches!(sight, Sight::Match(_)));
        let state = match sight {
            Sight::Match(state) => state,
            Sight::Loading => {
                self.loading();
                return self.hide_strip();
            }
            Sight::Nothing => return self.hide_strip(),
        };
        if let Some(level) = &state.level {
            crate::windows::collab_badge::dock_seen(level.as_of_ms);
        }
        self.sync_strip(state, show_strip);
        self.sync_board(state);
        self.note_collab(&state.collab);
        let Some(log) = &self.star_log else { return };
        let _span = buddy_perf::span("star_log.state");
        let wanted = {
            let store = lock(&self.store);
            let this_match = lock(&self.this_match);
            wanted(&store, &this_match.known)
        };
        lock(log).state(state, &wanted, now_ms());
    }

    /// A match's loading screen is up: everything of the last one goes now, not at the first shop,
    /// and so does a blank board left up beside a comp.
    fn loading(&self) {
        {
            let mut this_match = lock(&self.this_match);
            let now = now_ms();
            if !this_match.known.loading(now) {
                return;
            }
            log::info!("planner: a new match is loading");
            self.match_began(&mut this_match, now);
        }
        self.follow_match();
        // With the planner open, the player may be about to fill it.
        if !crate::windows::panel::is_open() {
            self.leave_unused();
        }
    }

    fn leave_unused(&self) {
        let (state, pending) = {
            let mut store = lock(&self.store);
            if !store.leave_unused() {
                return;
            }
            (store.state(), store.pending_write())
        };
        log::info!(
            "planner: an unused board closed; \"{}\" is active",
            state.active.name
        );
        self.publish(state, pending);
    }

    /// Takes what the game's own panels have told of Collab.
    fn note_collab(&self, signs: &[Latest<CollabSign>]) {
        let Some(groups) = &self.collab_groups else {
            return;
        };
        let mut this_match = lock(&self.this_match);
        let known = &mut this_match.known;
        let mut changed = false;
        for Latest { value, as_of_ms } in signs {
            changed |= match value {
                CollabSign::Everyone(ids) => groups
                    .groups
                    .iter()
                    .position(|group| group == ids)
                    .is_some_and(|group| known.note_collab_tooltip(group, *as_of_ms)),
                CollabSign::Unit { unit_id, has } => {
                    known.note_collab_panel(groups, unit_id, *has, *as_of_ms)
                }
            };
        }
        if changed {
            self.sync_collab(&mut this_match, Notify::IfChanged);
        }
    }

    /// Where this game's Collab group stands; `None` when the set has no known groups.
    pub fn collab(&self) -> Option<CollabStatus> {
        let groups = self.collab_groups.as_ref()?;
        Some(lock(&self.this_match).known.collab(groups, &self.catalog))
    }

    /// Picks this game's Collab group, or (`None`) goes back to what the game shows.
    pub fn pick_collab(&self, args: CollabPickArgs) -> Option<CollabStatus> {
        let mut this_match = lock(&self.this_match);
        this_match.known.say(Said::Collab(args.group));
        self.sync_collab(&mut this_match, Notify::Always)
    }

    /// Sends `planner://collab` (always, or only when it changed since the last send), and
    /// returns it. Called with the match's lock held, so the windows get the statuses in the
    /// order they were made: an older one never lands after a newer.
    fn sync_collab(&self, this_match: &mut ThisMatch, when: Notify) -> Option<CollabStatus> {
        let groups = self.collab_groups.as_ref()?;
        let status = this_match.known.collab(groups, &self.catalog);
        if when == Notify::IfChanged && this_match.collab_sent.as_ref() == Some(&status) {
            return Some(status);
        }
        // What the game has shown, each time it changes: the log says why a group was settled.
        log::info!(
            "planner: Collab group {:?}, told {:?} ({} left, {} against); with {:?}; without {:?}",
            status.group,
            status.told,
            status.left.len(),
            status.against,
            status.seen,
            status.ruled_out
        );
        this_match.collab_sent = Some(status.clone());
        let _ = self.app.emit(events::COLLAB, &status);
        crate::windows::collab_badge::group(&self.app, &status, &self.catalog);
        Some(status)
    }

    /// Writes a change to plans.json, then sends the state it made to every window and returns it:
    /// with the write's outcome, unless another change came meanwhile. Called with no lock held, so
    /// shop reads never wait on the disk.
    fn publish(&self, state: PlanState, pending: Option<PendingWrite>) -> PlanState {
        let state = match self.write(pending) {
            Some(written) if written.revision == state.revision => written,
            _ => state,
        };
        let _ = self.app.emit(events::STATE, &state);
        state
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

// ---------------------------------------------------------------------------------------------
// Commands

#[tauri::command(rename_all = "snake_case")]
pub fn planner_state(planner: State<'_, Arc<Planner>>) -> PlanState {
    planner.state()
}

/// Async, so the write to plans.json (a few ms) never runs on the main thread.
#[tauri::command(rename_all = "snake_case")]
pub async fn planner_edit(
    planner: State<'_, Arc<Planner>>,
    args: PlannerEditArgs,
) -> Result<EditOutcome, EditError> {
    planner.edit(args)
}

#[tauri::command(rename_all = "snake_case")]
pub fn planner_collab(planner: State<'_, Arc<Planner>>) -> Option<CollabStatus> {
    planner.collab()
}

#[tauri::command(rename_all = "snake_case")]
pub fn planner_collab_pick(
    planner: State<'_, Arc<Planner>>,
    args: CollabPickArgs,
) -> Option<CollabStatus> {
    planner.pick_collab(args)
}

#[tauri::command(rename_all = "snake_case")]
pub fn planner_done_list(planner: State<'_, Arc<Planner>>) -> Vec<String> {
    planner.done()
}

#[tauri::command(rename_all = "snake_case")]
pub fn planner_done(planner: State<'_, Arc<Planner>>, args: DoneArgs) -> Vec<String> {
    planner.set_done(args)
}

#[tauri::command(rename_all = "snake_case")]
pub fn planner_board(planner: State<'_, Arc<Planner>>) -> BoardSeen {
    planner.board()
}

/// Waits on a thread of its own, as the board may take a moment to stand still.
#[tauri::command(rename_all = "snake_case")]
pub async fn planner_snapshot(
    planner: State<'_, Arc<Planner>>,
) -> Result<SnapshotOutcome, EditError> {
    let planner = planner.inner().clone();
    tauri::async_runtime::spawn_blocking(move || planner.snapshot())
        .await
        .unwrap_or_else(|e| Err(EditError::new(EditErrorCode::NoKnownUnits, e.to_string())))
}

#[tauri::command(rename_all = "snake_case")]
pub fn planner_catalog(planner: State<'_, Arc<Planner>>) -> Catalog {
    (**planner.catalog()).clone()
}

/// Where each of these teams would stand as a new board, by its place in the list.
#[tauri::command(rename_all = "snake_case")]
pub async fn planner_arrange(
    planner: State<'_, Arc<Planner>>,
    teams: Vec<Vec<String>>,
) -> Result<Vec<Vec<Option<Hex>>>, String> {
    let _span = buddy_perf::span("planner.arrange");
    Ok(teams.iter().map(|team| planner.arrange(team)).collect())
}

#[tauri::command(rename_all = "snake_case")]
pub fn planner_close(app: AppHandle) {
    crate::windows::panel::close_and_refocus(&app);
}

/// The floating button was clicked: open the panel, or close it.
#[tauri::command(rename_all = "snake_case")]
pub fn planner_toggle(app: AppHandle) {
    crate::windows::panel::toggle(&app);
}

/// A double-click on the panel's header: forget where it was dragged and put it back over the
/// board.
#[tauri::command(rename_all = "snake_case")]
pub fn planner_reset_spot(app: AppHandle) {
    crate::windows::panel::reset_spot(&app);
}

pub fn plans_path(app: &AppHandle) -> tauri::Result<PathBuf> {
    Ok(app.path().app_config_dir()?.join(PLANS_FILE))
}
