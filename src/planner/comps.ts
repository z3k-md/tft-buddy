// Rules about comps, the stats pack's and the player's own: the board one shows, whom it lists first,
// what finds it and what the ranked ones sort by.
import type { PlanSummary, StatsComp, StatsLineup } from '../contract';
import { byCostThenName, nameKey, type CatalogIndex } from './catalog';
import { nicknames } from './parts/search';

/** The comp's most played board at level 8 or above (else the highest there is). */
export function pickLineup(comp: StatsComp): StatsLineup | null {
  const late = comp.lineups.filter((l) => l.level >= 8);
  if (!late.length) return comp.lineups.at(-1) ?? null;
  return late.reduce((best, l) => (l.count > best.count ? l : best));
}

/** A board's champions as a comp lists them: its carries, then the dearest first. Ones the set
 * lacks go last. */
export function byCarries(
  index: CatalogIndex,
  unitIds: readonly string[],
  carries: readonly string[]
): string[] {
  const units = unitIds.flatMap((id) => index.unit(id) ?? []);
  const dearest = units.sort((a, b) => byCostThenName(b, a)).map((u) => u.id);
  const first = carries.filter((id) => unitIds.includes(id));
  return [...new Set([...first, ...dearest, ...unitIds])];
}

/** Whether every word of `query` is in the comp's name, a champion's or a trait's, ignoring case and
 * punctuation ("kaisa"), or is a champion's nickname ("tf"). */
export function compMatches(
  comp: StatsComp | PlanSummary,
  query: string,
  index: CatalogIndex
): boolean {
  const words = query.split(/\s+/).map(nameKey).filter(Boolean);
  if (!words.length) return true;
  const ids = 'core' in comp ? comp.core : comp.unit_ids;
  const units = ids.flatMap((id) => index.unit(id) ?? []);
  const traits = 'trait_ids' in comp ? comp.trait_ids : units.flatMap((u) => u.traits);
  const names = [
    comp.name,
    ...units.map((u) => u.name),
    ...traits.map((id) => index.trait(id)?.name ?? ''),
  ];
  // Word by word, so "tf" isn't found where one word ends and the next begins.
  const parts = names.flatMap((n) => n.split(/\s+/).map(nameKey));
  const whole = names.map(nameKey);
  const nicks = units.flatMap((u) => nicknames(u.name));
  return words.every(
    (w) =>
      parts.some((p) => p.includes(w)) || whole.some((n) => n.startsWith(w)) || nicks.includes(w)
  );
}

/** The pack's comps a search finds, in the pack's order. */
export function findComps(
  comps: readonly StatsComp[],
  query: string,
  index: CatalogIndex
): StatsComp[] {
  return comps.filter((c) => c.lineups.length && compMatches(c, query, index));
}

/** What the ranked comps sort by, the best (or most) first. */
export type CompSort = 'avg_place' | 'top4_rate' | 'win_rate' | 'count';

/** The comps by one of their numbers; those without it go last, after the ones marked thin. */
export function sortComps<T extends Record<CompSort, number | null> & { thin?: boolean }>(
  comps: readonly T[],
  by: CompSort
): T[] {
  const sign = by === 'avg_place' ? 1 : -1;
  const value = (c: T) => (c[by] === null ? Infinity : sign * c[by]);
  const last = (c: T) => (c[by] === null ? 2 : c.thin ? 1 : 0);
  return [...comps].sort((a, b) => last(a) - last(b) || value(a) - value(b));
}
