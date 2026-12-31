// The boards open in tabs over the board, as BoardTabs.vue shows them.
import type { PlanState, Tab, TeamCodeExport } from '../contract/types';

export interface OpenBoard extends Tab {
  /** The shop marks it now: its flag is up, and the highlights are on. */
  lit: boolean;
  name: string;
  saved: boolean;
  active: boolean;
  /** It has no champions. */
  empty: boolean;
  /** Empty and not saved: a new board would only take its place. */
  blank: boolean;
  /** Closing it loses something: champions that aren't saved, but for a comp only browsed, or the
   * undo that brings a cleared saved board back. */
  loses: boolean;
  code: TeamCodeExport;
}

export function openBoards(state: PlanState, highlights: boolean): OpenBoard[] {
  return state.tabs.flatMap((tab, i) => {
    const plan = state.saved.find((p) => p.id === tab.plan_id);
    if (!plan) return [];
    const { name, saved } = plan;
    const active = tab.plan_id === state.active.id;
    const empty = !plan.unit_ids.length;
    const blank = empty && !saved;
    const lit = tab.lit && highlights;
    const loses = saved === empty && !tab.browsed;
    return [{ ...tab, lit, name, saved, active, empty, blank, loses, code: state.team_codes[i] }];
  });
}

/** The tab `step` places on from the active one, round the ends. */
export function tabBeside(state: PlanState, step: 1 | -1): string {
  const { tabs, active } = state;
  const at = tabs.findIndex((t) => t.plan_id === active.id);
  return tabs[(at + step + tabs.length) % tabs.length].plan_id;
}
