//! [`PlanStore`]: the plans, the reducer over [`PlanEdit`], undo, and `plans.json`.
//!
//! # `plans.json`
//!
//! A [`PlansFile`]: the format version, the revision, the id counter, the active plan's id and
//! every plan in list order. An applied edit leaves the store dirty; the caller takes its
//! [`PendingWrite`], runs it off its lock and reports back with [`PlanStore::written`]. Writes
//! land one at a time, never an older one over a newer. Each:
//!
//! 1. the new contents go to `plans.json.tmp`, which is flushed to disk (`sync_all`);
//! 2. the current `plans.json`, when it is a good copy, is renamed to `plans.json.bak`;
//! 3. `plans.json.tmp` is renamed to `plans.json`.
//!
//! So `plans.json.bak` is the state before the last edit, and a crash at any point leaves a
//! readable file. When a write fails the store keeps going in memory with `dirty: true` and an
//! `error` line, and the next pending write tries again.
//!
//! # Opening
//!
//! [`PlanStore::open`] never fails:
//!
//! - `plans.json` parses: it is loaded and repaired ([`crate::plan`]).
//! - `plans.json` is damaged (or from a newer TFT Buddy): it is copied to
//!   `plans.json.damaged`, `plans.json.bak` is loaded instead, and `error` says so; with no good
//!   `.bak` either, the store starts with one empty plan. The damaged file never becomes the
//!   `.bak`, so the last good copy survives the next write.
//! - `plans.json` is missing but `plans.json.bak` exists (a crash between the two renames): the
//!   `.bak` is loaded.
//! - Neither exists: the store starts with one empty plan.
//!
//! Whenever the store didn't come from a good `plans.json`, it writes one at once.

use std::collections::VecDeque;
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};

use crate::board::{
    Occupancy, Repair, auto_place, edit_name, place_unplaced, repair_plan, sync_summons, tidy_bonus,
};
use crate::catalog::{Catalog, is_dummy};
use crate::edit::{AddCompReport, EditError, EditErrorCode, EditOutcome, EditReport, PlanEdit};
use crate::plan::{
    MAX_COPIES, PLAN_SCHEMA, Plan, PlanSource, PlanState, PlanSummary, PlanSummon, PlanUnit,
};
use crate::snapshot::{BOARD_PLAN, Copied, FieldedUnit};
use crate::team_code;

/// The plans file's name, in the app's data folder.
pub const PLANS_FILE: &str = "plans.json";
/// The version of [`PlansFile`]. A file with a higher one is treated as damaged (kept aside,
/// never overwritten in place).
pub const PLANS_FORMAT: u32 = 1;
/// How many edits [`PlanEdit::Undo`] can take back.
pub const UNDO_DEPTH: usize = 100;

/// What a new plan is called when nobody names it. Up to 0.1.0 a number could follow.
const NEW_PLAN: &str = "New board";
/// What [`NEW_PLAN`] was up to 0.1.0. Plans still called that are renamed on load.
const OLD_NEW_PLAN: &str = "New plan";

/// What `plans.json` holds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlansFile {
    /// [`PLANS_FORMAT`].
    pub format: u32,
    /// [`PlanState::revision`].
    pub revision: u64,
    /// The counter new plan ids are made from, so an id is never reused.
    pub next_id: u64,
    pub active_id: String,
    /// In list order; each plan's own `schema` versions its JSON.
    pub plans: Vec<Plan>,
}

/// The plans and everything that changes them. The Tauri shell holds one behind a mutex, calls
/// [`PlanStore::edit`] for `planner_edit`, and sends [`PlanStore::state`] to the UI.
#[derive(Debug)]
pub struct PlanStore {
    catalog: Arc<Catalog>,
    path: PathBuf,
    plans: Vec<Plan>,
    /// Index of the active plan in `plans`.
    active: usize,
    revision: u64,
    next_id: u64,
    /// The active plan's board before each undoable edit, newest last.
    undo: VecDeque<Board>,
    dirty: bool,
    /// The newest revision a write reported on ([`PlanStore::written`]).
    reported: u64,
    /// The newest revision written this session, shared with every [`PendingWrite`] and held
    /// while one writes, so writes land one at a time.
    on_disk: Arc<Mutex<Option<u64>>>,
    /// `plans.json` on disk is a good copy, so it may become the `.bak`.
    disk_good: bool,
    /// About loading; stays for the session.
    load_error: Option<String>,
    /// About the last failed write; cleared by the next good one.
    write_error: Option<String>,
}

/// A plan's board: its units, summons and +1 traits.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Board {
    units: Vec<PlanUnit>,
    summons: Vec<PlanSummon>,
    bonus: Vec<String>,
}

impl Board {
    fn of(plan: &Plan) -> Board {
        Board {
            units: plan.units.clone(),
            summons: plan.summons.clone(),
            bonus: plan.bonus_traits.clone(),
        }
    }

    fn put(self, plan: &mut Plan) {
        plan.units = self.units;
        plan.summons = self.summons;
        plan.bonus_traits = self.bonus;
    }
}

/// `path` with `ext` appended to its file name: `plans.json` → `plans.json.bak`.
fn sibling(path: &Path, ext: &str) -> PathBuf {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(ext);
    path.with_file_name(name)
}

/// Reads a plans file: `Ok(None)` when it doesn't exist, `Err` when it can't be read or parsed.
fn read_file(path: &Path) -> Result<Option<PlansFile>, String> {
    let text = match fs::read_to_string(path) {
        Ok(t) => t,
        // Neither does it when a file stands where its folder goes, which Unix says apart.
        Err(e)
            if matches!(
                e.kind(),
                io::ErrorKind::NotFound | io::ErrorKind::NotADirectory
            ) =>
        {
            return Ok(None);
        }
        Err(e) => return Err(e.to_string()),
    };
    let file: PlansFile = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    if file.format > PLANS_FORMAT {
        return Err(format!("format {} is from a newer TFT Buddy", file.format));
    }
    Ok(Some(file))
}

/// Adds an auto-placed unit to a new plan and brings its summons in step.
fn add_unit(catalog: &Catalog, plan: &mut Plan, unit_id: &str) {
    let hex = auto_place(catalog, &plan.units, &plan.summons, unit_id);
    plan.units.push(PlanUnit::new(unit_id, hex));
    sync_summons(catalog, &plan.units, &plan.bonus_traits, &mut plan.summons);
}

fn check_index(units: &[PlanUnit], index: usize) -> Result<(), EditError> {
    if index < units.len() {
        Ok(())
    } else {
        Err(EditError::new(
            EditErrorCode::BadIndex,
            format!("No unit at index {index}"),
        ))
    }
}

fn hex_error(code: EditErrorCode) -> EditError {
    match code {
        EditErrorCode::Occupied => EditError::new(code, "Another unit stands there"),
        _ => EditError::new(code, "The unit doesn't fit there"),
    }
}

impl PlanStore {
    /// Opens the store at `plans_path` (the app's `plans.json`), as the [module docs](self)
    /// describe. Never fails; problems show in
    /// [`PlanState::error`].
    pub fn open(catalog: Arc<Catalog>, plans_path: PathBuf, now_ms: u64) -> PlanStore {
        let bak = sibling(&plans_path, ".bak");
        let mut dropped = Repair::default();

        let (file, disk_good, load_error) = match read_file(&plans_path) {
            Ok(Some(f)) => (Some(f), true, None),
            // A crash between the two renames leaves only the .bak.
            Ok(None) => (read_file(&bak).ok().flatten(), false, None),
            Err(e) => {
                let _ = fs::copy(&plans_path, sibling(&plans_path, ".damaged"));
                match read_file(&bak) {
                    Ok(Some(f)) => (
                        Some(f),
                        false,
                        Some(format!(
                            "plans.json was damaged ({e}); restored the last good copy"
                        )),
                    ),
                    _ => (
                        None,
                        false,
                        Some(format!(
                            "plans.json was damaged ({e}) and no good copy was found; started over (the damaged file is kept as plans.json.damaged)"
                        )),
                    ),
                }
            }
        };

        let (plans, active_id, revision, next_id) = match file {
            Some(f) => (f.plans, Some(f.active_id), f.revision, f.next_id),
            None => (Vec::new(), None, 0, 0),
        };

        let mut store = PlanStore {
            catalog,
            path: plans_path,
            plans: Vec::new(),
            active: 0,
            revision,
            next_id,
            undo: VecDeque::new(),
            dirty: false,
            reported: revision,
            on_disk: Arc::default(),
            disk_good,
            load_error,
            write_error: None,
        };
        for mut plan in plans {
            let r = repair_plan(&store.catalog, &mut plan);
            dropped.unknown.extend(r.unknown);
            dropped.extra += r.extra;
            if is_default_name(&plan.name, OLD_NEW_PLAN) {
                plan.name = plan.name.replacen(OLD_NEW_PLAN, NEW_PLAN, 1);
            }
            // A blank board an older version numbered is only the next match's.
            if is_empty(&plan) && is_default_name(&plan.name, NEW_PLAN) {
                plan.name = NEW_PLAN.to_owned();
                plan.saved = false;
            }
            if plan.id.is_empty() || store.plans.iter().any(|p| p.id == plan.id) {
                plan.id = store.new_id(now_ms);
            }
            store.plans.push(plan);
        }
        if store.plans.is_empty() {
            let plan = store.empty_plan(NEW_PLAN.to_owned(), now_ms);
            store.plans.push(plan);
        }
        store.active = active_id
            .and_then(|id| store.plans.iter().position(|p| p.id == id))
            .unwrap_or(0);
        store.drop_empty();
        let mut notes = Vec::new();
        if !dropped.unknown.is_empty() {
            let n = dropped.unknown.len();
            let units = if n == 1 { "unit" } else { "units" };
            notes.push(format!(
                "Dropped {n} {units} not in Set {} from your plans",
                store.catalog.set
            ));
        }
        if dropped.extra > 0 {
            let n = dropped.extra;
            let copies = if n == 1 { "copy" } else { "copies" };
            notes.push(format!(
                "Dropped {n} extra {copies}: a plan holds at most {MAX_COPIES} of a champion"
            ));
        }
        if !notes.is_empty() {
            let note = notes.join(". ");
            store.load_error = Some(match store.load_error.take() {
                Some(e) => format!("{e}. {note}"),
                None => note,
            });
        }
        if !store.disk_good {
            store.dirty = true;
            if let Some(pending) = store.pending_write() {
                let result = pending.write();
                store.written(pending.revision(), result);
            }
        }
        store
    }

    /// Everything the UI renders. Cheap: a clone of the active plan and the summaries.
    pub fn state(&self) -> PlanState {
        let active = self.active();
        PlanState {
            revision: self.revision,
            active: active.clone(),
            saved: self.plans.iter().map(summary).collect(),
            dirty: self.dirty,
            error: self.write_error.clone().or_else(|| self.load_error.clone()),
            can_undo: !self.undo.is_empty(),
            team_code: team_code::export(&self.catalog, active),
        }
    }

    /// The active plan.
    pub fn active(&self) -> &Plan {
        &self.plans[self.active]
    }

    /// Every plan, in list order.
    pub fn plans(&self) -> &[Plan] {
        &self.plans
    }

    /// [`PlanState::revision`].
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// Applies an edit made against `expected_revision` and returns the new state, `dirty` until
    /// its [`PlanStore::pending_write`] is reported written; or refuses it, changing nothing. See
    /// [`PlanEdit`] for each edit's rules and [`EditErrorCode`] for the refusals.
    pub fn edit(
        &mut self,
        expected_revision: u64,
        edit: PlanEdit,
        now_ms: u64,
    ) -> Result<EditOutcome, EditError> {
        if expected_revision != self.revision {
            return Err(EditError::new(
                EditErrorCode::StaleRevision,
                format!(
                    "The plans changed (revision {} is now {})",
                    expected_revision, self.revision
                ),
            ));
        }
        let report = self.apply(edit, now_ms)?;
        self.drop_empty();
        self.revision += 1;
        self.dirty = true;
        Ok(EditOutcome {
            state: self.state(),
            report,
        })
    }

    /// Makes a blank "New board" active, for a new match or game, and drops every plan the player
    /// didn't save ([`Plan::saved`]). Counts as an edit; returns whether anything changed (not when
    /// a blank board is already active and every other plan is saved).
    pub fn start_empty(&mut self, now_ms: u64) -> bool {
        let active = self.active();
        let blank = is_empty(active) && !active.saved && active.name == NEW_PLAN;
        // A board that was cleared can still come back with undo.
        let fresh = blank && self.undo.is_empty();
        if fresh && self.plans.iter().filter(|p| !p.saved).count() == 1 {
            return false;
        }
        if !fresh {
            let plan = self.empty_plan(NEW_PLAN.to_owned(), now_ms);
            self.push_active(plan);
        }
        self.keep(|p| p.saved && !p.units.is_empty());
        self.revision += 1;
        self.dirty = true;
        true
    }

    /// Copies the player's board into the plan [`BOARD_PLAN`], in place of what it held, and makes
    /// it active: each champion on its own hex, a summon its traits bring on the one it stands on.
    /// One undoable step; counts as an edit. Refused, changing nothing, when it knows no
    /// champion there.
    pub fn snapshot(&mut self, board: &[FieldedUnit], now_ms: u64) -> Result<Copied, EditError> {
        let mut units: Vec<PlanUnit> = Vec::new();
        let mut summons = Vec::new();
        let mut copied = Copied::default();
        for u in board {
            let id = u.unit_id.as_deref().unwrap_or_default();
            if is_dummy(id) {
                continue;
            }
            if self.catalog.summon(id).is_some() {
                summons.push(PlanSummon {
                    summon_id: id.to_owned(),
                    hex: Some(u.hex),
                });
                continue;
            }
            if self.catalog.unit(id).is_none() {
                copied.unread += 1;
                continue;
            }
            if units.iter().filter(|p| p.unit_id == id).count() >= MAX_COPIES {
                copied.extra += 1;
                continue;
            }
            // Two units share a hex while one is dragged over the other: the second is
            // auto-placed.
            let free = Occupancy::of(&units, &[]).check(u.hex).is_ok();
            units.push(PlanUnit::new(id, free.then_some(u.hex)));
        }
        if units.is_empty() {
            let why = if copied.unread == 0 {
                "No champions on your board"
            } else {
                "Couldn't read the units on your board"
            };
            return Err(EditError::new(EditErrorCode::NoKnownUnits, why));
        }
        copied.added = units.len();
        match self
            .plans
            .iter()
            .position(|p| !p.saved && p.name == BOARD_PLAN)
        {
            Some(i) if i == self.active => {}
            Some(i) => {
                self.active = i;
                self.undo.clear();
            }
            None => {
                let plan = self.empty_plan(BOARD_PLAN.to_owned(), now_ms);
                self.push_active(plan);
            }
        }
        self.board(now_ms, |_, plan| {
            *plan = Board {
                units,
                summons,
                bonus: Vec::new(),
            };
            Ok(())
        })?;
        self.drop_empty();
        self.revision += 1;
        self.dirty = true;
        Ok(copied)
    }

    fn apply(&mut self, edit: PlanEdit, now_ms: u64) -> Result<Option<EditReport>, EditError> {
        match edit {
            PlanEdit::Add { unit_id, hex } => {
                self.board(now_ms, |c, Board { units, summons, .. }| {
                    let Some(cu) = c.unit(&unit_id) else {
                        return Err(EditError::new(
                            EditErrorCode::UnknownUnit,
                            format!("No unit {unit_id} in Set {}", c.set),
                        ));
                    };
                    if units.iter().filter(|u| u.unit_id == unit_id).count() >= MAX_COPIES {
                        return Err(EditError::new(
                            EditErrorCode::TooManyCopies,
                            format!("Cannot add a third {}", cu.name),
                        ));
                    }
                    let hex = match hex {
                        Some(h) => {
                            // A unit standing where it lands steps aside: `board` auto-places it.
                            let there = units.iter().position(|u| u.hex == Some(h));
                            Occupancy::of(units, there.as_slice())
                                .check(h)
                                .map_err(hex_error)?;
                            if let Some(i) = there {
                                units[i].hex = None;
                            }
                            Some(h)
                        }
                        None => auto_place(c, units, summons, &unit_id),
                    };
                    units.push(PlanUnit::new(unit_id, hex));
                    Ok(())
                })
            }
            PlanEdit::Remove { index } => self.board(now_ms, |_, Board { units, .. }| {
                check_index(units, index)?;
                units.remove(index);
                Ok(())
            }),
            PlanEdit::Place { index, hex } => self.board(now_ms, |_, Board { units, .. }| {
                check_index(units, index)?;
                Occupancy::of(units, &[index])
                    .check(hex)
                    .map_err(hex_error)?;
                units[index].hex = Some(hex);
                Ok(())
            }),
            PlanEdit::Swap { a, b } => self.board(now_ms, |_, Board { units, .. }| {
                check_index(units, a)?;
                check_index(units, b)?;
                if a == b {
                    return Err(EditError::new(
                        EditErrorCode::BadIndex,
                        "Can't swap a unit with itself",
                    ));
                }
                let (ha, hb) = (units[a].hex, units[b].hex);
                let mut occ = Occupancy::of(units, &[a, b]);
                for h in [hb, ha].into_iter().flatten() {
                    occ.check(h).map_err(hex_error)?;
                    occ.take(h);
                }
                units[a].hex = hb;
                units[b].hex = ha;
                Ok(())
            }),
            PlanEdit::PlaceSummon { index, hex } => {
                self.board(now_ms, |_, Board { units, summons, .. }| {
                    if index >= summons.len() {
                        return Err(EditError::new(
                            EditErrorCode::BadIndex,
                            format!("No summon at index {index}"),
                        ));
                    }
                    let others: Vec<PlanSummon> = summons
                        .iter()
                        .enumerate()
                        .filter(|&(i, _)| i != index)
                        .map(|(_, s)| s.clone())
                        .collect();
                    Occupancy::of(units, &[])
                        .with_summons(&others)
                        .check(hex)
                        .map_err(hex_error)?;
                    summons[index].hex = Some(hex);
                    Ok(())
                })
            }
            PlanEdit::AdjustBonus { trait_id, add } => {
                self.board(now_ms, |c, Board { bonus, .. }| {
                    let Some(t) = c.trait_(&trait_id) else {
                        return Err(EditError::new(
                            EditErrorCode::UnknownTrait,
                            format!("No trait {trait_id} in Set {}", c.set),
                        ));
                    };
                    if !c.has_emblem(&t.id) {
                        return Err(EditError::new(
                            EditErrorCode::UnknownTrait,
                            format!("{} has no emblem", t.name),
                        ));
                    }
                    if add {
                        bonus.push(trait_id);
                        tidy_bonus(c, bonus);
                    } else if let Some(i) = bonus.iter().position(|b| *b == trait_id) {
                        bonus.remove(i);
                    }
                    Ok(())
                })
            }
            PlanEdit::Clear => self.board(now_ms, |_, Board { units, bonus, .. }| {
                units.clear();
                bonus.clear();
                Ok(())
            }),
            PlanEdit::Undo => {
                let Some(board) = self.undo.pop_back() else {
                    return Err(EditError::new(
                        EditErrorCode::NothingToUndo,
                        "Nothing to undo",
                    ));
                };
                let plan = &mut self.plans[self.active];
                board.put(plan);
                plan.updated_ms = now_ms;
                Ok(None)
            }
            PlanEdit::New { name } => {
                let saved = name.is_some();
                let name = name_or(name, NEW_PLAN)?;
                let plan = Plan {
                    saved,
                    ..self.empty_plan(name, now_ms)
                };
                self.push_active(plan);
                Ok(None)
            }
            PlanEdit::SaveAs { name } => {
                let name = valid_name(&name)?;
                if self.active().saved {
                    let mut copy = self.active().clone();
                    copy.id = self.new_id(now_ms);
                    self.push_active(copy);
                }
                let plan = &mut self.plans[self.active];
                plan.name = name;
                plan.saved = true;
                plan.updated_ms = now_ms;
                Ok(None)
            }
            PlanEdit::Load { plan_id } => {
                let i = self.find(&plan_id)?;
                if i != self.active {
                    self.active = i;
                    self.undo.clear();
                }
                Ok(None)
            }
            PlanEdit::Rename { plan_id, name } => {
                let i = self.find(&plan_id)?;
                let name = valid_name(&name)?;
                let plan = &mut self.plans[i];
                plan.saved = true;
                if plan.name != name {
                    plan.name = name;
                    plan.updated_ms = now_ms;
                }
                Ok(None)
            }
            PlanEdit::Delete { plan_id } => {
                let i = self.find(&plan_id)?;
                self.plans.remove(i);
                if self.plans.is_empty() {
                    let plan = self.empty_plan(NEW_PLAN.to_owned(), now_ms);
                    self.plans.push(plan);
                    self.active = 0;
                    self.undo.clear();
                } else if i == self.active {
                    self.active = i.min(self.plans.len() - 1);
                    self.undo.clear();
                } else if i < self.active {
                    self.active -= 1;
                }
                Ok(None)
            }
            PlanEdit::Import { code, name } => {
                let report = team_code::import(&self.catalog, &code)?;
                let name = name_or(name, "Imported")?;
                let mut plan = self.empty_plan(name, now_ms);
                for unit_id in &report.added {
                    add_unit(&self.catalog, &mut plan, unit_id);
                }
                self.push_active(plan);
                Ok(Some(EditReport::Import(report)))
            }
            PlanEdit::AddComp {
                name,
                unit_ids,
                bonus_traits,
            } => {
                let name = name_or(name, "Comp")?;
                let mut plan = self.empty_plan(name, now_ms);
                plan.bonus_traits = bonus_traits;
                tidy_bonus(&self.catalog, &mut plan.bonus_traits);
                let mut report = AddCompReport {
                    added: Vec::new(),
                    skipped: Vec::new(),
                };
                for unit_id in unit_ids {
                    let copies = plan.units.iter().filter(|u| u.unit_id == unit_id).count();
                    if self.catalog.unit(&unit_id).is_none() || copies >= MAX_COPIES {
                        report.skipped.push(unit_id);
                        continue;
                    }
                    add_unit(&self.catalog, &mut plan, &unit_id);
                    report.added.push(unit_id);
                }
                if report.added.is_empty() {
                    return Err(EditError::new(
                        EditErrorCode::NoKnownUnits,
                        "None of the comp's champions are in this set",
                    ));
                }
                self.push_active(plan);
                Ok(Some(EditReport::AddComp(report)))
            }
        }
    }

    /// Runs an undoable edit on a copy of the active plan's board (units, summons, +1 traits),
    /// places any unit left without a hex where one now fits, brings its summons in step,
    /// and keeps the result only if the edit succeeds. An edit that changes nothing is still
    /// applied (and bumps the revision) but leaves no undo step and doesn't touch `updated_ms`.
    fn board(
        &mut self,
        now_ms: u64,
        f: impl FnOnce(&Catalog, &mut Board) -> Result<(), EditError>,
    ) -> Result<Option<EditReport>, EditError> {
        let before = Board::of(&self.plans[self.active]);
        let mut after = before.clone();
        f(&self.catalog, &mut after)?;
        place_unplaced(&self.catalog, &mut after.units, &after.summons);
        sync_summons(
            &self.catalog,
            &after.units,
            &after.bonus,
            &mut after.summons,
        );
        if after != before {
            let plan = &mut self.plans[self.active];
            after.put(plan);
            plan.updated_ms = now_ms;
            if self.undo.len() == UNDO_DEPTH {
                self.undo.pop_front();
            }
            self.undo.push_back(before);
        }
        Ok(None)
    }

    fn find(&self, plan_id: &str) -> Result<usize, EditError> {
        self.plans
            .iter()
            .position(|p| p.id == plan_id)
            .ok_or_else(|| EditError::new(EditErrorCode::UnknownPlan, format!("No plan {plan_id}")))
    }

    /// Adds a plan at the end of the list and makes it active; the undo history goes.
    fn push_active(&mut self, plan: Plan) {
        self.plans.push(plan);
        self.active = self.plans.len() - 1;
        self.undo.clear();
    }

    /// Drops every plan with no champions but the active one: only the plan being worked on may be
    /// empty, so the list never fills with blank ones.
    fn drop_empty(&mut self) {
        self.keep(|p| !p.units.is_empty());
    }

    /// Drops every plan `f` is false for but the active one.
    fn keep(&mut self, f: impl Fn(&Plan) -> bool) {
        let active = self.active().id.clone();
        self.plans.retain(|p| f(p) || p.id == active);
        self.active = self.plans.iter().position(|p| p.id == active).unwrap_or(0);
    }

    fn new_id(&mut self, now_ms: u64) -> String {
        loop {
            let id = format!("plan-{now_ms}-{}", self.next_id);
            self.next_id += 1;
            if !self.plans.iter().any(|p| p.id == id) {
                return id;
            }
        }
    }

    /// A blank plan, not saved.
    fn empty_plan(&mut self, name: String, now_ms: u64) -> Plan {
        Plan {
            id: self.new_id(now_ms),
            name,
            source: PlanSource::Mine,
            saved: false,
            units: Vec::new(),
            summons: Vec::new(),
            bonus_traits: Vec::new(),
            updated_ms: now_ms,
            schema: PLAN_SCHEMA,
        }
    }

    fn file(&self) -> PlansFile {
        PlansFile {
            format: PLANS_FORMAT,
            revision: self.revision,
            next_id: self.next_id,
            active_id: self.active().id.clone(),
            plans: self.plans.clone(),
        }
    }

    /// The write that brings `plans.json` up to date; `None` when it is. The caller runs it where
    /// it likes (off its lock), then reports back with [`PlanStore::written`].
    pub fn pending_write(&self) -> Option<PendingWrite> {
        self.dirty.then(|| PendingWrite {
            revision: self.revision,
            file: self.file(),
            path: self.path.clone(),
            keep_bak: self.disk_good,
            on_disk: self.on_disk.clone(),
        })
    }

    /// How a [`PendingWrite`] of `revision` went. One of an older revision leaves the store
    /// dirty, for the newer one's write; one older than a write already reported is ignored, so
    /// a late, stale outcome never clears a newer error or dirties a newer save.
    pub fn written(&mut self, revision: u64, result: io::Result<()>) {
        if revision < self.reported {
            return;
        }
        self.reported = revision;
        match result {
            Ok(()) => {
                self.disk_good = true;
                self.write_error = None;
                if revision == self.revision {
                    self.dirty = false;
                }
            }
            Err(e) => {
                self.dirty = true;
                self.write_error = Some(format!(
                    "Couldn't save plans.json ({e}); retrying on the next change"
                ));
            }
        }
    }
}

/// A write of `plans.json` taken from the store ([`PlanStore::pending_write`]), to run off its
/// lock.
#[derive(Debug)]
pub struct PendingWrite {
    revision: u64,
    file: PlansFile,
    path: PathBuf,
    keep_bak: bool,
    on_disk: Arc<Mutex<Option<u64>>>,
}

impl PendingWrite {
    /// The revision it writes.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// Writes it as the [module docs](self) describe, after any write under way. When a newer
    /// revision is already on disk it writes nothing and succeeds.
    pub fn write(&self) -> io::Result<()> {
        let mut on_disk = self.on_disk.lock().unwrap_or_else(|e| e.into_inner());
        if on_disk.is_some_and(|r| self.revision <= r) {
            return Ok(());
        }
        write_file(&self.path, &self.file, self.keep_bak)?;
        *on_disk = Some(self.revision);
        Ok(())
    }
}

/// Writes `file` to `path` through `.tmp`, keeping the old file as `.bak` when `keep_bak` (it
/// is a good copy).
fn write_file(path: &Path, file: &PlansFile, keep_bak: bool) -> io::Result<()> {
    if let Some(dir) = path.parent()
        && !dir.as_os_str().is_empty()
    {
        fs::create_dir_all(dir)?;
    }
    let json = serde_json::to_vec_pretty(file)?;
    let tmp = sibling(path, ".tmp");
    {
        let mut f = File::create(&tmp)?;
        f.write_all(&json)?;
        f.sync_all()?;
    }
    if keep_bak && path.exists() {
        fs::rename(path, sibling(path, ".bak"))?;
    }
    fs::rename(&tmp, path)
}

fn valid_name(name: &str) -> Result<String, EditError> {
    edit_name(name).ok_or_else(|| {
        EditError::new(
            EditErrorCode::BadName,
            format!(
                "A plan name needs 1 to {} characters",
                crate::plan::MAX_NAME_CHARS
            ),
        )
    })
}

/// The name an edit gives a new plan, refused when it isn't valid; without one, `base`.
fn name_or(name: Option<String>, base: &str) -> Result<String, EditError> {
    name.map_or_else(|| Ok(base.to_owned()), |n| valid_name(&n))
}

/// The plan has no units and no +1 traits.
fn is_empty(p: &Plan) -> bool {
    p.units.is_empty() && p.bonus_traits.is_empty()
}

/// `name` is `base`, or `base` and a number, as new plans were named up to 0.1.0.
fn is_default_name(name: &str, base: &str) -> bool {
    name.strip_prefix(base).is_some_and(|rest| {
        rest.is_empty()
            || rest
                .strip_prefix(' ')
                .is_some_and(|n| n.parse::<u32>().is_ok())
    })
}

fn summary(p: &Plan) -> PlanSummary {
    PlanSummary {
        id: p.id.clone(),
        name: p.name.clone(),
        source: p.source,
        saved: p.saved,
        unit_ids: p.units.iter().map(|u| u.unit_id.clone()).collect(),
        bonus_traits: p.bonus_traits.clone(),
        updated_ms: p.updated_ms,
    }
}
