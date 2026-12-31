// Explorer's filters as cards in a chain: each is something the games have, or don't, joined to the
// one before by "and" or "or". "or" binds first, so a run of it is one choice among the rest.
import type { CatalogIndex } from '../catalog';
import { MAX_FILTERS, type Filter, type Part, type Table, type Term } from '../../contract';
import { MAX_HELD } from '../items';
import { termKey } from '../terms';

/** How many items a card can name, held or not. */
const MAX_ITEMS = 12;
/** The kinds an item can be picked from, in order. */
const PICKED = ['completed', 'emblem', 'artifact', 'radiant'] as const;

/** An item a champion holds, or doesn't. One that isn't on the card can be either. */
export interface CardItem {
  id: string;
  without: boolean;
}
/** One filter. */
export interface Card {
  term: Term;
  /** A champion's. */
  items: readonly CardItem[];
  /** Only games without it: a champion then at any star, whatever they hold. */
  without: boolean;
  /** Joined to the one before it by "or", not "and". */
  or: boolean;
}
export const wants = (term: Term, items: readonly CardItem[] = []): Card => ({
  term,
  items,
  without: false,
  or: false,
});

/** A champion as a filter with them starts, whatever they cost. */
export const twoStars = (id: string): Term => ({ kind: 'unit', id, star: 2, exact: true });
export const anyStar = (id: string): Term => ({ kind: 'unit', id, star: 1, exact: false });
export const isAnyStar = (term: Term) => term.kind === 'unit' && !term.exact && term.star === 1;

/** What a card asks of a board. */
function partsOf({ term, items, without }: Card): Part[] {
  if (without) return [{ ...(term.kind === 'unit' ? anyStar(term.id) : term), without }];
  const held = items.map((i): Part => ({ kind: 'item', on: term.id, ...i }));
  // At any star, whoever holds an item is there.
  const said = isAnyStar(term) && items.some((i) => !i.without);
  return said ? held : [{ ...term, without }, ...held];
}

/** The cards in the brackets an "or" puts them in, by their places. */
export function brackets(cards: readonly Card[]): number[][] {
  const all: number[][] = [];
  cards.forEach((c, at) => {
    const last = all.at(-1);
    if (c.or && last) last.push(at);
    else all.push([at]);
  });
  return all;
}

/** The cards as Rust counts them: every run of "or" is one filter. */
export function toFilters(cards: readonly Card[]): Filter[] {
  return brackets(cards).map((ats) => ({ any: ats.map((at) => ({ all: partsOf(cards[at]) })) }));
}

/** Whether an "or" joins it to one beside it. */
export const isEither = (cards: readonly Card[], at: number) => cards[at].or || !!cards[at + 1]?.or;
const sole = (cards: readonly Card[]) => cards.filter((_, at) => !isEither(cards, at));
/** What every game has because a card says so. */
export const termsAlone = (cards: readonly Card[]): Term[] =>
  sole(cards).flatMap((c) => partsOf(c).flatMap(({ without, ...term }) => (without ? [] : [term])));
/** An item every game has, whoever holds it: the question is who should. */
export const isOnAnyone = (cards: readonly Card[], at: number) => {
  const { term, without } = cards[at];
  return term.kind === 'item' && !term.on && !without && !isEither(cards, at);
};
export const isAboutHolders = (cards: readonly Card[]) =>
  cards.some((_, at) => isOnAnyone(cards, at));
const unitsOf = (cards: readonly Card[]) =>
  cards.flatMap((c) => (!c.without && c.term.kind === 'unit' ? [c.term.id] : []));
export const unitsAlone = (cards: readonly Card[]): string[] => unitsOf(sole(cards));
/** The champions some card wants, each once. */
export const unitsWanted = (cards: readonly Card[]): string[] => [...new Set(unitsOf(cards))];

const single = (cards: readonly Card[], test: (c: Card) => boolean) =>
  cards.findIndex((c, at) => !isEither(cards, at) && test(c));
/** The card that says a champion is there, or isn't; -1 when it's not one alone. */
export const cardOf = (cards: readonly Card[], unitId: string) =>
  single(cards, (c) => c.term.kind === 'unit' && c.term.id === unitId);

/** `items` with one more, held or not; null when there's no room for it. */
export function withItem(
  items: readonly CardItem[],
  id: string,
  without = false
): CardItem[] | null {
  const others = items.filter((i) => i.id !== id);
  // Held twice is two of it.
  const rest = !without && items.some((i) => i.id === id && !i.without) ? items : others;
  const full = !without && rest.filter((i) => !i.without).length >= MAX_HELD;
  if (full || rest.length >= MAX_ITEMS) return null;
  const at = rest === others ? items.findIndex((i) => i.id === id) : -1;
  return rest.toSpliced(at < 0 ? rest.length : at, 0, { id, without });
}

/** The boxes a card has for more of them: three with those there, and one while there's room. */
export function room(items: readonly CardItem[]): number {
  const more = items.length < MAX_ITEMS && items.filter((i) => !i.without).length < MAX_HELD;
  return Math.max(MAX_HELD - items.length, Number(more));
}
/** Every item by its kind, those a champion holds most first. */
export function itemsFor(index: CatalogIndex, table: Table | null, unitId: string) {
  const rows = table?.held.find((h) => h.unit_id === unitId)?.rows ?? table?.items ?? [];
  const boards = new Map(rows.map((r) => [r.id, r.boards]));
  const by = (id: string) => boards.get(id) ?? 0;
  const items = [...index.catalog.items].sort((a, b) => by(b.id) - by(a.id));
  return PICKED.map((kind) => ({
    kind,
    ids: items.filter((i) => i.kind === kind).map((i) => i.id),
  })).filter((s) => s.ids.length);
}

function onUnit(cards: readonly Card[], unitId: string, id: string, without: boolean) {
  const at = cardOf(cards, unitId);
  if (at >= 0 && !cards[at].without) {
    const items = withItem(cards[at].items, id, without);
    return items && cards.with(at, { ...cards[at], items });
  }
  // A card of their own would ask for the champion too.
  if (without) return null;
  return withNew(cards, at, wants(anyStar(unitId), [{ id, without }]));
}

const withNew = (cards: readonly Card[], at: number, card: Card): Card[] | null => {
  if (at >= 0) return cards.with(at, card);
  return cards.length < MAX_FILTERS ? [...cards, card] : null;
};

/** `cards` with one more thing; null when there's no room for it. An item on a champion goes on their
 * card. What is there already changes instead: a champion's star, a trait's breakpoint, and the very
 * same thing to being left out, or back. */
export function withTerm(cards: readonly Card[], term: Term, without = false): Card[] | null {
  if (term.kind === 'item' && term.on) return onUnit(cards, term.on, term.id, without);
  if (term.kind === 'unit') {
    const at = cardOf(cards, term.id);
    if (at < 0) return withNew(cards, at, { ...wants(term), without });
    const there = cards[at];
    if (without) return cards.with(at, { ...there, without });
    return cards.with(at, { ...there, term, without, items: there.without ? [] : there.items });
  }
  const at = single(cards, (c) => {
    if (c.term.kind !== term.kind || c.term.id !== term.id) return false;
    // Twice an item is two of it.
    if (termKey(c.term) === termKey(term)) return c.without || without || term.kind !== 'item';
    return term.kind === 'trait' && !c.without && !without;
  });
  return withNew(cards, at, { ...wants(term), without });
}

/** `cards` with all of `terms`; null when there's no room for them. */
export const withTerms = (cards: readonly Card[], terms: readonly Term[]): Card[] | null =>
  terms.reduce<Card[] | null>((all, term) => all && withTerm(all, term), [...cards]);

/** The items on anyone, on this champion; null when they can't hold them all. */
export function givenTo(cards: readonly Card[], unitId: string): Card[] | null {
  const given = cards.filter((_, at) => isOnAnyone(cards, at));
  const rest = cards.filter((c) => !given.includes(c));
  return withTerms(
    rest,
    given.map(({ term }) => ({ kind: 'item', id: term.id, on: unitId }))
  );
}

/** "and" to "or" before one of them, or back. */
export const joinCard = (cards: readonly Card[], at: number): Card[] =>
  at > 0 ? cards.with(at, { ...cards[at], or: !cards[at].or }) : [...cards];

/** Without one of them: those it stood between are joined as the looser of its two joins. */
export function dropCard(cards: readonly Card[], at: number): Card[] {
  const next = cards.at(at + 1);
  const rest = cards.toSpliced(at, 1);
  return next && at < rest.length ? rest.with(at, { ...next, or: next.or && cards[at].or }) : rest;
}

/** With one of them at another place, `to` counting without it. Between two that an "or" joins it's
 * a choice too; anywhere else it's "and". */
export function moveCard(cards: readonly Card[], from: number, to: number): Card[] {
  if (to === from) return [...cards];
  const rest = dropCard(cards, from);
  return rest.toSpliced(to, 0, { ...cards[from], or: !!rest[to]?.or });
}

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
  const spare = (id: string, but: string) => {
    const at = parts.indexOf(but);
    return parts.some((part, i) => part === id && i !== at);
  };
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
