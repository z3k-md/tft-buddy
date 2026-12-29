// The mock's tabs, kept as crates/planner/src/tabs.rs keeps them.
import { FLAG_COLORS, type FlagColor, type Plan, type Tab } from './types';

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
    t.plan_id === id ? { ...t, lit: on } : t === out ? { ...t, lit: false } : t
  );
}

export function paintTab(tabs: readonly Tab[], id: string, color: FlagColor): Tab[] {
  const mine = tabs.find((t) => t.plan_id === id);
  const other = tabs.find((t) => t.color === color);
  return tabs.map((t) => {
    if (t === mine) return { ...t, color };
    return t === other && mine ? { ...t, color: mine.color } : t;
  });
}

export function settleTabs(was: readonly Tab[], plans: readonly Plan[], activeId: string): Tab[] {
  const tabs = was.filter((t) => plans.some((p) => p.id === t.plan_id)).map((t) => ({ ...t }));
  for (const p of plans)
    if ((!p.saved || p.id === activeId) && !tabs.some((t) => t.plan_id === p.id))
      tabs.push({ plan_id: p.id, color: freeColor(tabs), lit: false });
  if (lit(tabs).length !== MAX_LIT) for (const t of tabs) t.lit = t.plan_id === activeId;
  const [a, b] = lit(tabs);
  if (b && a.color === b.color) b.color = freeColor(tabs);
  return tabs;
}
