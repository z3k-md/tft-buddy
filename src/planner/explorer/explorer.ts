// Explorer: the planner's other screen, a table of everything on the ranked boards some filters
// leave. They're a chain of cards, each with or without something, "and" or "or" between them: "or"
// binds first, so a run of it is one choice among the rest. Rust counts it
// (crates/link/src/boards/explorer/table.rs). Only what the player types or clicks: no shop, capture
// or match state (docs/compliance.md). The planner's board is one of the things to click.
import { computed, ref, shallowRef, type Ref } from 'vue';
import { useAnswers } from '../answers';
import type { PlannerBridge } from '../contract/bridge';
import type { CatalogIndex } from '../catalog';
import { toggleLevel } from '../levels';
import type { Filter, Levels, OverviewPack, Table, TableRow, Term } from '../contract/statsTypes';
import { less, termKey, termName } from '../terms';
import type { TermHit, TermSearch } from '../finder/termSearch';
import type { ItemKind } from '../contract/types';

// crates/link/src/boards/explorer/table.rs
export const MAX_FILTERS = 16;

/** With more champions whose items can be listed than this, they're a list by name. */
export const HOLDER_FACES = 5;
/** What Adjusted is, on hover. */
export const ADJUSTED =
  'Against boards of the same comp, final level and number of items · Few games count for less';

export const EXPLORER_TABS = ['champions', 'items', 'traits', 'comps'] as const;
export type ExplorerTab = (typeof EXPLORER_TABS)[number];
/** What the items listed can be; the rest are under all of them. */
export type ListedKind = Extract<ItemKind, 'completed' | 'emblem' | 'artifact' | 'radiant'> | 'all';

/** One line of the table. */
export interface ExplorerRow {
  key: string;
  id: string;
  /** What filtering by it adds; null for a comp. */
  term: Term | null;
  /** What leaving it out leaves out: a champion at any star, unless they're listed by star. */
  out: Term | null;
  name: string;
  /** A champion's star, or a trait's breakpoint. */
  at: number | null;
  holder: string | null;
  boards: number;
  /** The share of the games. */
  play: number;
  average: number | null;
  top4: number;
  win: number;
  adjusted: number | null;
  /** `adjusted` against that of all the games. */
  delta: number | null;
}
export type Column = 'name' | 'boards' | 'play' | 'average' | 'top4' | 'win' | 'adjusted' | 'delta';
export interface Sort {
  by: Column;
  /** The smallest first. */
  up: boolean;
}
const UP: readonly Column[] = ['name', 'average', 'adjusted', 'delta'];

/** One filter: only games with this, or without it. */
export interface Card {
  term: Term;
  without: boolean;
  /** Joined to the one before it by "or", not "and". */
  or: boolean;
}
export const wants = (term: Term): Card => ({ term, without: false, or: false });

/** A champion at one star, as a filter with them starts. */
export const twoStars = (id: string): Term => ({ kind: 'unit', id, star: 2, exact: true });
/** As one without them starts: a champion at another star would still be there. */
export const anyStar = (id: string): Term => ({ kind: 'unit', id, star: 1, exact: false });
export const isAnyStar = (term: Term) => term.kind === 'unit' && !term.exact && term.star === 1;
/** The star a search asks for, and no other. */
const oneStar = (term: Term): Term => (term.kind === 'unit' ? { ...term, exact: true } : term);

/** Whether an "or" joins it to one beside it. */
export const isEither = (cards: readonly Card[], at: number) => cards[at].or || !!cards[at + 1]?.or;
/** What every game has because a filter says so. */
const alone = (cards: readonly Card[]) =>
  cards.flatMap((c, at) => (c.without || isEither(cards, at) ? [] : [c.term]));
export const unitsAlone = (cards: readonly Card[]): string[] =>
  alone(cards).flatMap((t) => (t.kind === 'unit' ? [t.id] : []));
/** The champions some filter wants, each once. */
export const unitsWanted = (cards: readonly Card[]): string[] => [
  ...new Set(cards.flatMap((c) => (!c.without && c.term.kind === 'unit' ? [c.term.id] : []))),
];

/** The cards as Rust counts them: every run of "or" is one filter. */
export function toFilters(cards: readonly Card[]): Filter[] {
  const filters: Filter[] = [];
  for (const { term, without, or } of cards) {
    const choice = { ...term, without };
    const last = filters.at(-1);
    if (or && last) last.any.push(choice);
    else filters.push({ any: [choice] });
  }
  return filters;
}

/** `cards` with one more; null when there's no room for it. What is wanted already changes instead:
 * a champion its star, a trait its breakpoint, and the very same thing to being left out, or back. */
export function withCard(cards: readonly Card[], term: Term, without = false): Card[] | null {
  const is = (a: Term, b: Term) =>
    termKey(a) === termKey(b) || (a.id === b.id && (isAnyStar(a) || isAnyStar(b)));
  const single = (test: (c: Card) => boolean) =>
    cards.findIndex((c, at) => !isEither(cards, at) && test(c));
  const same = single((c) => c.without === without && termKey(c.term) === termKey(term));
  // Twice an item is two of it.
  if (same >= 0 && (without || term.kind !== 'item')) return [...cards];
  const at = single(({ term: there, without: out }) => {
    if (out !== without) return is(there, term);
    return !without && there.kind === term.kind && there.id === term.id && term.kind !== 'item';
  });
  if (at >= 0) return cards.with(at, { term, without, or: false });
  return cards.length < MAX_FILTERS ? [...cards, { term, without, or: false }] : null;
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

/** A search as cards. Its components are of one item, so they come as what they make. */
export function cardsFor(index: CatalogIndex, terms: readonly Term[]): Card[] {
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
  const each = rest.map(wants);
  // One that's asked for by name is already an item they make.
  const there = made.some((m) => rest.some((t) => t.kind === 'item' && t.id === m.id));
  return there ? each : [...each, ...made.map((term, i) => ({ ...wants(term), or: i > 0 }))];
}

/** The fewest games to be listed, to choose from. */
export const FEWEST = [10, 30, 100, 300, 1000, 3000] as const;
/** The one for so many games: enough of them that luck doesn't fill the top. */
export function fewestFor(games: number): number {
  const enough = Math.min(100, games * 0.005);
  return FEWEST.findLast((n) => n <= enough) ?? FEWEST[0];
}

export interface TableView {
  tab: ExplorerTab;
  /** Champions star by star. */
  split: boolean;
  /** Whose items; null for anyone's. */
  on: string | null;
  kind: ListedKind;
}

/** Everything in one tab, but what every game has because a filter says so. */
export function rowsOf(
  index: CatalogIndex,
  pack: OverviewPack | null,
  cards: readonly Card[],
  table: Table,
  { tab, split, on, kind }: TableView
): ExplorerRow[] {
  const wanted = alone(cards);
  const has = (kind: Term['kind'], id: string) =>
    wanted.some((t) => t.kind === kind && t.id === id && (t.kind !== 'item' || t.on === on));
  const row = (of: TableRow, name: string, term: Term | null, out = term): ExplorerRow => ({
    key: `${of.id} ${of.at ?? ''}`,
    id: of.id,
    term,
    out,
    name,
    at: of.at,
    holder: of.holder,
    boards: of.boards,
    play: of.boards / table.total.boards,
    average: of.average,
    top4: of.top4,
    win: of.win,
    adjusted: of.adjusted,
    delta: less(of.adjusted, table.total.adjusted),
  });
  switch (tab) {
    case 'champions':
      return table.stars.flatMap((r) => {
        const star = r.at ?? 0;
        if (!index.unit(r.id) || (!split && (star !== 2 || has('unit', r.id)))) return [];
        const term: Term = { kind: 'unit', id: r.id, star, exact: true };
        return [row(r, index.nameOf(r.id), term, split ? term : anyStar(r.id))];
      });
    case 'items': {
      const rows = on ? table.held.find((h) => h.unit_id === on)?.rows : table.items;
      return (rows ?? []).flatMap((r) => {
        const item = index.item(r.id);
        if (!item || item.kind === 'component' || has('item', r.id)) return [];
        if (kind !== 'all' && item.kind !== kind) return [];
        return [row(r, item.name, { kind: 'item', id: r.id, on })];
      });
    }
    case 'traits':
      return table.traits.flatMap((r) => {
        if (!index.trait(r.id) || has('trait', r.id)) return [];
        const term: Term = { kind: 'trait', id: r.id, count: r.at ?? 0 };
        return [row(r, termName(index, term), term)];
      });
    case 'comps':
      return table.comps.flatMap((r) => {
        const name = r.id ? pack?.comps.find((c) => c.key === r.id)?.name : 'Other';
        return name ? [row(r, name, null)] : [];
      });
  }
}

/** By one column; what has no number there goes last. */
export function sortRows(rows: readonly ExplorerRow[], { by, up }: Sort): ExplorerRow[] {
  const sign = up ? 1 : -1;
  return [...rows].sort((a, b) => {
    const [x, y] = [a[by], b[by]];
    if (x === null || y === null) return Number(x === null) - Number(y === null);
    const order = typeof x === 'string' ? x.localeCompare(y as string) : x - (y as number);
    return sign * order || b.boards - a.boards;
  });
}

export interface ExplorerOptions {
  index: Readonly<Ref<CatalogIndex | null>>;
  bridge: Pick<PlannerBridge, 'table'>;
  pack: Readonly<Ref<OverviewPack | null>>;
  search: Readonly<Ref<TermSearch | null>>;
}

interface Question {
  cards: Card[];
  levels: Levels | null;
}

export type Explorer = ReturnType<typeof useExplorer>;

export function useExplorer({ index, bridge, pack, search }: ExplorerOptions) {
  const open = ref(false);
  const cards = shallowRef<Card[]>([]);
  const levels = shallowRef<Levels | null>(null);
  const tab = ref<ExplorerTab>('champions');
  const split = ref(false);
  const kind = ref<ListedKind>('all');
  /** What a row adds says little of a whole comp, so those have a sort of their own. */
  const sorts = ref<Record<'comps' | 'rest', Sort>>({
    comps: { by: 'average', up: true },
    rest: { by: 'delta', up: true },
  });
  const sorted = computed(() => (tab.value === 'comps' ? 'comps' : 'rest'));
  const sort = computed({
    get: () => sorts.value[sorted.value],
    set: (to: Sort) => (sorts.value[sorted.value] = to),
  });
  /** The fewest games picked; null for as many as suit. */
  const fewest = ref<number | null>(null);

  const typed = ref('');
  const lit = ref(0);
  const text = computed({
    get: () => typed.value,
    set: (value) => {
      typed.value = value;
      lit.value = 0;
    },
  });
  /** A 5-cost too is at two stars here unless another is typed. */
  const starred = (term: Term) =>
    term.kind === 'unit' && !search.value?.hasStar(term) ? twoStars(term.id) : oneStar(term);
  /** The ranked boards don't say whose Collab it was. */
  const known = (term: Term) =>
    term.kind !== 'trait' || !index.value?.trait(term.id)?.lobby_dependent;
  const reading = computed(() => {
    const read = typed.value.trim() ? search.value?.read(typed.value, alone(cards.value)) : null;
    // A line that asks for what can't be answered isn't answered without it.
    const all = read && read.done.every(known) ? read.hits : [];
    const hits = all.filter((h) => !h.comp && known(h.term));
    return {
      done: (read?.done ?? []).map(starred),
      hits: hits.map((h): TermHit => ({ ...h, term: starred(h.term) })),
    };
  });
  /** The cards with all of `terms`, each one's items on it; null when there's no room for them. */
  const withAll = (terms: readonly Term[]) =>
    terms.reduce<Card[] | null>(
      (all, term) => all && withCard(all, placed(term, all)),
      cards.value
    );
  /** There's no room for what's typed. */
  const full = computed(() => {
    const { done, hits } = reading.value;
    const hit = hits[lit.value];
    return !!hit && !withAll([...done, hit.term]);
  });
  const hits = computed(() => (full.value ? [] : reading.value.hits));
  /** Whether a row's With or Without can be added. */
  const fits = (term: Term, without = false) => !!withCard(cards.value, term, without);

  function change(next: Card[] | null) {
    if (!next) return;
    cards.value = next;
    text.value = '';
  }
  /** An item searched for goes on the last champion wanted; an emblem says nothing of who. */
  function placed(term: Term, among: readonly Card[]): Term {
    if (term.kind !== 'item' || term.on || index.value?.item(term.id)?.kind === 'emblem')
      return term;
    return { ...term, on: unitsAlone(among).at(-1) ?? null };
  }
  const add = (term: Term, without = false) => change(withCard(cards.value, term, without));
  function take(hit: TermHit | undefined = hits.value[lit.value]) {
    if (hit) change(withAll([...reading.value.done, hit.term]));
  }
  const put = (at: number, card: Partial<Card>) =>
    change(cards.value.with(at, { ...cards.value[at], ...card }));
  /** Wanted, or left out: a champion then at any star, unless it's one other than they start at. */
  function flip(at: number) {
    const { term, without } = cards.value[at];
    const [from, to] = [twoStars, anyStar].map((of) => of(term.id));
    const [is, then] = without ? [to, from] : [from, to];
    put(at, { without: !without, term: termKey(term) === termKey(is) ? then : term });
  }
  const drop = (at: number) => change(dropCard(cards.value, at));

  /** Who an item can be on: the champions wanted, and whoever it's on. */
  function holders(term: Term): (string | null)[] {
    const on = term.kind === 'item' && term.on ? [term.on] : [];
    return [...new Set([...unitsWanted(cards.value), ...on]), null];
  }
  /** A term's own next one: a trait's breakpoint, or who holds the item. */
  function turn(at: number) {
    const { term } = cards.value[at];
    if (term.kind === 'item') {
      const all = holders(term);
      put(at, { term: { ...term, on: all[(all.indexOf(term.on) + 1) % all.length] } });
    } else if (term.kind === 'trait') {
      const steps = index.value?.trait(term.id)?.breakpoints ?? [];
      const count = steps[(steps.indexOf(term.count) + 1) % steps.length] ?? term.count;
      put(at, { term: { ...term, count } });
    }
  }

  /** All of them, or null when there's no room. */
  const withUnits = (ids: readonly string[]) =>
    withAll(ids.filter((id) => !unitsAlone(cards.value).includes(id)).map(twoStars));
  const addUnits = (ids: readonly string[]) => change(withUnits(ids));
  /** A champion as a filter of its own, or no longer. */
  function toggleUnit(id: string) {
    const all = cards.value;
    const at = all.findIndex(
      (c, i) => !c.without && !isEither(all, i) && c.term.kind === 'unit' && c.term.id === id
    );
    if (at >= 0) drop(at);
    else addUnits([id]);
  }

  /** What the last search brought along was. */
  let brought = '';
  /** Opens it, on what is searched for if that's new. */
  function enter(terms: readonly Term[], at: Levels | null) {
    open.value = true;
    const key = JSON.stringify([terms, at]);
    if (!index.value || (!terms.length && !at) || key === brought) return;
    brought = key;
    levels.value = at;
    // A search for any star doesn't say which.
    const all = terms.filter(known).map((t) => (isAnyStar(t) ? twoStars(t.id) : oneStar(t)));
    change(cardsFor(index.value, all));
  }

  const boards = () => pack.value?.explorer_boards ?? null;
  const ranked = computed(() => !!boards());
  const answers = useAnswers<Question, Question & { from: string | null; table: Table }>(
    async (q) => ({
      ...q,
      from: boards(),
      table: await bridge.table(toFilters(q.cards), q.levels),
    }),
    () => ({ cards: cards.value, levels: levels.value }),
    JSON.stringify,
    boards,
    computed(() => open.value && ranked.value)
  );
  /** Never one from other boards: the ranks and regions beside it are these ones'. */
  const answer = computed(() => {
    const last = answers.result.value;
    return last && last.from === boards() ? last : null;
  });

  /** The champion whose items are listed, among those the filters want; null for anyone's. */
  const picked = ref<string | null | undefined>(undefined);
  const held = computed(() => {
    const { table, cards = [] } = answer.value ?? {};
    const there = table?.held.map((h) => h.unit_id) ?? [];
    return [...new Set([...unitsWanted(cards).filter((id) => there.includes(id)), ...there])];
  });
  const on = computed({
    get: () => {
      const want = picked.value;
      if (want === null || (want && held.value.includes(want))) return want;
      return held.value[0] ?? null;
    },
    set: (id) => (picked.value = id),
  });

  const every = computed(() => {
    const { value } = answer;
    if (!index.value || !value) return [];
    const view = { tab: tab.value, split: split.value, on: on.value, kind: kind.value };
    return rowsOf(index.value, pack.value, value.cards, value.table, view);
  });
  const least = computed(() => fewest.value ?? fewestFor(answer.value?.table.total.boards ?? 0));
  const rows = computed(() =>
    sortRows(
      every.value.filter((r) => r.boards >= least.value),
      sort.value
    )
  );

  return {
    open,
    cards,
    levels,
    tab,
    split,
    kind,
    sort,
    fewest,
    least,
    text,
    hits,
    full,
    fits,
    withUnits,
    lit,
    on,
    held,
    rows,
    /** How many more a lower choice of the fewest games would list. */
    hidden: computed(
      () => every.value.filter((r) => r.boards >= FEWEST[0]).length - rows.value.length
    ),
    table: computed(() => answer.value?.table ?? null),
    ranked,
    busy: answers.busy,
    error: answers.error,
    retry: answers.retry,
    add,
    take,
    put,
    flip,
    join: (at: number) => change(joinCard(cards.value, at)),
    carry: (from: number, to: number) => change(moveCard(cards.value, from, to)),
    drop,
    turn,
    toggleUnit,
    addUnits,
    enter,
    clear: () => {
      levels.value = null;
      change([]);
    },
    pickLevel: (at: number) => (levels.value = toggleLevel(levels.value, at)),
    sortBy: (by: Column) => {
      const { by: last, up } = sort.value;
      sort.value = { by, up: last === by ? !up : UP.includes(by) };
    },
    step: (by: 1 | -1) => {
      const at = EXPLORER_TABS.indexOf(tab.value) + by + EXPLORER_TABS.length;
      tab.value = EXPLORER_TABS[at % EXPLORER_TABS.length];
    },
    move: (by: 1 | -1) => {
      lit.value = Math.max(0, Math.min(hits.value.length - 1, lit.value + by));
    },
    erase: () => {
      if (cards.value.length) drop(cards.value.length - 1);
    },
    /** Esc: the text goes; false when there's none. */
    back: (): boolean => {
      const some = !!typed.value;
      text.value = '';
      return some;
    },
  };
}
