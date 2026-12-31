// Explorer: the planner's other screen, a table of everything on the ranked boards some filters
// leave. Every filter has to hold; one takes any of its terms, or none of them. Rust counts it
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
export const MAX_ANY = 16;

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

/** The champion a filter is about, when it's one alone. */
const alone = (f: Filter) => (f.any.length === 1 && !f.without ? f.any[0] : null);
/** A champion as a filter starts: at two stars or better, whatever it costs. */
export const twoStars = (id: string): Term => ({ kind: 'unit', id, star: 2, exact: false });
/** A champion's star as a filter with or without it starts: without it is without it at any. */
function suited(term: Term, without: boolean): Term {
  const [from, to] = without ? [2, 1] : [1, 2];
  return term.kind === 'unit' && !term.exact && term.star === from ? { ...term, star: to } : term;
}
const filterKey = (f: Filter) => `${f.without} ${f.any.map(termKey).join(',')}`;
/** The champions every game has because a filter says so. */
export const unitsAlone = (filters: readonly Filter[]): string[] =>
  filters.flatMap((f) => {
    const term = alone(f);
    return term?.kind === 'unit' ? [term.id] : [];
  });
/** The champions some filter wants, each once. */
export const unitsWanted = (filters: readonly Filter[]): string[] => [
  ...new Set(
    filters.flatMap((f) =>
      f.without ? [] : f.any.flatMap((t) => (t.kind === 'unit' ? [t.id] : []))
    )
  ),
];

/** `filters` with one more; null when there's no room for it. What is wanted already changes instead:
 * a champion its star, a trait its breakpoint, and the very same thing to being left out, or back. */
export function withFilter(
  filters: readonly Filter[],
  term: Term,
  without = false
): Filter[] | null {
  const added: Filter = { any: [without ? suited(term, true) : term], without };
  const same = filters.findIndex((f) => filterKey(f) === filterKey(added));
  // Twice an item is two of it.
  if (same >= 0 && (without || term.kind !== 'item')) return [...filters];
  const at = filters.findIndex((f) => {
    if (f.any.length !== 1) return false;
    const [there] = f.any;
    if (f.without !== without) return termKey(suited(there, true)) === termKey(suited(term, true));
    return !without && there.kind === term.kind && there.id === term.id && term.kind !== 'item';
  });
  if (at >= 0) return filters.map((f, i) => (i === at ? added : f));
  return filters.length < MAX_FILTERS ? [...filters, added] : null;
}

/** One filter with another term it takes. */
export function orTerm(filters: readonly Filter[], at: number, term: Term): Filter[] {
  if (filters[at]?.without) term = suited(term, true);
  return filters.map((f, i) => {
    const there = f.any.some((t) => termKey(t) === termKey(term));
    return i !== at || there || f.any.length >= MAX_ANY ? f : { ...f, any: [...f.any, term] };
  });
}

/** The filters without one term; a filter with none left goes. */
export const dropTerm = (filters: readonly Filter[], at: number, nth: number): Filter[] =>
  filters.flatMap((f, i) => {
    if (i !== at) return [f];
    const any = f.any.filter((_, n) => n !== nth);
    return any.length ? [{ ...f, any }] : [];
  });

/** A search as filters. Its components are of one item, so they come as what they make. */
export function filtersFor(index: CatalogIndex, terms: readonly Term[]): Filter[] {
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
  const each = rest.map((term) => ({ any: [term], without: false }));
  // One that's asked for by name is already an item they make.
  const there = made.some((m) => rest.some((t) => t.kind === 'item' && t.id === m.id));
  return made.length && !there ? [...each, { any: made, without: false }] : each;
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
  filters: readonly Filter[],
  table: Table,
  { tab, split, on, kind }: TableView
): ExplorerRow[] {
  const wanted = filters.flatMap((f) => alone(f) ?? []);
  const has = (kind: Term['kind'], id: string) =>
    wanted.some((t) => t.kind === kind && t.id === id && (t.kind !== 'item' || t.on === on));
  const row = (of: TableRow, name: string, term: Term | null): ExplorerRow => ({
    key: `${of.id} ${of.at ?? ''}`,
    id: of.id,
    term,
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
      return (split ? table.stars : table.units).flatMap((r) => {
        if (!index.unit(r.id) || (!split && has('unit', r.id))) return [];
        const star = r.at ?? 2;
        const exact = r.at !== null && star < 3;
        return [row(r, index.nameOf(r.id), { kind: 'unit', id: r.id, star, exact })];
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
  filters: Filter[];
  levels: Levels | null;
}

export type Explorer = ReturnType<typeof useExplorer>;

export function useExplorer({ index, bridge, pack, search }: ExplorerOptions) {
  const open = ref(false);
  const filters = shallowRef<Filter[]>([]);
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
  /** The filter the next term goes into, as another it takes. */
  const into = ref<number | null>(null);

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
    term.kind === 'unit' && !search.value?.hasStar(term) ? twoStars(term.id) : term;
  /** The ranked boards don't say whose Collab it was. */
  const known = (term: Term) =>
    term.kind !== 'trait' || !index.value?.trait(term.id)?.lobby_dependent;
  const reading = computed(() => {
    const wanted = filters.value.flatMap((f) => alone(f) ?? []);
    const read = typed.value.trim() ? search.value?.read(typed.value, wanted) : null;
    // A line that asks for what can't be answered isn't answered without it.
    const all = read && read.done.every(known) ? read.hits : [];
    const hits = all.filter((h) => !h.comp && known(h.term));
    return {
      done: (read?.done ?? []).map(starred),
      hits: hits.map((h): TermHit => ({ ...h, term: starred(h.term) })),
    };
  });
  /** The filters with all of `terms`, each one's items on it; null when there's no room for them. */
  const withAll = (terms: readonly Term[]) =>
    terms.reduce<Filter[] | null>(
      (all, term) => all && withFilter(all, placed(term, all)),
      filters.value
    );
  /** There's no room for what's typed. */
  const full = computed(() => {
    const { done, hits } = reading.value;
    const hit = hits[lit.value];
    return !!hit && into.value === null && !withAll([...done, hit.term]);
  });
  const hits = computed(() => (full.value ? [] : reading.value.hits));
  /** Whether a row's With or Without can be added. */
  const fits = (term: Term, without = false) =>
    (into.value !== null && !without) || !!withFilter(filters.value, term, without);

  function change(next: Filter[]) {
    if (next.length < filters.value.length) into.value = null;
    filters.value = next;
    text.value = '';
  }
  /** An item searched for goes on the last champion wanted; an emblem says nothing of who. */
  function placed(term: Term, among: readonly Filter[]): Term {
    if (term.kind !== 'item' || term.on || index.value?.item(term.id)?.kind === 'emblem')
      return term;
    const holder = among.flatMap((f) => alone(f) ?? []).findLast((t) => t.kind === 'unit');
    return { ...term, on: holder?.id ?? null };
  }
  function add(term: Term, without = false) {
    const at = into.value;
    if (at === null || without) {
      const next = withFilter(filters.value, term, without);
      return next ? change(next) : undefined;
    }
    change(orTerm(filters.value, at, term));
    into.value = null;
  }
  function take(hit: TermHit | undefined = hits.value[lit.value]) {
    if (!hit) return;
    const terms = [...reading.value.done, hit.term];
    if (into.value === null) {
      const next = withAll(terms);
      if (next) change(next);
    } else for (const term of terms) add(placed(term, filters.value));
  }
  const put = (at: number, nth: number, term: Term) =>
    change(
      filters.value.map((f, i) =>
        i === at ? { ...f, any: f.any.map((t, n) => (n === nth ? term : t)) } : f
      )
    );
  /** Wanted, or left out. */
  const flip = (at: number) =>
    change(
      filters.value.map((f, i) => {
        const without = !f.without;
        return i === at ? { any: f.any.map((t) => suited(t, without)), without } : f;
      })
    );
  const drop = (at: number, nth: number) => change(dropTerm(filters.value, at, nth));

  /** Who an item can be on: the champions wanted, and whoever it's on. */
  function holders(term: Term): (string | null)[] {
    const on = term.kind === 'item' && term.on ? [term.on] : [];
    return [...new Set([...unitsWanted(filters.value), ...on]), null];
  }
  /** A term's own next one: a trait's breakpoint, or who holds the item. */
  function turn(at: number, nth: number) {
    const term = filters.value[at].any[nth];
    if (term.kind === 'item') {
      const all = holders(term);
      put(at, nth, { ...term, on: all[(all.indexOf(term.on) + 1) % all.length] });
    } else if (term.kind === 'trait') {
      const steps = index.value?.trait(term.id)?.breakpoints ?? [];
      const count = steps[(steps.indexOf(term.count) + 1) % steps.length] ?? term.count;
      put(at, nth, { ...term, count });
    }
  }

  /** All of them, or null when there's no room. */
  const withUnits = (ids: readonly string[]) =>
    withAll(ids.filter((id) => !unitsAlone(filters.value).includes(id)).map(twoStars));
  function addUnits(ids: readonly string[]) {
    const next = withUnits(ids);
    if (next) change(next);
  }
  /** A champion as a filter of its own, or no longer. */
  function toggleUnit(id: string) {
    const at = filters.value.findIndex((f) => unitsAlone([f]).includes(id));
    if (at >= 0) drop(at, 0);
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
    const all = terms.filter(known).map((t) => suited(t, false));
    change(filtersFor(index.value, all));
  }

  const boards = () => pack.value?.explorer_boards ?? null;
  const ranked = computed(() => !!boards());
  const answers = useAnswers<Question, Question & { from: string | null; table: Table }>(
    async (q) => ({ ...q, from: boards(), table: await bridge.table(q.filters, q.levels) }),
    () => ({ filters: filters.value, levels: levels.value }),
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
    const { table, filters = [] } = answer.value ?? {};
    const there = table?.held.map((h) => h.unit_id) ?? [];
    return [...new Set([...unitsWanted(filters).filter((id) => there.includes(id)), ...there])];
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
    return rowsOf(index.value, pack.value, value.filters, value.table, view);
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
    filters,
    levels,
    tab,
    split,
    kind,
    sort,
    fewest,
    least,
    into,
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
      const at = filters.value.length - 1;
      if (at >= 0) drop(at, filters.value[at].any.length - 1);
    },
    /** Esc: the text goes, then the "or"; false when there's neither. */
    back: (): boolean => {
      if (typed.value) text.value = '';
      else if (into.value !== null) into.value = null;
      else return false;
      return true;
    },
  };
}
