// What a click on one of the search's terms turns it to.
import type { CatalogIndex } from '../catalog';
import type { Term } from '../../contract';
import { unitsOf, usualStar } from '../terms';

/** `terms` with a champion at `star`, or better; three is the most there is, so it's never only
 * that. */
export const atStar = (terms: readonly Term[], id: string, star: number, exact: boolean): Term[] =>
  terms.map((t) =>
    t.kind === 'unit' && t.id === id ? { ...t, star, exact: exact && star < 3 } : t
  );
/** A champion at its usual star or better again. */
export const atUsualStar = (index: CatalogIndex, terms: readonly Term[], id: string): Term[] =>
  atStar(terms, id, usualStar(index.unit(id) ?? { cost: 1 }), false);
/** Whether a champion is there at `star` and no other. */
export const isAtStar = (terms: readonly Term[], id: string, star: number): boolean =>
  unitsOf(terms).some((u) => u.id === id && u.star === star && (u.exact || star === 3));

const after = <T>(all: readonly T[], one: T): T | undefined =>
  all[(all.indexOf(one) + 1) % all.length];

/** A term's own next one: a star more, the trait's next breakpoint or who holds the item, round to
 * the first; null for a component, which has none. */
export function nextTerm(index: CatalogIndex, terms: readonly Term[], at: number): Term | null {
  const term = terms[at];
  switch (term.kind) {
    case 'unit':
      return atStar([term], term.id, (term.star % 3) + 1, term.exact)[0];
    case 'item': {
      const holders = [...new Set(unitsOf(terms).map((u) => u.id)), null];
      return { ...term, on: after(holders, term.on) ?? null };
    }
    case 'trait': {
      const steps = index.trait(term.id)?.breakpoints ?? [];
      return { ...term, count: after(steps, term.count) ?? term.count };
    }
    case 'component':
      return null;
  }
}
