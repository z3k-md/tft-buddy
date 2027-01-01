// What the search is about: the terms in its bar. Pure rules, shared by the bar, its matches and
// the tabs. Only what the player types or clicks: nothing from a live match (docs/compliance.md).
import type { CatalogIndex } from '../catalog';
import { MAX_TERMS, type Term } from '../../contract';

/** The star a champion is mostly played at. */
export const usualStar = (index: CatalogIndex, id: string) =>
  (index.unit(id)?.cost ?? 1) >= 5 ? 1 : 2;

/** A champion as a term. */
export const unitTerm = (index: CatalogIndex, id: string): Term => ({
  kind: 'unit',
  id,
  star: usualStar(index, id),
  exact: false,
});

/** An item whoever holds it, or a component. */
export const itemTerm = (index: CatalogIndex, id: string): Term =>
  index.item(id)?.kind === 'component' ? { kind: 'component', id } : { kind: 'item', id, on: null };

/** "Kayle", "Infinity Edge", "5 Pentakill". */
export function termName(index: CatalogIndex, term: Term): string {
  if (term.kind !== 'trait') return index.nameOf(term.id);
  return `${term.count} ${index.trait(term.id)?.name ?? term.id}`;
}

/** The same, with a star it isn't usually searched at: "3★ Kayle", "1★+ Kayle". */
export function termText(index: CatalogIndex, term: Term): string {
  const name = termName(index, term);
  if (term.kind !== 'unit') return name;
  if (term.exact || term.star === 3) return `${term.star}★ ${name}`;
  return term.star === usualStar(index, term.id) ? name : `${term.star}★+ ${name}`;
}

/** Two terms with the same are one, however their fields are ordered. */
export const termKey = (term: Term): string => Object.entries(term).sort().join(' ');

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

type UnitTerm = Extract<Term, { kind: 'unit' }>;
export const unitsOf = (terms: readonly Term[]): UnitTerm[] =>
  terms.filter((t) => t.kind === 'unit');
/** The champion among them, when there's one and no other. */
export function onlyUnit(terms: readonly Term[]): UnitTerm | null {
  const [unit, ...more] = unitsOf(terms);
  return unit && !more.length ? unit : null;
}
/** The ids of the items among them, one for each copy. */
export const itemsOf = (terms: readonly Term[]): string[] =>
  terms.flatMap((t) => (t.kind === 'item' ? [t.id] : []));

/** `terms` with `more`, as `mergeTerms`: an item goes on the last champion there, and the first
 * champion takes the items already there. An emblem says nothing of who holds it. */
export function joinTerms(
  index: CatalogIndex,
  terms: readonly Term[],
  more: readonly Term[]
): Term[] {
  const held = (term: Term, on: string | undefined): Term =>
    on && term.kind === 'item' && !term.on && index.item(term.id)?.kind !== 'emblem'
      ? { ...term, on }
      : term;
  let all = [...terms];
  for (const term of more) {
    const holder = unitsOf(all).at(-1)?.id;
    if (term.kind === 'unit' && !holder) all = all.map((t) => held(t, term.id));
    all = mergeTerms(all, [held(term, holder)]);
  }
  return letGo(all);
}

/** An item whose champion is gone is anyone's. */
export function letGo(terms: readonly Term[]): Term[] {
  const there = new Set(unitsOf(terms).map((u) => u.id));
  return terms.map((t) => (t.kind === 'item' && t.on && !there.has(t.on) ? { ...t, on: null } : t));
}

/** A term clicked on the page. The trait at the breakpoint it's at comes off again, and an item
 * takes the place of the components that made it. */
export function pickTerm(index: CatalogIndex, terms: readonly Term[], term: Term): Term[] {
  const key = termKey(term);
  if (term.kind === 'trait' && terms.some((t) => termKey(t) === key))
    return terms.filter((t) => termKey(t) !== key);
  const kept = term.kind === 'item' ? terms.filter((t) => t.kind !== 'component') : terms;
  return joinTerms(index, kept, [term]);
}
