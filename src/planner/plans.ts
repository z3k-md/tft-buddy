// The player's own boards in a list: one row a board, and what a row shows.
import type { CatalogIndex } from './catalog';
import { byCarries, compMatches } from './comps';
import type { PlanSummary, Term } from '../contract';

/** A board to open as a plan: its champions, and its emblems' traits. */
export interface CompBoard {
  unit_ids: string[];
  bonus_traits: string[];
}

/** The same for any two boards with the same champions and emblems, however ordered; a champion's
 * copies don't count. */
const boardKey = (unitIds: readonly string[], bonus: readonly string[]) =>
  unitIds.length || bonus.length
    ? [...new Set(unitIds)].sort().join('+') + '|' + [...bonus].sort().join('+')
    : '';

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

/** Whether a plan has everything searched: the champions, a trait as far, the emblems. Plans hold no
 * other item. */
function has(plan: PlanSummary, terms: readonly Term[], index: CatalogIndex): boolean {
  const units = [...new Set(plan.unit_ids)];
  const bonus = (trait: string) => plan.bonus_traits.filter((t) => t === trait).length;
  return terms.every((t) => {
    if (t.kind === 'unit') return units.includes(t.id);
    if (t.kind !== 'trait') return bonus(index.item(t.id)?.grants_trait ?? '') > 0;
    const members = units.filter((id) => index.unit(id)?.traits.includes(t.id));
    return members.length + bonus(t.id) >= t.count;
  });
}

/** The saved boards a search finds: with every term in it, and all that's typed, by what it means
 * (`typed.terms`) or by name. Two with the same board show once; the search comes first, so one
 * hidden for that is still found by its name. */
export function savedBoards(
  plans: readonly PlanSummary[],
  index: CatalogIndex,
  terms: readonly Term[],
  typed: { text: string; terms?: readonly Term[] }
): PlanSummary[] {
  const finds = (p: PlanSummary) =>
    has(p, terms, index) &&
    (compMatches(p, typed.text, index) || (!!typed.terms && has(p, typed.terms, index)));
  const found = plans.filter((p) => p.saved && !p.empty && finds(p));
  return found.filter((p) => planWith(found, p.unit_ids, p.bonus_traits, '')?.id === p.id);
}

/** Portraits a saved plan's row shows. */
const PORTRAITS = 10;

/** A saved plan's distinct champions, the dearest first; the cheapest are left out when they don't
 * all fit. */
export function planFaces(index: CatalogIndex, plan: PlanSummary): string[] {
  return byCarries(index, [...new Set(plan.unit_ids)], []).slice(0, PORTRAITS);
}
