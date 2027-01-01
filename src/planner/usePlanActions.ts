// What the player can do to their plans, and what each tells them. The ones that open another plan
// say whether they did.
import { ref } from 'vue';
import { errorText } from '../errors';
import type { MarksSwitch } from '../marks';
import { tabBeside } from './board/boardTabs';
import { importText, refusedText, snapshotText } from './messages';
import type { Toast } from './notices';
import { planWith, type CompBoard } from './plans';
import type { Hex, PlanEdit, PlanState, PlanSummary, TeamCodeExport } from '../contract';
import type { Planner } from './usePlanner';

/** A snapshot slower than this says it is reading: the board is still changing. */
const SLOW_MS = 150;

/** What the panes can do by themselves. The rest moves the screen too: a pane asks for it with an
 * event, and PlannerView does both. */
export type PlanActions = Omit<
  ReturnType<typeof usePlanActions>,
  'browseComp' | 'importCode' | 'saveAs' | 'takeSnapshot'
>;

export function usePlanActions(planner: Planner, toast: Toast, marksSwitch: MarksSwitch) {
  const { index, state, send: edit } = planner;

  /** A champion, at a hex or where its role stands. */
  function addUnit(unit_id: string, hex: Hex | null = null) {
    void edit({ kind: 'add', unit_id, hex });
  }

  // Whatever depends on the plan is worked out as the edit runs, once those before it are through:
  // two quick presses take off two units.
  function removeCopy(unitId: string) {
    void edit((s) => {
      const at = s.active.units.findLastIndex((u) => u.unit_id === unitId);
      return at < 0 ? null : { kind: 'remove', index: at };
    });
  }
  /** One champion in for another; undone as one change. */
  function replaceUnit(out: string, unit_id: string) {
    void edit((s) => {
      const at = s.active.units.findIndex((u) => u.unit_id === out);
      return at < 0 ? null : { kind: 'replace', index: at, unit_id };
    });
  }
  function removeLast() {
    // Pressed on an empty board, it isn't for what an edit on its way brings.
    if (!state.value?.active.units.length) return;
    void edit((s) => {
      const last = s.active.units.length - 1;
      return last < 0 ? null : { kind: 'remove', index: last };
    });
  }

  function adjustEmblem(trait_id: string, add: boolean) {
    void edit((s) =>
      add || s.active.bonus_traits.includes(trait_id)
        ? { kind: 'adjust_bonus', trait_id, add }
        : null
    );
  }

  /** Another team in the place of the board's own. */
  function fill(unit_ids: string[]) {
    void edit({ kind: 'fill', unit_ids });
  }

  function undo() {
    void edit((s) => {
      if (s.can_undo) return { kind: 'undo' };
      toast('Nothing to undo', 'info');
      return null;
    });
  }

  const pick = (plan_id: string): PlanEdit => ({ kind: 'load', plan_id, picked: true });
  const look = (s: PlanState, plan_id: string): PlanEdit | null =>
    s.active.id === plan_id ? null : { kind: 'load', plan_id, picked: false };

  /** A board to play, from the comps: it's for the next match though it was up already. */
  async function pickPlan(plan_id: string) {
    await edit(pick(plan_id));
  }

  /** The board in a tab, to look at. */
  async function loadPlan(plan_id: string) {
    await edit((s) => look(s, plan_id));
  }

  /** The board in the tab `step` places on. */
  async function stepBoard(step: 1 | -1) {
    await edit((s) => look(s, tabBeside(s, step)));
  }

  /** An empty board: the one that's up, if it's one that was never used. */
  async function newPlan() {
    await edit((s) => {
      const up = s.plans.find((p) => p.id === s.active.id);
      const blank = up?.empty && !up.saved && !s.can_undo;
      return blank ? null : { kind: 'new', name: null };
    });
  }

  /** A comp to have a look at: the next one browsed takes its tab ({@link Tab.browsed}). */
  const browseComp = (name: string, board: CompBoard) => openBoard(name, board, true);
  /** A board as a new plan. One that already has its champions and emblems opens instead. */
  async function openBoard(called: string, board: CompBoard, browsed: boolean): Promise<boolean> {
    const idx = index.value;
    if (!idx) return false;
    const known = board.unit_ids.filter((id) => idx.unit(id));
    const bonus_traits = board.bonus_traits.filter((id) => idx.hasEmblem(id));
    const name = called.trim() || null;
    const found: { plan?: PlanSummary } = {};
    const out = await edit((s) => {
      const plan = planWith(s.plans, known, bonus_traits, s.active.id);
      found.plan = plan;
      if (plan) return pick(plan.id);
      return { kind: 'add_comp', name, unit_ids: board.unit_ids, bonus_traits, browsed };
    });
    if (!out) return false;
    if (found.plan && found.plan.name !== name)
      toast(`Opened “${found.plan.name}”, which has the same board`, 'info');
    const skipped = out.report?.kind === 'add_comp' ? out.report.skipped.length : 0;
    if (skipped) toast(`Added ${called} · ${skipped} not in this set`, 'info');
    return true;
  }

  /** Turns the shop marks on, for this board alone. */
  async function lightOnly(plan_id: string) {
    if (await edit({ kind: 'light_only', plan_id }))
      await marksSwitch.set(true).catch((e) => toast(errorText(e), 'error'));
  }

  /** A click on a board's flag. */
  async function flipFlag(plan_id: string) {
    if (!marksSwitch.on.value) return lightOnly(plan_id);
    await edit((s) => {
      const tab = s.tabs.find((t) => t.plan_id === plan_id);
      return tab ? { kind: 'light', plan_id, on: !tab.lit } : null;
    });
  }

  /** A board listed under the plan's, as one of its own. The shop marks it and the board it's from. */
  async function holdBoard(name: string, board: CompBoard) {
    const from = state.value?.active.id;
    if (!(await openBoard(name, board, false))) return;
    const to = state.value?.active.id;
    // One with no champions has nothing to mark, and may have gone as it was left.
    const marks = state.value?.plans.some((p) => p.id === from && p.unit_ids.length);
    if (!from || !to || from === to) return;
    // The first one lit is the one that's up, so lighting the other can't put it out.
    if (marksSwitch.on.value) await edit({ kind: 'light', plan_id: to, on: true });
    else await lightOnly(to);
    if (marks) await edit({ kind: 'light', plan_id: from, on: true });
  }

  async function importCode(code: string): Promise<boolean> {
    const out = await edit({ kind: 'import', code, name: null });
    if (out?.report?.kind !== 'import') return false;
    toast(importText(out.report), 'ok');
    return true;
  }

  async function saveAs(name: string) {
    if (await edit({ kind: 'save_as', name })) toast(`Saved as “${name}”`, 'ok');
  }

  async function copyCode(code: TeamCodeExport) {
    if (code.kind === 'refused') {
      const missing = code.missing.map((id) => index.value?.nameOf(id) ?? id);
      return toast(refusedText(code.reason, missing), 'error');
    }
    try {
      await navigator.clipboard.writeText(code.code);
      toast('Team code copied · paste it in the game’s planner', 'ok');
    } catch {
      toast(code.code, 'info');
    }
  }

  let taking = false;
  /** A snapshot is waiting for the board to stand still. */
  const reading = ref(false);
  /** The player's board in the game takes over the planner's. Null while one is already being
   * taken. */
  function takeSnapshot(): Promise<void> | null {
    if (taking) return null;
    taking = true;
    const slow = setTimeout(() => (reading.value = true), SLOW_MS);
    return planner.snapshot().then((out) => {
      clearTimeout(slow);
      taking = reading.value = false;
      if (out) toast(snapshotText(out), out.unread || out.changing ? 'info' : 'ok');
    });
  }

  const orSay = (change: Promise<void>) => void change.catch((e) => toast(errorText(e), 'error'));
  const pickCollab = (group: number | null) => orSay(planner.pickCollab(group));
  /** Has the shop mark a ticked-off champion again. */
  const resume = (unitId: string) => orSay(planner.setDone(unitId, false));

  return {
    edit,
    addUnit,
    removeCopy,
    replaceUnit,
    removeLast,
    adjustEmblem,
    fill,
    undo,
    loadPlan,
    pickPlan,
    stepBoard,
    newPlan,
    browseComp,
    flipFlag,
    holdBoard,
    importCode,
    saveAs,
    copyCode,
    takeSnapshot,
    reading,
    pickCollab,
    resume,
  };
}
