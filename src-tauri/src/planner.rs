//! The planner host: the catalog, the plan store, the shop matcher, and the Tauri commands and
//! events the planner windows speak (`buddy_planner::api`).
//!
//! Rust is the only writer of plan state. Every applied edit is broadcast as `planner://state`
//! to every window, so no two windows disagree. Shop changes become `planner://marks` for
//! the overlay. A watchdog clears the marks when reads stop arriving.
//!
//! Each frame marks the champions the plan wants (`buddy_planner::Wanted`): every one in it, less
//! those the player ticked off this match (a marked card's tick box, `crate::ticks`), which every
//! window hears of as `planner://done`.
//!
//! The same frames say which champions have Collab this game (`buddy_planner::collab`: the
//! cards' trait lines against the set's known groups), sent as `planner://collab`.
//!
//! The live match's units (`crate::live_match`) go beside the active plan as the plan strip
//! (`buddy_planner::strip`), sent to its window (`crate::strip`) as `planner://strip`, and the last
//! board they stood on this match is what Snapshot copies into a plan
//! (`buddy_planner::snapshot`), once it stands still; `planner://board` says whether there is one.
//!
//! Ticks, Collab and the units held are forgotten when the next match starts
//! (`buddy_planner::this_match`), and an empty plan becomes active when the last one is over and
//! when a new game process opens; the last game seen is kept in `MATCH_FILE` for the app's next
//! start. Frames come tagged with the game process they were captured from, and a read of an ended
//! capture never arrives (`crate::service`), so the last game's reads can't land in the next one's.

use std::path::PathBuf;
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use buddy_match::{MatchState, Spot};
use buddy_planner::api::events;
use buddy_planner::{
    BoardNow, BoardSeen, Catalog, CollabGroups, CollabPickArgs, CollabStatus, DoneArgs, EditError,
    EditErrorCode, EditOutcome, FieldedUnit, HeldUnit, Hex, Holding, LastBoard, LastGame, MarkHold,
    Match, PLANS_FILE, PendingWrite, PlanState, PlanStore, PlanStrip, PlannerEditArgs, Said,
    ShopFrame, ShopMarks, ShopMatcher, ShopNames, SnapshotOutcome, ToCopy, Wanted,
};
use buddy_vision::shop::ShopRead;
use tauri::{AppHandle, Emitter, Manager, State};

use crate::locks::{lock, wait};
use crate::service::{FrameInfo, ShopSink};
use crate::star_log::StarLog;
use crate::status::{Shared, now_ms};
use crate::threads;

/// Refresh unchanged marks well within their 250 ms lifetime without waking the webview on
/// every capture. Changes always go out immediately.
const REFRESH_MS: u64 = 100;
/// How often an unchanged strip is sent again, so an overlay page that loaded late catches up.
const STRIP_REFRESH_MS: u64 = 2_000;
/// How recently the board must have been seen to say what the player has.
const BOARD_FRESH_MS: u64 = 1_000;

/// How long Snapshot waits for a board that's changing to stand still.
const STILL_WITHIN: Duration = Duration::from_secs(2);

/// The last game process seen and whether a match is under way in it ([`LastGame`]), beside
/// `plans.json`.
const MATCH_FILE: &str = "match-in-play";

pub struct Planner {
    app: AppHandle,
    catalog: Arc<Catalog>,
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

/// The reader, watchdog and Settings send under the same lock, in decision order.
#[derive(Default)]
struct Marks {
    matcher: ShopMatcher,
    hold: MarkHold,
    sent: Option<ShopMarks>,
}

impl Marks {
    fn for_frame(
        &mut self,
        frame: &ShopFrame,
        wanted: &Wanted,
        marks_on: bool,
        superseded: bool,
        now: u64,
    ) -> Option<ShopMarks> {
        if !marks_on {
            self.hold.clear();
            return Some(ShopMarks::none(now));
        }
        // A newer capture is waiting. Let its signatures verify the names first.
        if superseded {
            return None;
        }
        let fresh = self.matcher.accept(wanted, frame, now)?;
        Some(self.hold.apply(wanted, frame, fresh, now))
    }

    fn needs_send(&self, next: &ShopMarks) -> bool {
        let Some(sent) = &self.sent else {
            return !next.marks.is_empty();
        };
        next.marks != sent.marks
            || next.expires_ms < sent.expires_ms
            || next.expires_ms - sent.expires_ms >= REFRESH_MS
    }
}

/// What the player has, and the strip last sent.
#[derive(Default)]
struct Strip {
    holding: Holding,
    sent: PlanStrip,
    sent_ms: u64,
}

impl Strip {
    /// Whether `next` should go out now: it changed, or the one showing is due again.
    fn needs_send(&self, next: &PlanStrip, now: u64) -> bool {
        *next != self.sent
            || !next.units.is_empty() && now.saturating_sub(self.sent_ms) >= STRIP_REFRESH_MS
    }
}

/// The board Snapshot copies.
#[derive(Default)]
struct Board {
    /// Taken after the match's lock, and none is taken under it.
    last: Mutex<LastBoard>,
    /// The live match was heard from.
    heard: Condvar,
}

impl Board {
    /// Takes the board there is now. Returns what the windows are to hear, if anything.
    fn see(&self, now: BoardNow) -> Option<BoardSeen> {
        let mut last = lock(&self.last);
        let changed = last.see(now);
        self.heard.notify_all();
        changed.then(|| last.seen())
    }

    /// The board to copy: at once in a fight, else when it stands still, or as it is `within` that
    /// long.
    fn to_copy(&self, within: Duration) -> ToCopy {
        let until = Instant::now() + within;
        let mut last = lock(&self.last);
        loop {
            let to_copy = last.to_copy(now_ms());
            let left = until.saturating_duration_since(Instant::now());
            if !to_copy.changing || left.is_zero() {
                return to_copy;
            }
            last = wait(&self.heard, last, left);
        }
    }
}

/// The board `state` shows, as Snapshot follows it.
fn board_now(state: &MatchState) -> BoardNow {
    BoardNow {
        run: state.id,
        round: state.stage.map(|s| (s.value.stage, s.value.round)),
        units: state.units.as_ref().map(|known| {
            let units = known.value.iter().filter_map(fielded).collect();
            (units, known.as_of_ms)
        }),
    }
}

/// The unit as Snapshot copies it, `None` on the bench. The reader counts hexes as the planner
/// does: rows from the middle of the board, columns from the left.
fn fielded(unit: &buddy_match::Unit) -> Option<FieldedUnit> {
    let Spot::Hex { row, column } = unit.spot else {
        return None;
    };
    Some(FieldedUnit {
        unit_id: unit.unit_id.clone(),
        hex: Hex { row, col: column },
    })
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
        catalog: Catalog,
        plans_path: PathBuf,
        star_log: Option<PathBuf>,
    ) -> Arc<Self> {
        let catalog = Arc::new(catalog);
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

    /// Applies an edit, writes plans.json, then sends the state to every window. The write runs
    /// off the store's lock, so shop reads never wait on the disk.
    pub fn edit(&self, args: PlannerEditArgs) -> Result<EditOutcome, EditError> {
        let _span = buddy_perf::span("planner.edit");
        let (mut outcome, pending) = {
            let mut store = lock(&self.store);
            let outcome = store.edit(args.expected_revision, args.edit, now_ms())?;
            (outcome, store.pending_write())
        };
        if let Some(state) = self.write(pending)
            && state.revision == outcome.state.revision
        {
            outcome.state = state;
        }
        let _ = self.app.emit(events::STATE, &outcome.state);
        Ok(outcome)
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
            this_match.known.take_board_over()
        };
        if !over {
            return;
        }
        self.forget_board(now_ms());
        let (mut state, pending) = {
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
        if let Some(written) = self.write(pending)
            && written.revision == state.revision
        {
            state = written;
        }
        let _ = self.app.emit(events::STATE, &state);
    }

    fn write_match(&self, game: LastGame) {
        if let Err(e) = std::fs::write(&self.match_path, game.to_string()) {
            log::warn!("planner: couldn't update {MATCH_FILE}: {e}");
        }
    }

    /// The last match was just forgotten: the windows hear so, and the strip, the board Snapshot
    /// copies and the star log start over.
    fn match_began(&self, this_match: &mut ThisMatch, t_ms: u64) {
        self.sync_collab(this_match, Notify::IfChanged);
        self.send_done(&this_match.known);
        lock(&self.strip).holding.clear();
        self.forget_board(t_ms);
        if let Some(log) = &self.star_log {
            lock(log).new_match(t_ms);
        }
    }

    /// The match is over, and so is the board Snapshot copies: none seen before `t_ms` is this one's.
    fn forget_board(&self, t_ms: u64) {
        if lock(&self.board.last).forget(t_ms) {
            let _ = self.app.emit(events::BOARD, BoardSeen::default());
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

    /// Sends `planner://done`, and returns it. Called with the match's lock held, as
    /// [`Planner::sync_collab`] is.
    fn send_done(&self, this_match: &Match) -> Vec<String> {
        let done: Vec<String> = this_match.done().iter().cloned().collect();
        let _ = self.app.emit(events::DONE, &done);
        done
    }

    /// What's known of the live match, for the plan strip, Snapshot and the star log; `None` while
    /// there's no match. `show_strip`: the strip may show now.
    pub fn match_state(&self, state: Option<&MatchState>, show_strip: bool) {
        let Some(state) = state else {
            return self.hide_strip();
        };
        self.sync_strip(state, show_strip);
        self.sync_board(state);
        let Some(log) = &self.star_log else { return };
        let _span = buddy_perf::span("star_log.state");
        let wanted = {
            let store = lock(&self.store);
            let this_match = lock(&self.this_match);
            Wanted::all(store.active(), store.revision()).without(this_match.known.done())
        };
        lock(log).state(state, &wanted, now_ms());
    }

    /// Notes the units on the player's board, and shows the plan beside them or hides the strip.
    fn sync_strip(&self, state: &MatchState, show: bool) {
        let _span = buddy_perf::span("strip.sync");
        let now = now_ms();
        let plan = show.then(|| lock(&self.store).active().clone());
        let mut strip = lock(&self.strip);
        if let Some(known) = &state.units
            && let Some(units) = known.since(now.saturating_sub(BOARD_FRESH_MS))
        {
            let units = units.iter().map(|u| HeldUnit {
                unit_id: u.unit_id.as_deref(),
                star: u.star,
            });
            strip.holding.board(units, known.as_of_ms);
        }
        let next = plan.map_or_else(PlanStrip::default, |plan| {
            PlanStrip::of(&plan, &self.catalog, &strip.holding)
        });
        self.send_strip(&mut strip, next, now);
    }

    /// Keeps the board Snapshot copies up to date, and tells the windows when its size changes.
    fn sync_board(&self, state: &MatchState) {
        if let Some(seen) = self.board.see(board_now(state)) {
            let _ = self.app.emit(events::BOARD, seen);
        }
    }

    /// The board Snapshot would copy.
    pub fn board(&self) -> BoardSeen {
        lock(&self.board.last).seen()
    }

    /// Copies the last board seen this match into the plan "My board" and makes it active. Blocks for
    /// up to [`STILL_WITHIN`] while the board is changing.
    pub fn snapshot(&self) -> Result<SnapshotOutcome, EditError> {
        let _span = buddy_perf::span("planner.snapshot");
        let ToCopy {
            units,
            round,
            changing,
        } = self.board.to_copy(STILL_WITHIN);
        if units.is_empty() {
            return Err(EditError::new(
                EditErrorCode::NoKnownUnits,
                "No board seen yet this match",
            ));
        }
        let (copied, mut state, pending) = {
            let mut store = lock(&self.store);
            let copied = store.snapshot(&units, now_ms())?;
            (copied, store.state(), store.pending_write())
        };
        log::info!(
            "planner: snapshot of {}{}: {copied:?}",
            round.as_deref().unwrap_or("?"),
            if changing { ", still changing" } else { "" }
        );
        if let Some(written) = self.write(pending)
            && written.revision == state.revision
        {
            state = written;
        }
        let _ = self.app.emit(events::STATE, &state);
        Ok(SnapshotOutcome {
            state,
            added: copied.added,
            unread: copied.unread,
            extra: copied.extra,
            round,
            changing,
        })
    }

    fn hide_strip(&self) {
        self.send_strip(&mut lock(&self.strip), PlanStrip::default(), now_ms());
    }

    fn send_strip(&self, strip: &mut Strip, next: PlanStrip, now: u64) {
        if !strip.needs_send(&next, now) {
            return;
        }
        let _ = self.app.emit_to(crate::strip::LABEL, events::STRIP, &next);
        crate::strip::units(next.units.len());
        strip.sent = next;
        strip.sent_ms = now;
    }

    /// Where this game's Collab group stands; `None` when the set has no known groups.
    pub fn collab(&self) -> Option<CollabStatus> {
        let groups = self.collab_groups.as_ref()?;
        Some(lock(&self.this_match).known.collab(groups, &self.catalog))
    }

    /// Picks this game's Collab group, or (`None`) goes back to what the shop shows.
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
        // What the shop has shown, each time it changes: the log says why a group was settled.
        log::info!(
            "planner: Collab group {:?} ({} left, {} against); with {:?}; without {:?}",
            status.group,
            status.left.len(),
            status.against,
            status.seen,
            status.ruled_out
        );
        this_match.collab_sent = Some(status.clone());
        let _ = self.app.emit(events::COLLAB, &status);
        Some(status)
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

    /// Matches one shop frame against the active plan's marked champions, and sends the marks
    /// to the overlay.
    fn shop_frame(&self, frame: &ShopFrame, marks_on: bool, info: FrameInfo) {
        let wanted = {
            let store = lock(&self.store);
            let mut this_match = lock(&self.this_match);
            let new_game = this_match.known.new_game(Some(info.run.pid));
            let away_ms = this_match.known.shop_read(frame);
            if let Some(ms) = away_ms {
                log::info!("planner: a new match (the shop was away {}s)", ms / 1000);
            }
            if new_game || away_ms.is_some() {
                // The cleared status first, so the windows see the new match start empty.
                self.match_began(&mut this_match, frame.t_ms);
            }
            // The status is worked out again only when the evidence changed.
            if let Some(groups) = &self.collab_groups
                && this_match.known.note_collab(groups, &self.catalog, frame)
            {
                self.sync_collab(&mut this_match, Notify::IfChanged);
            }
            let wanted =
                Wanted::all(store.active(), store.revision()).without(this_match.known.done());
            drop(this_match);
            if let Some(log) = &self.star_log {
                let _span = buddy_perf::span("star_log.shop");
                lock(log).shop(frame);
            }
            wanted
        };
        // The match and star log above need even a read overtaken by a newer frame.
        {
            let mut marks = lock(&self.marks);
            let next = marks.for_frame(frame, &wanted, marks_on, info.superseded, now_ms());
            if let Some(next) = next {
                self.send_marks(&mut marks, next, Some(frame.t_ms));
            }
        }
        self.follow_match();
    }

    fn send_marks(&self, marks: &mut Marks, next: ShopMarks, captured: Option<u64>) {
        if !marks.needs_send(&next) {
            return;
        }
        let _span = buddy_perf::span("marks.send");
        let _ = self
            .app
            .emit_to(crate::overlay::LABEL, events::MARKS, &next);
        if let Some(at) = captured
            && marks.sent.as_ref().is_none_or(|s| s.marks != next.marks)
        {
            let took = Duration::from_millis(now_ms().saturating_sub(at));
            buddy_perf::took("marks.capture_to_sent", "", took);
            log::debug!(
                "shop: capture to marks sent {} ms ({} marks)",
                now_ms().saturating_sub(at),
                next.marks.len()
            );
        }
        crate::ticks::marks(&self.app, &next);
        marks.sent = (!next.marks.is_empty()).then_some(next);
    }

    /// Clears the overlay's marks now (marks turned off, reads stopped).
    pub fn clear_marks(&self) {
        let mut marks = lock(&self.marks);
        marks.hold.clear();
        self.send_marks(&mut marks, ShopMarks::none(now_ms()), None);
    }

    fn start_watchdog(self: &Arc<Self>) {
        let planner = Arc::downgrade(self);
        threads::spawn("buddy-marks-watchdog", "the marks watchdog", move || {
            loop {
                std::thread::sleep(Duration::from_millis(100));
                let Some(planner) = planner.upgrade() else {
                    return;
                };
                let mut marks = lock(&planner.marks);
                let now = now_ms();
                if marks.sent.as_ref().is_some_and(|s| now > s.expires_ms) {
                    marks.hold.clear();
                    planner.send_marks(&mut marks, ShopMarks::none(now), None);
                }
            }
        });
    }
}

/// The capture service's sink: shop reads become frames, ordered by epoch and seq.
pub struct MarksFeed {
    planner: Arc<Planner>,
    shared: Arc<Shared>,
    names: ShopNames,
    keys: FrameKeys,
}

/// The `(epoch, seq)` of each frame the feed sends: each run of capture, and each client size
/// within one, is a new epoch, its reads counted from 0, so the [`ShopMatcher`] takes a run that
/// follows a restart or a resize.
#[derive(Debug, Default)]
struct FrameKeys {
    epoch: u64,
    seq: u64,
    /// The run under way, and its frames' size: the next read of the same continues it.
    running: Option<(u64, (u32, u32))>,
}

impl FrameKeys {
    fn next(&mut self, frame: &FrameInfo) -> (u64, u64) {
        let run = (frame.run.generation, frame.size);
        if self.running == Some(run) {
            self.seq += 1;
        } else {
            self.epoch += 1;
            self.seq = 0;
            self.running = Some(run);
        }
        (self.epoch, self.seq)
    }

    /// Capture stopped or restarted: the next read starts a new run.
    fn restart(&mut self) {
        self.running = None;
    }
}

impl MarksFeed {
    pub fn new(planner: Arc<Planner>, shared: Arc<Shared>) -> Self {
        let names = ShopNames::new(planner.catalog());
        Self {
            planner,
            shared,
            names,
            keys: FrameKeys::default(),
        }
    }
}

impl ShopSink for MarksFeed {
    fn changed(&mut self, changed: [bool; buddy_planner::SHOP_SLOTS], t_ms: u64) {
        let mut marks = lock(&self.planner.marks);
        if let Some(next) = marks.hold.invalidate(changed, t_ms) {
            self.planner.send_marks(&mut marks, next, Some(t_ms));
        }
    }

    fn read(&mut self, read: &ShopRead, info: FrameInfo) {
        let _span = buddy_perf::span("marks");
        let (epoch, seq) = self.keys.next(&info);
        let frame = {
            let _span = buddy_perf::span("marks.names");
            crate::shop::frame(&self.names, read, epoch, seq, info.t_ms)
        };
        let settings = self.shared.settings();
        // Marks while the game is in front or the planner panel is open over it; none while
        // alt-tabbed. The window as it is now; the game the frame came from, as it was then.
        let game_seen = self.shared.game().is_some_and(|g| {
            g.pid == info.run.pid
                && !g.minimized
                && (g.foreground || crate::windows::panel_over_game())
        });
        self.planner
            .shop_frame(&frame, settings.shop_marks && game_seen, info);
    }

    fn restart(&mut self) {
        self.keys.restart();
        self.planner.clear_marks();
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

#[tauri::command(rename_all = "snake_case")]
pub fn planner_close(app: AppHandle) {
    crate::windows::close_panel(&app, true);
}

/// The floating button was clicked: open the panel, or close it.
#[tauri::command(rename_all = "snake_case")]
pub fn planner_toggle(app: AppHandle) {
    crate::windows::toggle_panel(&app);
}

/// A double-click on the panel's header: forget where it was dragged and put it back over the
/// board.
#[tauri::command(rename_all = "snake_case")]
pub fn planner_reset_spot(app: AppHandle) {
    crate::windows::reset_panel_spot(&app);
}

pub fn plans_path(app: &AppHandle) -> tauri::Result<PathBuf> {
    Ok(app.path().app_config_dir()?.join(PLANS_FILE))
}

#[cfg(test)]
mod tests {
    use buddy_planner::{NormRect, ShopSlot, SlotKind};

    use super::*;

    /// A shop of five Jinx cards.
    fn jinx_shop((epoch, seq): (u64, u64), t_ms: u64) -> ShopFrame {
        ShopFrame {
            epoch,
            seq,
            t_ms,
            visible: true,
            slots: std::array::from_fn(|i| ShopSlot {
                kind: SlotKind::Resolved,
                candidate_ids: vec!["DA_Jinx19".into()],
                confidence: 1.0,
                changed: false,
                rect: NormRect {
                    x: 0.25 + i as f32 * 0.1,
                    y: 0.86,
                    w: 0.09,
                    h: 0.12,
                },
                traits: None,
                confirmed: false,
            }),
        }
    }

    fn wants_jinx() -> Wanted {
        Wanted::all(
            &buddy_planner::Plan {
                id: "p1".into(),
                name: "P".into(),
                source: buddy_planner::PlanSource::Mine,
                saved: true,
                units: vec![buddy_planner::PlanUnit::new("DA_Jinx19", None)],
                summons: vec![],
                bonus_traits: vec![],
                updated_ms: 0,
                schema: buddy_planner::PLAN_SCHEMA,
            },
            1,
        )
    }

    #[test]
    fn marks_skip_overtaken_reads_and_only_throttle_unchanged_refreshes() {
        let wanted = wants_jinx();
        let mut marks = Marks::default();
        assert!(
            marks
                .for_frame(&jinx_shop((1, 0), 1000), &wanted, true, true, 1020)
                .is_none()
        );
        let mut next = marks
            .for_frame(&jinx_shop((1, 0), 1017), &wanted, true, false, 1021)
            .unwrap();
        assert!(marks.needs_send(&next));
        marks.sent = Some(next.clone());
        next.expires_ms += 17;
        assert!(!marks.needs_send(&next));
        next.expires_ms += REFRESH_MS;
        assert!(marks.needs_send(&next));
        next.expires_ms -= REFRESH_MS;
        next.marks.pop();
        assert!(marks.needs_send(&next));
        assert!(marks.needs_send(&ShopMarks::none(1034)));
    }

    #[test]
    fn the_strip_goes_out_when_it_changes_and_now_and_then_while_it_shows() {
        let shown = PlanStrip {
            units: vec![buddy_planner::StripUnit {
                unit_id: "DA_Jinx19".into(),
                name: "Jinx".into(),
                cost: 1,
                star: None,
            }],
        };
        let hidden = PlanStrip::default();
        let mut strip = Strip::default();
        assert!(!strip.needs_send(&hidden, 10_000), "hidden from the start");
        assert!(strip.needs_send(&shown, 10_000));
        strip.sent = shown.clone();
        strip.sent_ms = 10_000;
        assert!(!strip.needs_send(&shown, 10_200));
        assert!(strip.needs_send(&shown, 10_000 + STRIP_REFRESH_MS));
        assert!(strip.needs_send(&hidden, 10_200));
    }

    #[test]
    fn snapshot_follows_the_units_on_their_hexes_and_not_the_bench() {
        use buddy_match::{Latest, Stage, Unit};
        let unit = |id: &str, spot| Unit {
            unit_id: Some(id.into()),
            star: Some(1),
            spot,
        };
        let d7 = Spot::Hex { row: 3, column: 6 };
        let state = MatchState {
            id: 4,
            stage: Some(Latest {
                value: Stage { stage: 3, round: 2 },
                as_of_ms: 900,
            }),
            units: Some(Latest {
                value: vec![unit("DA_Olaf19", Spot::Bench(0)), unit("DA_Jinx19", d7)],
                as_of_ms: 1_000,
            }),
            ..MatchState::default()
        };
        let jinx = FieldedUnit {
            unit_id: Some("DA_Jinx19".into()),
            hex: Hex { row: 3, col: 6 },
        };
        assert_eq!(
            board_now(&state),
            BoardNow {
                run: 4,
                round: Some((3, 2)),
                units: Some((vec![jinx], 1_000)),
            }
        );
        assert_eq!(board_now(&MatchState::default()), BoardNow::default());
    }

    #[test]
    fn a_snapshot_waits_for_the_board_to_stand_still() {
        let shown = |as_of_ms| BoardNow {
            run: 1,
            round: Some((3, 2)),
            units: Some((
                vec![FieldedUnit {
                    unit_id: Some("DA_Jinx19".into()),
                    hex: Hex { row: 3, col: 6 },
                }],
                as_of_ms,
            )),
        };
        let board = Board::default();
        let long = Duration::from_secs(30);
        assert!(!board.to_copy(long).changing, "there's none to wait for");
        let start = now_ms();
        assert_eq!(board.see(shown(start)), Some(BoardSeen { units: 1 }));
        assert!(board.to_copy(Duration::ZERO).changing);
        std::thread::scope(|s| {
            let copied = s.spawn(|| board.to_copy(long));
            for t in 1..=4 {
                assert_eq!(board.see(shown(start + 300 * t)), None);
            }
            assert!(!copied.join().unwrap().changing);
        });
    }

    #[test]
    fn a_capture_restart_starts_a_run_the_matcher_takes() {
        let wanted = wants_jinx();
        let mut matcher = ShopMatcher::new();
        let mut keys = FrameKeys::default();
        let info = |generation: u64, size: (u32, u32)| FrameInfo {
            run: crate::service::Run { generation, pid: 7 },
            t_ms: 0,
            size,
            superseded: false,
        };
        let mut send = |keys: &mut FrameKeys, at: FrameInfo| {
            let key = keys.next(&at);
            let taken = matcher.accept(&wanted, &jinx_shop(key, 0), 0);
            (key, taken.is_some())
        };
        let big = (3440, 1440);
        assert_eq!(send(&mut keys, info(1, big)), ((1, 0), true));
        assert_eq!(send(&mut keys, info(1, big)), ((1, 1), true));
        // Without a new epoch the next run's frames would be older than these, and dropped.
        keys.restart();
        assert_eq!(send(&mut keys, info(1, big)), ((2, 0), true));
        assert_eq!(send(&mut keys, info(1, big)), ((2, 1), true));
        // A new run, even with no restart between (a late one), or a resize: a new epoch.
        assert_eq!(send(&mut keys, info(2, big)), ((3, 0), true));
        assert_eq!(send(&mut keys, info(2, (1920, 1080))), ((4, 0), true));
        assert_eq!(send(&mut keys, info(2, (1920, 1080))), ((4, 1), true));
    }
}
