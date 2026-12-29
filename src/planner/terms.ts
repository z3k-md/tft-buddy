// What the search is about: the terms in its bar. Pure rules, shared by the bar, its matches and
// the tabs. Only what the player types or clicks: nothing from a live match (docs/compliance.md).
import type { CatalogIndex } from './catalog';
import type { Term } from './statsTypes';
import { styleFor } from './tally';
import type { CatalogUnit } from './types';

// crates/link/src/boards/explorer
export const MAX_TERMS = 6;

/** The star a champion is mostly played at. */
export const usualStar = (unit: Pick<CatalogUnit, 'cost'>) => (unit.cost >= 5 ? 1 : 2);

/** A champion as a term. */
export const unitTerm = (index: CatalogIndex, id: string): Term => ({
  kind: 'unit',
  id,
  star: usualStar(index.unit(id) ?? { cost: 1 }),
});

/** An item, or a component. */
export const itemTerm = (index: CatalogIndex, id: string): Term => ({
  kind: index.item(id)?.kind === 'component' ? 'component' : 'item',
  id,
});

/** "Kayle", "Infinity Edge", "5 Pentakill". */
export function termName(index: CatalogIndex, term: Term): string {
  if (term.kind !== 'trait') return index.nameOf(term.id);
  return `${term.count} ${index.trait(term.id)?.name ?? term.id}`;
}

export const termKey = (term: Term): string => Object.values(term).join(' ');

/** The breakpoint `n` of a trait reaches, or its first. */
export function stepTo(index: CatalogIndex, traitId: string, n: number): number {
  const steps = index.trait(traitId)?.breakpoints ?? [];
  return steps.findLast((at) => at <= n) ?? steps[0] ?? n;
}

/** `terms` with `more`: a champion's star or a trait's breakpoint takes the place of the one there.
 * Past the most there can be, the first go. */
export function mergeTerms(terms: readonly Term[], more: readonly Term[]): Term[] {
  const all = [...terms];
  for (const term of more) {
    const once = term.kind === 'unit' || term.kind === 'trait';
    const at = once ? all.findIndex((t) => t.kind === term.kind && t.id === term.id) : -1;
    if (at < 0) all.push(term);
    else all[at] = term;
  }
  return all.slice(-MAX_TERMS);
}

/** A term clicked on the page. The trait at the breakpoint it's at comes off again, and an item
 * takes the place of the components that made it. */
export function toggleTerm(terms: readonly Term[], term: Term): Term[] {
  const key = termKey(term);
  if (term.kind === 'trait' && terms.some((t) => termKey(t) === key))
    return terms.filter((t) => termKey(t) !== key);
  const kept = term.kind === 'item' ? terms.filter((t) => t.kind !== 'component') : terms;
  return mergeTerms(kept, [term]);
}

/** A delta is one average less another, both as shown. */
export function less(average: number | null, than: number | null): number | null {
  if (average === null || than === null) return null;
  return Math.round((average - than) * 100) / 100;
}

/** The game's colour for a trait at a breakpoint, 1 to 5. */
export function styleOf(
  index: CatalogIndex,
  traitId: string,
  count: number,
  styleAt: (traitId: string, count: number) => number | null
): number {
  const steps = index.trait(traitId)?.breakpoints ?? [];
  return styleAt(traitId, count) ?? styleFor(steps, steps.filter((at) => at <= count).length);
}
