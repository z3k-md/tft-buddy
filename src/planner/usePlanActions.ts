// What the player can do to their plans, and what each tells them. The ones that open another plan
// say whether they did.
import { ref } from 'vue';
import { errorText } from '../errors';
import { importText, refusedText, snapshotText } from './messages';
import type { Toast } from './notices';
import { planWith } from './plans';
import type { Hex } from './types';
import type { Planner } from './usePlanner';

/** A snapshot slower than this says it is reading: the board is still changing. */
const SLOW_MS = 150;

export interface CompBoard {
  unit_ids: string[];
  bonus_traits?: string[];
}

export type PlanActions = ReturnType<typeof usePlanActions>;

export function usePlanActions(planner: Planner, toast: Toast) {
  const { index, state, send: edit } = planner;

  /** A champion, at a hex or where its role stands. */
  function addUnit(unit_id: string, hex: Hex | null = null) {
    void edit({ kind: 'add', unit_id, hex });
  }

  // These are worked out as they run, so quick presses each take the unit that is last by then.
  function removeCopy(unitId: string) {
    void edit((s) => {
      const at = s.active.units.findLastIndex((u) => u.unit_id === unitId);
      return at < 0 ? null : { kind: 'remove', index: at };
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

  function undo() {
    if (state.value?.can_undo) void edit({ kind: 'undo' });
    else toast('Nothing to undo', 'info');
  }

  async function loadPlan(plan_id: string): Promise<boolean> {
    return plan_id === state.value?.active.id || !!(await edit({ kind: 'load', plan_id }));
  }

  async function newPlan(): Promise<boolean> {
    return !!(await edit({ kind: 'new', name: null }));
  }

  /** A comp's board as a new plan. One that already has its champions and emblems opens instead. */
  async function addComp(comp: { name: string }, board: CompBoard | null): Promise<boolean> {
    const idx = index.value;
    if (!board || !state.value || !idx) return false;
    const known = board.unit_ids.filter((id) => idx.unit(id));
    const bonus_traits = (board.bonus_traits ?? []).filter((id) => idx.hasEmblem(id));
    const same = planWith(state.value.saved, known, bonus_traits, state.value.active.id);
    if (same) {
      if (!(await loadPlan(same.id))) return false;
      toast(`Opened “${same.name}”, which has the same board`, 'info');
      return true;
    }
    const name = comp.name.trim() || null;
    const out = await edit({ kind: 'add_comp', name, unit_ids: board.unit_ids, bonus_traits });
    if (out?.report?.kind !== 'add_comp') return false;
    const { skipped } = out.report;
    const missing = skipped.length ? ` · ${skipped.length} not in this set` : '';
    toast(`Added ${comp.name}${missing}`, 'ok');
    return true;
  }

  async function importCode(code: string): Promise<boolean> {
    const out = await edit({ kind: 'import', code, name: null });
    if (out?.report?.kind !== 'import') return false;
    toast(importText(out.report), 'ok');
    return true;
  }

  async function saveAs(name: string): Promise<boolean> {
    if (!(await edit({ kind: 'save_as', name }))) return false;
    toast(`Saved as “${name}”`, 'ok');
    return true;
  }

  async function copyCode() {
    const code = state.value?.team_code;
    if (!code) return;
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
  /** The player's own board in the game, copied into "My board", comes up; the highlights stay on
   * the plan. Null while one is already being taken. */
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
  /** Picks this game's Collab group; null goes back to what the game shows. */
  const pickCollab = (group: number | null) => orSay(planner.pickCollab(group));
  /** Has the shop mark a ticked-off champion again. */
  const resume = (unitId: string) => orSay(planner.setDone(unitId, false));

  return {
    edit,
    addUnit,
    removeCopy,
    removeLast,
    adjustEmblem,
    undo,
    loadPlan,
    newPlan,
    addComp,
    importCode,
    saveAs,
    copyCode,
    takeSnapshot,
    reading,
    pickCollab,
    resume,
  };
}
