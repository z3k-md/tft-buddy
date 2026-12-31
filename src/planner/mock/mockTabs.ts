// The mock's tabs, kept as crates/planner/src/tabs.rs keeps them.
import { FLAG_COLORS, type FlagColor, type Plan, type Tab } from '../contract/types';

const MAX_LIT = 2;
const lit = (tabs: readonly Tab[]) => tabs.filter((t) => t.lit);

/** The colour the fewest tabs have, the first of them. */
function freeColor(tabs: readonly Tab[]): FlagColor {
  const used = (c: FlagColor) => tabs.filter((t) => t.color === c).length;
  return FLAG_COLORS.reduce((best, c) => (used(c) < used(best) ? c : best));
}

/** The tab that takes over when this plan's goes. */
export function nextTo(tabs: readonly Tab[], id: string): string | undefined {
  const i = tabs.findIndex((t) => t.plan_id === id);
  return (tabs[i + 1] ?? tabs[i - 1])?.plan_id;
}

export const closeTab = (tabs: readonly Tab[], id: string) => tabs.filter((t) => t.plan_id !== id);

export function lightTab(tabs: readonly Tab[], id: string, on: boolean, activeId: string): Tab[] {
  const full = on && !tabs.some((t) => t.plan_id === id && t.lit) && lit(tabs).length >= MAX_LIT;
  const out = full && lit(tabs).find((t) => t.plan_id !== activeId);
  return tabs.map((t) =>
    t.plan_id === id ? { ...t, lit: on, browsed: false } : t === out ? { ...t, lit: false } : t
  );
}

export const lightOnly = (tabs: readonly Tab[], id: string): Tab[] =>
  tabs.map((t) => {
    const lit = t.plan_id === id;
    return { ...t, lit, browsed: t.browsed && !lit };
  });

export const setBrowsed = (tabs: readonly Tab[], id: string, browsed: boolean): Tab[] =>
  tabs.map((t) => (t.plan_id === id ? { ...t, browsed } : t));

export function settleTabs(was: readonly Tab[], plans: readonly Plan[], activeId: string): Tab[] {
  const tabs = was.flatMap((t) => {
    const plan = plans.find((p) => p.id === t.plan_id);
    return plan ? [{ ...t, browsed: t.browsed && !plan.saved }] : [];
  });
  for (const p of plans)
    if ((!p.saved || p.id === activeId) && !tabs.some((t) => t.plan_id === p.id))
      tabs.push({
        plan_id: p.id,
        color: freeColor(tabs),
        lit: p.id === activeId && lit(tabs).length < MAX_LIT,
        browsed: false,
      });
  return tabs;
}
