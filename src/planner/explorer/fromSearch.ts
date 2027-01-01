// What is searched for, as Explorer's filters.
import type { Term } from '../../contract';
import type { CatalogIndex } from '../catalog';
import { isAnyStar, twoStars, wants, withTerm, type Card } from './cards';

/** The ranked boards don't say whose Collab it was. */
export const isCounted = (index: CatalogIndex, term: Term) =>
  term.kind !== 'trait' || !index.trait(term.id)?.lobby_dependent;

/** A search as cards. Its components are of one item, so they come as what they make. */
export function cardsFor(index: CatalogIndex, searched: readonly Term[]): Card[] {
  const terms = searched
    .filter((t) => isCounted(index, t))
    // A search for any star doesn't say which.
    .map((t) => (isAnyStar(t) ? twoStars(t.id) : t.kind === 'unit' ? { ...t, exact: true } : t));
  const parts = terms.flatMap((t) => (t.kind === 'component' ? [t.id] : []));
  const spare = (id: string, but: string) =>
    parts.some((part, i) => part === id && i !== parts.indexOf(but));
  const made = index.catalog.items.flatMap(({ id, components }): Term[] => {
    const [a, b] = components ?? [];
    return a && b && parts.includes(a) && spare(b, a) ? [{ kind: 'item', id, on: null }] : [];
  });
  const rest = made.length ? terms.filter((t) => t.kind !== 'component') : terms;
  const each = rest.reduce<Card[]>((all, term) => withTerm(all, term) ?? all, []);
  // One that's asked for by name is already an item they make.
  const there = made.some((m) => rest.some((t) => t.kind === 'item' && t.id === m.id));
  return there ? each : [...each, ...made.map((term, i) => ({ ...wants(term), or: i > 0 }))];
}
