// The player's own boards in a list: one row a board, and what a row shows.
import { byCostThenName, type CatalogIndex } from './catalog';
import { compMatches } from './stats';
import type { PlanSummary } from './types';

/** The same for any two boards with the same champions and emblems, however ordered; a champion's
 * copies don't count. */
const boardKey = (unitIds: readonly string[], bonus: readonly string[]) =>
  unitIds.length ? [...new Set(unitIds)].sort().join('+') + '|' + [...bonus].sort().join('+') : '';

/** The plan with exactly these champions and emblems: the active one if it has them, else the first,
 * one the player saved before one they didn't. */
export function planWith(
  plans: readonly PlanSummary[],
  unitIds: readonly string[],
  bonus: readonly string[],
  activeId: string
): PlanSummary | undefined {
  const key = boardKey(unitIds, bonus);
  if (!key) return undefined;
  const same = plans.filter((p) => boardKey(p.unit_ids, p.bonus_traits) === key);
  return same.find((p) => p.id === activeId) ?? same.find((p) => p.saved) ?? same[0];
}

/** The name a finished rename saves, trimmed; null when it changes nothing. Enter (`entered`) alone
 * saves an unsaved plan under the name it has. */
export function renamed(
  plan: Pick<PlanSummary, 'name' | 'saved'>,
  draft: string,
  entered: boolean
): string | null {
  const name = draft.trim();
  return name && (name !== plan.name || (entered && !plan.saved)) ? name : null;
}

/** One plan per board, the one `planWith` picks, among the saved ones and among the others. */
export function distinctPlans(plans: readonly PlanSummary[], activeId: string): PlanSummary[] {
  return plans.filter((p) => {
    const group = plans.filter((q) => q.saved === p.saved);
    return (planWith(group, p.unit_ids, p.bonus_traits, activeId) ?? p).id === p.id;
  });
}

/** The plans a search finds, the active one first; an empty one (only the active one can be)
 * isn't listed. Plans with the same board show once; the search comes first, so one that is
 * hidden for that is still found by its own name. */
export function findPlans(
  plans: readonly PlanSummary[],
  query: string,
  index: CatalogIndex,
  activeId: string
): PlanSummary[] {
  return distinctPlans(
    plans.filter((p) => p.unit_ids.length && compMatches(p, query, index)),
    activeId
  ).sort((a, b) => Number(b.id === activeId) - Number(a.id === activeId));
}

/** Portraits a saved plan's row shows. */
const PORTRAITS = 10;

/** A saved plan's distinct champions by cost then name, and how many don't fit: the cheapest are
 * left out, so the plan's carries and capstones always show. */
export function planFaces(index: CatalogIndex, plan: PlanSummary) {
  const ids = [...new Set(plan.unit_ids)];
  const faces = ids
    .flatMap((id) => index.unit(id) ?? [])
    .sort(byCostThenName)
    .slice(-PORTRAITS);
  return { faces, more: ids.length - PORTRAITS };
}
