//! [`PlanStore`]: the plans, and the only place they change. It holds no file, clock or thread: the
//! caller passes the time, and [`crate::Disk`] keeps `plans.json`.

use std::collections::{BTreeMap, VecDeque};
use std::io;
use std::sync::Arc;

use crate::arrange::Team;
use crate::board::{Board, tidy_bonus};
use crate::disk::{PLANS_FORMAT, PlansFile};
use crate::edit::{
    AddCompReport, EditError, EditErrorCode, EditReport, PlanEdit, PlannerEditArgs, PreparedEdit,
    ReadyEdit,
};
use crate::last_board::FieldedUnit;
use crate::plan::{
    MAX_COPIES, MAX_NAME_CHARS, NEW_PLAN, PLAN_SCHEMA, Plan, PlanSource, PlanState, PlanSummary,
};
use crate::repair::{Dropped, repair, sentences};
use crate::snapshot::Copied;
use crate::tabs::{Lit, MAX_LIT, MAX_TABS, Tabs};
use crate::team_code;
use buddy_set::Catalog;

/// How many edits [`PlanEdit::Undo`] can take back.
pub const UNDO_DEPTH: usize = 100;

/// What undo brings back: a plan as it was before an edit of its board.
struct Step {
    board: Board,
    /// A snapshot takes an unsaved plan's.
    name: String,
}

/// What's known of a plan in a tab until the tab closes.
struct Open {
    /// Newest last. It goes when the app closes.
    undo: VecDeque<Step>,
    /// See [`PlanStore::touched_ms`].
    touched_ms: u64,
}

/// The plans and everything that changes them.
pub struct PlanStore {
    catalog: Arc<Catalog>,
    /// Never empty.
    plans: Vec<Plan>,
    /// Index of the active plan in `plans`.
    active: usize,
    tabs: Tabs,
    revision: u64,
    next_id: u64,
    /// By plan id.
    open: BTreeMap<String, Open>,
    /// Some change isn't on disk.
    dirty: bool,
    /// The newest revision a write reported on ([`PlanStore::written`]).
    reported: u64,
    /// About loading; stays for the session.
    load_note: Option<String>,
    /// About the last write, when it failed.
    write_error: Option<String>,
}

impl PlanStore {
    /// The plans of a `plans.json`, repaired, or one empty plan.
    pub fn new(catalog: Arc<Catalog>, file: Option<PlansFile>, now_ms: u64) -> PlanStore {
        let file = file.unwrap_or_default();
        let mut store = PlanStore {
            catalog,
            plans: Vec::new(),
            active: 0,
            tabs: Tabs::new(file.tabs),
            revision: file.revision,
            next_id: file.next_id,
            open: BTreeMap::new(),
            dirty: false,
            reported: file.revision,
            load_note: None,
            write_error: None,
        };
        let mut dropped = Dropped::default();
        for mut plan in file.plans {
            repair(&store.catalog, &mut plan, &mut dropped);
            if plan.id.is_empty() || store.position(&plan.id).is_some() {
                plan.id = store.new_id(now_ms);
            }
            store.plans.push(plan);
        }
        store.load_note = dropped.note(store.catalog.set);
        if store.plans.is_empty() {
            let blank = store.blank(now_ms);
            store.plans.push(blank);
        }
        store.active = store.position(&file.active_id).unwrap_or(0);
        let open = file.touched.into_iter().map(|(plan_id, touched_ms)| {
            let undo = VecDeque::new();
            (plan_id, Open { undo, touched_ms })
        });
        store.open = open.collect();
        store.drop_blank_plans();
        store.settle_tabs();
        store
    }

    /// Everything the UI renders. Cheap: a clone of the active plan and the summaries.
    pub fn state(&self) -> PlanState {
        let tabs = self.tabs.list();
        let open = tabs.iter().filter_map(|t| self.plan(&t.plan_id));
        let teams = open.map(|p| p.units.iter().map(|u| u.unit_id.as_str()));
        let error = self.write_error.as_ref().or(self.load_note.as_ref());
        PlanState {
            revision: self.revision,
            active: self.active().clone(),
            plans: self.plans.iter().map(PlanSummary::of).collect(),
            tabs: tabs.to_vec(),
            dirty: self.dirty,
            error: error.cloned(),
            can_undo: self.can_undo(),
            team_codes: teams
                .map(|unit_ids| team_code::export(&self.catalog, unit_ids))
                .collect(),
        }
    }

    /// The active plan.
    pub fn active(&self) -> &Plan {
        &self.plans[self.active]
    }

    /// The plans the shop marks, in tab order: none to two.
    pub fn lit(&self) -> Vec<Lit> {
        let flagged = self.tabs.lit().count() > 1;
        let lit = self.tabs.lit().filter_map(|tab| {
            let units = &self.plan(&tab.plan_id)?.units;
            Some(Lit {
                unit_ids: units.iter().map(|u| u.unit_id.clone()).collect(),
                flag: flagged.then_some(tab.color),
            })
        });
        lit.collect()
    }

    /// Every plan, in list order.
    pub fn plans(&self) -> &[Plan] {
        &self.plans
    }

    /// [`PlanState::revision`].
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// What `plans.json` should hold, when it doesn't.
    pub fn unsaved(&self) -> Option<PlansFile> {
        self.dirty.then(|| self.file())
    }

    pub(crate) fn file(&self) -> PlansFile {
        PlansFile {
            format: PLANS_FORMAT,
            set: self.catalog.set,
            revision: self.revision,
            next_id: self.next_id,
            active_id: self.active().id.clone(),
            tabs: self.tabs.list().to_vec(),
            touched: (self.open.iter())
                .map(|(plan_id, open)| (plan_id.clone(), open.touched_ms))
                .collect(),
            plans: self.plans.clone(),
        }
    }

    /// How writing the plans as they were at `revision` went. One older than a write already reported
    /// is ignored, so a late outcome never clears a newer error or dirties a newer save.
    pub fn written(&mut self, revision: u64, result: io::Result<()>) {
        if revision < self.reported {
            return;
        }
        self.reported = revision;
        self.write_error = result
            .err()
            .map(|e| format!("Couldn't save plans.json ({e}); retrying on the next change"));
        self.dirty = self.write_error.is_some() || revision != self.revision;
    }

    /// Tells the player how the file was opened, when it wasn't as they left it.
    pub(crate) fn opened(&mut self, how: String) {
        self.load_note = sentences([Some(how), self.load_note.take()]);
    }

    /// The first step of an edit: see [`PreparedEdit`].
    pub fn prepare(&self, args: PlannerEditArgs) -> PreparedEdit {
        let team = self.team_of(&args.edit);
        PreparedEdit { args, team }
    }

    /// The whole team `edit` places, if it does.
    fn team_of(&self, edit: &PlanEdit) -> Option<Team> {
        let picked = |unit_ids| Some(pick_units(&self.catalog, unit_ids).ok()?.added);
        let (unit_ids, bonus_traits) = match edit {
            PlanEdit::Fill { unit_ids } => (picked(unit_ids)?, self.active().bonus_traits.clone()),
            PlanEdit::Import { code, .. } => {
                let report = team_code::import(&self.catalog, code).ok()?;
                (report.added, Vec::new())
            }
            PlanEdit::AddComp {
                unit_ids,
                bonus_traits,
                ..
            } => {
                let bonus_traits = tidy_bonus(&self.catalog, bonus_traits.clone());
                (picked(unit_ids)?, bonus_traits)
            }
            _ => return None,
        };
        Some(Team {
            unit_ids,
            bonus_traits,
        })
    }

    /// Applies an edit, or refuses it, changing nothing. See [`PlanEdit`] for each edit's rules and
    /// [`EditErrorCode`] for the refusals.
    pub fn edit(&mut self, edit: ReadyEdit, now_ms: u64) -> Result<Option<EditReport>, EditError> {
        let ReadyEdit { args, holders } = edit;
        if args.expected_revision != self.revision {
            return Err(EditError::new(
                EditErrorCode::StaleRevision,
                format!(
                    "The plans changed (revision {} is now {})",
                    args.expected_revision, self.revision
                ),
            ));
        }
        let report = self.apply(args.edit, &holders, now_ms)?;
        self.changed();
        Ok(report)
    }

    /// The match played until `played_until`, Unix ms, is over: every tab the player hasn't touched
    /// since closes, and its plan goes unless it's [`Plan::saved`]. What they built, picked or opened
    /// since is for the next match, and stays as it is. A saved plan that was cleared keeps its tab
    /// too: it would go with it, undo and all. When the active plan's tab closes, the last one for the
    /// next match takes over, or else a blank "New board". Counts as an edit; returns whether anything
    /// changed.
    pub fn end_match(&mut self, played_until: u64, now_ms: u64) -> bool {
        let tabs = self.tabs.list().iter().map(|tab| tab.plan_id.clone());
        let (next, last): (Vec<_>, Vec<_>) =
            tabs.partition(|id| self.touched_ms(id) > played_until);
        let cleared = |id: &String| self.plan(id).is_some_and(|p| p.saved && p.is_empty());
        let go: Vec<_> = last.into_iter().filter(|id| !cleared(id)).collect();
        let fresh = self.unused() && self.active().name == NEW_PLAN;
        if go.is_empty() || (fresh && go.len() == 1 && next.is_empty()) {
            return false;
        }
        let all_flags = self.tabs.lit().count() == MAX_LIT;
        for plan_id in &go {
            self.tabs.close(plan_id);
        }
        if !self.tabs.has(&self.active().id) {
            if let Some(i) = next.last().and_then(|id| self.position(id)) {
                self.active = i;
            } else if !fresh {
                let blank = self.blank(now_ms);
                self.push_active(blank);
            }
        }
        self.keep(|p| p.saved || !go.contains(&p.id));
        self.settle_tabs();
        // Two lit in the last match left no flag for what was built for the next.
        if all_flags && self.lit().iter().all(|lit| lit.unit_ids.is_empty()) {
            let up = &self.plans[self.active].id;
            self.tabs.light(up, true, up);
        }
        self.changed();
        true
    }

    /// When the player last changed this plan, picked it or opened its tab, Unix ms. A snapshot isn't
    /// counted: it copies the board of the match being played, or just played.
    fn touched_ms(&self, plan_id: &str) -> u64 {
        let updated_ms = || self.plan(plan_id).map_or(0, |plan| plan.updated_ms);
        let open = self.open.get(plan_id);
        open.map_or_else(updated_ms, |open| open.touched_ms)
    }

    /// What's known of the active plan, whose tab may still be to come.
    fn open_active(&mut self) -> &mut Open {
        let Plan { id, updated_ms, .. } = &self.plans[self.active];
        self.open.entry(id.clone()).or_insert(Open {
            undo: VecDeque::new(),
            touched_ms: *updated_ms,
        })
    }

    /// The player changed the plan at `i`.
    fn touch(&mut self, i: usize, now_ms: u64) {
        let plan = &mut self.plans[i];
        plan.updated_ms = now_ms;
        if let Some(open) = self.open.get_mut(&plan.id) {
            open.touched_ms = now_ms;
        }
    }

    /// Closes the active board when it was never used and another is open, whose board takes over: a
    /// match starts on the comp built in its queue, not on a blank board left beside it. Counts as an
    /// edit; returns whether anything changed.
    pub fn leave_unused(&mut self) -> bool {
        let beside = self.beside(&self.active().id);
        let Some(i) = beside.filter(|_| self.unused()) else {
            return false;
        };
        self.active = i;
        // Empty and no longer up, it goes, and its tab with it.
        self.changed();
        true
    }

    /// Lights the active plan when none is lit, so the shop marks have something to show. Counts as
    /// an edit; returns whether anything changed.
    pub fn light_active_if_none(&mut self) -> bool {
        if self.tabs.lit().next().is_some() {
            return false;
        }
        self.tabs.light_only(&self.plans[self.active].id);
        self.changed();
        true
    }

    /// Copies the player's board over the active plan, or into a new one when the player saved
    /// that: each champion on its own hex, a summon its traits bring on the one it stands on.
    /// One undoable step; counts as an edit. Refused, changing nothing, when it knows no
    /// champion there.
    pub fn snapshot(
        &mut self,
        board: &[FieldedUnit],
        emblems: Vec<String>,
        now_ms: u64,
    ) -> Result<Copied, EditError> {
        let (seen, copied) = Board::seen(&self.catalog, board, emblems)?;
        if self.active().saved {
            let blank = self.blank(now_ms);
            self.open_new(blank)?;
        }
        // A blank board holds nothing of the player's.
        let touched_ms = if self.unused() {
            0
        } else {
            self.touched_ms(&self.active().id)
        };
        let before = Board::of(self.active());
        self.edit_board(now_ms, |_, b| {
            *b = seen;
            Ok(())
        })?;
        let plan = &mut self.plans[self.active];
        if Board::of(plan) != before {
            // It may have been a comp's.
            plan.name = NEW_PLAN.to_owned();
        }
        self.open_active().touched_ms = touched_ms;
        self.changed();
        Ok(copied)
    }

    fn apply(
        &mut self,
        edit: PlanEdit,
        holders: &[String],
        now_ms: u64,
    ) -> Result<Option<EditReport>, EditError> {
        match edit {
            PlanEdit::Add { unit_id, hex } => {
                self.edit_board(now_ms, |c, b| b.add(c, unit_id, hex))?;
            }
            PlanEdit::Remove { index } => self.edit_board(now_ms, |_, b| b.remove(index))?,
            PlanEdit::Replace { index, unit_id } => {
                self.edit_board(now_ms, |c, b| b.replace(c, index, unit_id))?;
            }
            PlanEdit::Place { index, hex } => {
                self.edit_board(now_ms, |_, b| b.place(index, hex))?;
            }
            PlanEdit::Swap { a, b } => self.edit_board(now_ms, |_, board| board.swap(a, b))?,
            PlanEdit::PlaceSummon { index, hex } => {
                self.edit_board(now_ms, |_, b| b.place_summon(index, hex))?;
            }
            PlanEdit::AdjustBonus { trait_id, add } => {
                self.edit_board(now_ms, |c, b| b.adjust_bonus(c, trait_id, add))?;
            }
            PlanEdit::Fill { unit_ids } => {
                self.edit_board(now_ms, |c, b| {
                    b.fill(c, pick_units(c, &unit_ids)?.added, holders);
                    Ok(())
                })?;
            }
            PlanEdit::Clear => self.edit_board(now_ms, |_, b| {
                *b = Board::default();
                Ok(())
            })?,
            PlanEdit::Undo => {
                let Some(step) = self.open_active().undo.pop_back() else {
                    return Err(EditError::new(
                        EditErrorCode::NothingToUndo,
                        "Nothing to undo",
                    ));
                };
                let plan = &mut self.plans[self.active];
                step.board.put(plan);
                if !plan.saved {
                    plan.name = step.name;
                }
                self.touch(self.active, now_ms);
            }
            PlanEdit::New { name } => {
                let saved = name.is_some();
                let name = name_or(name, NEW_PLAN)?;
                let plan = self.new_plan(name, Board::default(), now_ms);
                self.open_new(Plan { saved, ..plan })?;
            }
            PlanEdit::Duplicate { plan_id } => {
                let plan = &self.plans[self.find(&plan_id)?];
                let (name, board) = (copy_name(&plan.name), Board::of(plan));
                let copy = self.new_plan(name, board, now_ms);
                self.open_new(copy)?;
            }
            PlanEdit::SaveAs { name } => {
                let name = valid_name(&name)?;
                if self.active().saved {
                    let board = Board::of(self.active());
                    let copy = self.new_plan(name, board, now_ms);
                    self.open_new(Plan {
                        saved: true,
                        ..copy
                    })?;
                } else {
                    let plan = &mut self.plans[self.active];
                    plan.name = name;
                    plan.saved = true;
                    self.touch(self.active, now_ms);
                }
            }
            PlanEdit::Load { plan_id, picked } => {
                let i = self.find(&plan_id)?;
                let opens = !self.tabs.has(&plan_id);
                if opens {
                    self.room()?;
                }
                self.active = i;
                if opens || picked {
                    self.open_active().touched_ms = now_ms;
                }
            }
            PlanEdit::Rename { plan_id, name } => {
                let i = self.find(&plan_id)?;
                let name = valid_name(&name)?;
                let plan = &mut self.plans[i];
                plan.saved = true;
                if plan.name != name {
                    plan.name = name;
                    self.touch(i, now_ms);
                }
            }
            PlanEdit::Delete { plan_id } => {
                self.leave(&plan_id, now_ms)?;
                self.keep(|p| p.id != plan_id);
            }
            PlanEdit::Close { plan_id } => {
                self.leave(&plan_id, now_ms)?;
                self.keep(|p| p.saved || p.id != plan_id);
            }
            PlanEdit::Light { plan_id, on } => {
                self.open_tab(&plan_id)?;
                let active = &self.plans[self.active].id;
                self.tabs.light(&plan_id, on, active);
            }
            PlanEdit::LightOnly { plan_id } => {
                self.open_tab(&plan_id)?;
                self.tabs.light_only(&plan_id);
            }
            PlanEdit::Import { code, name } => {
                let report = team_code::import(&self.catalog, &code)?;
                let name = name_or(name, "Imported")?;
                let team = Team {
                    unit_ids: report.added.clone(),
                    bonus_traits: Vec::new(),
                };
                let board = Board::of_team(&self.catalog, team, holders);
                let plan = self.new_plan(name, board, now_ms);
                self.open_new(plan)?;
                return Ok(Some(EditReport::Import(report)));
            }
            PlanEdit::AddComp {
                name,
                unit_ids,
                bonus_traits,
                browsed,
            } => {
                let name = name_or(name, "Comp")?;
                let report = pick_units(&self.catalog, &unit_ids)?;
                let team = Team {
                    unit_ids: report.added.clone(),
                    bonus_traits: tidy_bonus(&self.catalog, bonus_traits),
                };
                let board = Board::of_team(&self.catalog, team, holders);
                let plan = self.new_plan(name, board, now_ms);
                if browsed {
                    self.browse(plan)?;
                } else {
                    self.open_new(plan)?;
                }
                return Ok(Some(EditReport::AddComp(report)));
            }
        }
        Ok(None)
    }

    /// Makes an undoable edit of the active plan's board, unless `f` refuses it. One that changes
    /// nothing leaves no undo step and doesn't touch `updated_ms`.
    fn edit_board(
        &mut self,
        now_ms: u64,
        f: impl FnOnce(&Catalog, &mut Board) -> Result<(), EditError>,
    ) -> Result<(), EditError> {
        let plan = &mut self.plans[self.active];
        let before = Board::of(plan);
        let mut after = before.clone();
        f(&self.catalog, &mut after)?;
        after.settle(&self.catalog);
        if after != before {
            after.put(plan);
            let name = plan.name.clone();
            self.touch(self.active, now_ms);
            let undo = &mut self.open_active().undo;
            if undo.len() == UNDO_DEPTH {
                undo.pop_front();
            }
            let board = before;
            undo.push_back(Step { board, name });
            self.tabs.set_browsed(&self.plans[self.active].id, false);
        }
        Ok(())
    }

    fn position(&self, plan_id: &str) -> Option<usize> {
        self.plans.iter().position(|p| p.id == plan_id)
    }

    fn plan(&self, plan_id: &str) -> Option<&Plan> {
        self.plans.iter().find(|p| p.id == plan_id)
    }

    /// [`PlanStore::position`] of a plan an edit names.
    fn find(&self, plan_id: &str) -> Result<usize, EditError> {
        self.position(plan_id)
            .ok_or_else(|| EditError::new(EditErrorCode::UnknownPlan, format!("No plan {plan_id}")))
    }

    /// Refuses an edit of this plan's tab when it has none.
    fn open_tab(&self, plan_id: &str) -> Result<(), EditError> {
        if self.tabs.has(plan_id) {
            return Ok(());
        }
        let why = format!("No open plan {plan_id}");
        Err(EditError::new(EditErrorCode::UnknownPlan, why))
    }

    /// The plan that takes over when this one's tab goes.
    fn beside(&self, plan_id: &str) -> Option<usize> {
        self.position(self.tabs.next_to(plan_id)?)
    }

    /// The active plan is blank, isn't saved, and has nothing undo could bring back.
    fn unused(&self) -> bool {
        self.active().is_empty() && !self.active().saved && !self.can_undo()
    }

    /// The active plan has something to undo.
    fn can_undo(&self) -> bool {
        let open = self.open.get(&self.active().id);
        open.is_some_and(|open| !open.undo.is_empty())
    }

    /// Refuses another tab once [`MAX_TABS`] are open. An empty board that's up gives its own up,
    /// unless it's saved.
    fn room(&self) -> Result<(), EditError> {
        let active = self.active();
        let goes = active.is_empty() && !active.saved;
        let stay = self.tabs.list().len() - usize::from(goes);
        if stay < MAX_TABS {
            return Ok(());
        }
        Err(EditError::new(
            EditErrorCode::TooManyTabs,
            format!("{MAX_TABS} boards are open: close one first"),
        ))
    }

    /// Opens a new plan in a tab of its own.
    fn open_new(&mut self, plan: Plan) -> Result<(), EditError> {
        self.room()?;
        self.push_active(plan);
        Ok(())
    }

    /// Opens a comp to have a look at: in the tab of the last one, if nothing was done with it.
    fn browse(&mut self, plan: Plan) -> Result<(), EditError> {
        let id = plan.id.clone();
        if let Some(last) = self.tabs.browsed().map(str::to_owned) {
            self.tabs.hand_over(&last, &id);
            self.push_active(plan);
            self.keep(|p| p.id != last);
        } else {
            self.open_new(plan)?;
            // A blank board that was up has left its flag to this one.
            self.drop_blank_plans();
            self.settle_tabs();
            self.tabs.set_browsed(&id, true);
        }
        Ok(())
    }

    /// Adds a plan at the end of the list and makes it active.
    fn push_active(&mut self, plan: Plan) {
        self.plans.push(plan);
        self.active = self.plans.len() - 1;
    }

    /// Closes a plan's tab. The one beside it becomes active if this plan was, or a new empty plan
    /// when there is none.
    fn leave(&mut self, plan_id: &str, now_ms: u64) -> Result<(), EditError> {
        if self.find(plan_id)? == self.active {
            if let Some(i) = self.beside(plan_id) {
                self.active = i;
            } else {
                let blank = self.blank(now_ms);
                self.push_active(blank);
            }
        }
        self.tabs.close(plan_id);
        Ok(())
    }

    /// An edit was applied: a new revision, not on disk yet.
    fn changed(&mut self) {
        self.drop_blank_plans();
        self.settle_tabs();
        self.revision += 1;
        self.dirty = true;
    }

    /// Drops the empty plans, so the list never fills with them, but for the active one. A
    /// saved one that was cleared stays while its tab is open: undo can still fill it.
    fn drop_blank_plans(&mut self) {
        let tabs = self.tabs.clone();
        self.keep(|p| !p.is_empty() || (p.saved && tabs.has(&p.id)));
    }

    /// Brings the tabs, and what's known of each, in step with the plans.
    fn settle_tabs(&mut self) {
        self.tabs.settle(&self.plans, &self.plans[self.active].id);
        self.open.retain(|id, _| self.tabs.has(id));
    }

    /// Drops every plan `f` is false for but the active one.
    fn keep(&mut self, f: impl Fn(&Plan) -> bool) {
        let active = self.active().id.clone();
        self.plans.retain(|p| p.id == active || f(p));
        self.active = self.position(&active).unwrap_or(0);
    }

    fn new_id(&mut self, now_ms: u64) -> String {
        loop {
            let id = format!("plan-{now_ms}-{}", self.next_id);
            self.next_id += 1;
            if self.position(&id).is_none() {
                return id;
            }
        }
    }

    /// Not saved, nor in the list yet.
    fn new_plan(&mut self, name: String, board: Board, now_ms: u64) -> Plan {
        Plan {
            id: self.new_id(now_ms),
            name,
            source: PlanSource::Mine,
            saved: false,
            units: board.units,
            summons: board.summons,
            bonus_traits: board.bonus,
            updated_ms: now_ms,
            schema: PLAN_SCHEMA,
        }
    }

    fn blank(&mut self, now_ms: u64) -> Plan {
        self.new_plan(NEW_PLAN.to_owned(), Board::default(), now_ms)
    }
}

/// A comp's champions the catalog knows, no more of one than a plan holds, and the rest. Refused when
/// none is known.
fn pick_units(catalog: &Catalog, unit_ids: &[String]) -> Result<AddCompReport, EditError> {
    let (mut added, mut skipped) = (Vec::new(), Vec::new());
    for id in unit_ids {
        let there = added.iter().filter(|a| *a == id).count();
        if catalog.unit(id).is_some() && there < MAX_COPIES {
            added.push(id.clone());
        } else {
            skipped.push(id.clone());
        }
    }
    if added.is_empty() {
        return Err(EditError::new(
            EditErrorCode::NoKnownUnits,
            "None of the comp's champions are in this set",
        ));
    }
    Ok(AddCompReport { added, skipped })
}

fn valid_name(name: &str) -> Result<String, EditError> {
    let name = name.trim();
    if (1..=MAX_NAME_CHARS).contains(&name.chars().count()) {
        return Ok(name.to_owned());
    }
    Err(EditError::new(
        EditErrorCode::BadName,
        format!("A plan name needs 1 to {MAX_NAME_CHARS} characters"),
    ))
}

/// The name an edit gives a new plan, refused when it isn't valid; without one, `base`.
fn name_or(name: Option<String>, base: &str) -> Result<String, EditError> {
    name.map_or_else(|| Ok(base.to_owned()), |n| valid_name(&n))
}

/// What a copy of a plan is called: "Jinx copy", and so is a copy of that.
fn copy_name(name: &str) -> String {
    let copy = valid_name(&format!("{name} copy")).ok();
    copy.filter(|_| !name.ends_with(" copy"))
        .unwrap_or_else(|| name.to_owned())
}
