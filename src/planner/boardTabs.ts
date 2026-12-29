// The boards open in tabs over the board, as BoardTabs.vue shows them.
import { FLAG_COLORS, type FlagColor, type PlanState, type Tab } from './types';

export interface OpenBoard extends Tab {
  name: string;
  saved: boolean;
  active: boolean;
  /** Closing it loses champions: it has some, and isn't saved. */
  loses: boolean;
}

export function openBoards(state: PlanState): OpenBoard[] {
  return state.tabs.flatMap((tab) => {
    const plan = state.saved.find((p) => p.id === tab.plan_id);
    if (!plan) return [];
    const { name, saved } = plan;
    const loses = !saved && plan.unit_ids.length > 0;
    return [{ ...tab, name, saved, active: tab.plan_id === state.active.id, loses }];
  });
}

/** The tab `step` places on from the active one, round the ends. */
export function tabBeside(state: PlanState, step: 1 | -1): string {
  const { tabs, active } = state;
  const at = tabs.findIndex((t) => t.plan_id === active.id);
  return tabs[(at + step + tabs.length) % tabs.length].plan_id;
}

/** The colour after this one. */
export function nextColor(color: FlagColor): FlagColor {
  return FLAG_COLORS[(FLAG_COLORS.indexOf(color) + 1) % FLAG_COLORS.length];
}
