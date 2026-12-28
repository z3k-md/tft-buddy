// What Explorer is asked about: the terms in its bar. Pure rules, shared by the bar, its search and
// the page. Only what the player types or clicks: nothing from a live match (docs/compliance.md).
import type { CatalogIndex } from './catalog';
import type { CompBoard } from './comp';
import type { CompRow, Term } from './statsTypes';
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

/** Everyone on a comp's board, its carriers first: the order they are placed in. */
export const teamOf = (row: CompRow): string[] => [
  ...row.carriers.map((c) => c.unit_id),
  ...row.unit_ids,
];

/** What "Copy to planner" makes of a comp. */
export const boardOf = (index: CatalogIndex, row: CompRow): CompBoard => ({
  unit_ids: teamOf(row),
  bonus_traits: row.carriers
    .flatMap((c) => c.item_ids)
    .flatMap((id) => index.item(id)?.grants_trait ?? []),
});

export interface ActiveTrait {
  id: string;
  name: string;
  count: number;
  style: number;
}

/** The traits a comp's board has on, the deepest first. Its emblems aren't all known, so the ones
 * its boards were picked by (`typed`, and its own) stand where those had them. */
export function activeTraits(
  index: CatalogIndex,
  row: CompRow,
  typed: readonly Term[],
  styleAt: (traitId: string, count: number) => number | null
): ActiveTrait[] {
  const known = new Map(row.depth ? [[row.depth.trait_id, row.depth.count]] : []);
  for (const t of typed) if (t.kind === 'trait') known.set(t.id, t.count);
  const counts = new Map([...known.keys()].map((id) => [id, 0]));
  for (const unit of teamOf(row))
    for (const id of index.unit(unit)?.traits ?? []) counts.set(id, (counts.get(id) ?? 0) + 1);
  return [...counts]
    .flatMap(([id, n]) => {
      const trait = index.trait(id);
      const at = known.get(id) ?? trait?.breakpoints.findLast((b) => b <= n);
      if (!trait || trait.unique || !at) return [];
      return [{ id, name: trait.name, count: at, style: styleOf(index, id, at, styleAt) }];
    })
    .sort((a, b) => b.style - a.style || b.count - a.count);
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
