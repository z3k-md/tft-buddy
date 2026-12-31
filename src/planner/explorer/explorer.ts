// Explorer: the planner's other screen, a table of everything on the ranked boards some filters
// leave (cards.ts). Rust counts it (crates/link/src/boards/explorer/table.rs). Only what the player
// types or clicks: no shop, capture or match state (docs/compliance.md). The planner's board is one
// of the things to click.
import { computed, ref, shallowRef, type Ref } from 'vue';
import { useAnswers } from '../answers';
import type { PlannerBridge } from '../contract/bridge';
import type { CatalogIndex } from '../catalog';
import {
  anyStar,
  cardOf,
  cardsFor,
  dropCard,
  givenTo,
  isAboutHolders,
  isAnyStar,
  joinCard,
  MAX_FILTERS,
  MAX_HELD,
  moveCard,
  termsAlone,
  toFilters,
  twoStars,
  unitsAlone,
  unitsWanted,
  withItem,
  withTerm,
  type Card,
} from './cards';
import { toggleLevel } from '../levels';
import type {
  HolderRow,
  Levels,
  OverviewPack,
  Table,
  TableRow,
  Term,
} from '../contract/statsTypes';
import { less, termName } from '../terms';
import type { TermHit, TermSearch } from '../finder/termSearch';
import type { ItemKind } from '../contract/types';

/** With more champions whose items can be listed than this, they're a list by name. */
export const HOLDER_FACES = 5;
/** What Adjusted is, on hover. */
export const ADJUSTED =
  'Against boards of the same comp, final level and number of items · Few games count for less';

export const EXPLORER_TABS = ['champions', 'items', 'traits', 'comps'] as const;
export type ExplorerTab = (typeof EXPLORER_TABS)[number];
/** What the items listed can be; the rest are under all of them. */
export type ListedKind = Extract<ItemKind, 'completed' | 'emblem' | 'artifact' | 'radiant'> | 'all';
export const ITEM_LABELS: Record<ListedKind, string> = {
  all: 'All',
  completed: 'Craftable',
  emblem: 'Emblems',
  artifact: 'Artifacts',
  radiant: 'Radiants',
};

/** One line of the table. */
export interface ExplorerRow {
  key: string;
  id: string;
  /** What filtering by it adds; null for a comp. */
  term: Term | null;
  /** What leaving it out leaves out: a champion at any star, so null where they're by star. */
  out: Term | null;
  name: string;
  /** A champion's star, or a trait's breakpoint. */
  at: number | null;
  holder: string | null;
  boards: number;
  /** The share of the games, or of a champion's builds when it's listed for what it holds. */
  play: number;
  average: number | null;
  top4: number | null;
  win: number | null;
  adjusted: number | null;
  /** Of who holds an item: how they place without it. */
  without: number | null;
  /** `adjusted` against that of all the games, or against `without`. */
  delta: number | null;
}
export type Column =
  'name' | 'boards' | 'play' | 'average' | 'top4' | 'win' | 'adjusted' | 'without' | 'delta';
export interface Sort {
  by: Column;
  /** The smallest first. */
  up: boolean;
}
const UP: readonly Column[] = ['name', 'average', 'adjusted', 'without', 'delta'];

/** The star a search asks for, and no other. */
const oneStar = (term: Term): Term => (term.kind === 'unit' ? { ...term, exact: true } : term);

/** The fewest games to be listed, to choose from. */
export const FEWEST = [10, 30, 100, 300, 1000, 3000] as const;
/** The fewest builds with an item to list a champion for it, however rare it is. */
const FEWEST_HELD: (typeof FEWEST)[number] = 30;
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

/** A champion by what the items asked for do for it. */
function holderRow(index: CatalogIndex, of: HolderRow): ExplorerRow | null {
  const id = of.unit_id;
  if (!index.unit(id)) return null;
  return {
    key: id,
    id,
    term: twoStars(id),
    out: null,
    name: index.nameOf(id),
    at: null,
    holder: null,
    boards: of.boards,
    play: of.share,
    average: null,
    top4: null,
    win: null,
    adjusted: of.with,
    without: of.without,
    delta: less(of.with, of.without),
  };
}

/** Everything in one tab, but what every game has because a filter says so. */
export function rowsOf(
  index: CatalogIndex,
  pack: OverviewPack | null,
  cards: readonly Card[],
  table: Table,
  { tab, split, on, kind }: TableView
): ExplorerRow[] {
  const wanted = termsAlone(cards);
  const there = unitsAlone(cards);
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
    without: null,
    delta: less(of.adjusted, table.total.adjusted),
  });
  switch (tab) {
    case 'champions':
      if (isAboutHolders(cards)) return table.holders.flatMap((h) => holderRow(index, h) ?? []);
      return table.stars.flatMap((r) => {
        const star = r.at ?? 0;
        if (!index.unit(r.id) || (!split && (star !== 2 || there.includes(r.id)))) return [];
        const term: Term = { kind: 'unit', id: r.id, star, exact: true };
        return [row(r, index.nameOf(r.id), term, split ? null : anyStar(r.id))];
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
  /** The champions listed are who holds an item, by what it does for them. */
  const holding = computed(
    () => tab.value === 'champions' && isAboutHolders(answer.value?.cards ?? cards.value)
  );
  /** What a row adds says little of a whole comp, so those have a sort of their own, as holders do
   * for their own columns. */
  const sorts = ref<Record<'comps' | 'holders' | 'rest', Sort>>({
    comps: { by: 'average', up: true },
    holders: { by: 'delta', up: true },
    rest: { by: 'delta', up: true },
  });
  const sorted = computed(() => {
    if (holding.value) return 'holders';
    return tab.value === 'comps' ? 'comps' : 'rest';
  });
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
  /** Without a star typed, a champion is at the one on their card, or at two. */
  function starred(term: Term): Term {
    if (term.kind !== 'unit' || search.value?.hasStar(term)) return oneStar(term);
    const card = cards.value[cardOf(cards.value, term.id)];
    return card && !card.without ? card.term : twoStars(term.id);
  }
  /** The ranked boards don't say whose Collab it was. */
  const known = (term: Term) =>
    term.kind !== 'trait' || !index.value?.trait(term.id)?.lobby_dependent;
  const reading = computed(() => {
    const read = typed.value.trim()
      ? search.value?.read(typed.value, termsAlone(cards.value))
      : null;
    // A line that asks for what can't be answered isn't answered without it.
    const all = read && read.done.every(known) ? read.hits : [];
    const hits = all.filter((h) => !h.comp && known(h.term));
    // An item is on the champion typed before it. An emblem says nothing of who.
    let on: string | null = null;
    const placed = (term: Term): Term => {
      if (term.kind === 'unit') on = term.id;
      if (term.kind !== 'item' || index.value?.item(term.id)?.kind === 'emblem')
        return starred(term);
      return { ...term, on: term.on ?? on };
    };
    const done = (read?.done ?? []).map(placed);
    const before = on;
    return {
      done,
      hits: hits.map((h): TermHit => {
        on = before;
        return { ...h, term: placed(h.term) };
      }),
    };
  });
  /** The cards with all of `terms`; null when there's no room for them. */
  const withAll = (terms: readonly Term[]) =>
    terms.reduce<Card[] | null>((all, term) => all && withTerm(all, term), cards.value);
  const lineOf = (hit: TermHit) => [...reading.value.done, hit.term];
  const hits = computed(() => reading.value.hits.filter((hit) => withAll(lineOf(hit))));
  /** Why there's no room for what's typed; null when there is. */
  const full = computed(() => {
    const hit = reading.value.hits.at(0);
    if (!hit || hits.value.length) return null;
    const cardsFit = withAll(lineOf(hit).filter((t) => t.kind !== 'item' || !t.on));
    return cardsFit ? `${MAX_HELD} items at most` : `${MAX_FILTERS} filters at most`;
  });
  /** Whether a row's With or Without can be added. */
  const fits = (term: Term, without = false) => !!withTerm(cards.value, term, without);

  function change(next: Card[] | null) {
    if (!next) return;
    cards.value = next;
    text.value = '';
  }
  const add = (term: Term, without = false) => change(withTerm(cards.value, term, without));
  function take(hit: TermHit | undefined = hits.value[lit.value]) {
    if (hit) change(withAll(lineOf(hit)));
  }
  const put = (at: number, card: Partial<Card>) =>
    change(cards.value.with(at, { ...cards.value[at], ...card }));
  /** Wanted, or left out. What a champion was wanted with is kept. */
  const flip = (at: number) => put(at, { without: !cards.value[at].without });
  const drop = (at: number) => change(dropCard(cards.value, at));
  /** The trait's next breakpoint. */
  function turn(at: number) {
    const { term } = cards.value[at];
    if (term.kind !== 'trait') return;
    const steps = index.value?.trait(term.id)?.breakpoints ?? [];
    const count = steps[(steps.indexOf(term.count) + 1) % steps.length] ?? term.count;
    put(at, { term: { ...term, count } });
  }
  function hold(at: number, id: string, without = false) {
    const items = withItem(cards.value[at].items, id, without);
    if (items) put(at, { items });
  }
  /** So that it can be held or not. */
  const clearItem = (at: number, nth: number) =>
    put(at, { items: cards.value[at].items.toSpliced(nth, 1) });

  /** All of them, or null when there's no room. */
  const withUnits = (ids: readonly string[]) =>
    withAll(ids.filter((id) => !unitsAlone(cards.value).includes(id)).map(twoStars));
  const addUnits = (ids: readonly string[]) => change(withUnits(ids));
  /** A champion as a filter of its own, or no longer. */
  function toggleUnit(id: string) {
    const at = cardOf(cards.value, id);
    if (at >= 0 && !cards.value[at].without) drop(at);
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
    start(index.value, terms, at);
  }
  /** Opens it on who an item among `terms` does most for. */
  function seekHolders(terms: readonly Term[], at: Levels | null) {
    if (!index.value) return;
    open.value = true;
    tab.value = 'champions';
    // What is searched for isn't what's here any more.
    brought = '';
    start(index.value, terms, at);
  }
  function start(idx: CatalogIndex, terms: readonly Term[], at: Levels | null) {
    levels.value = at;
    // A search for any star doesn't say which.
    const all = terms.filter(known).map((t) => (isAnyStar(t) ? twoStars(t.id) : oneStar(t)));
    change(cardsFor(idx, all));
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
  const least = computed(() => {
    const enough = fewestFor(answer.value?.table.total.boards ?? 0);
    return fewest.value ?? (holding.value ? Math.max(FEWEST_HELD, enough) : enough);
  });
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
    holding,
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
    hold,
    clearItem,
    join: (at: number) => change(joinCard(cards.value, at)),
    carry: (from: number, to: number) => change(moveCard(cards.value, from, to)),
    drop,
    turn,
    canHold: (id: string) => !!givenTo(cards.value, id),
    /** The items on anyone, on this champion. */
    giveTo: (id: string) => change(givenTo(cards.value, id)),
    toggleUnit,
    addUnits,
    enter,
    seekHolders,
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
      const at = cards.value.length - 1;
      const last = cards.value.at(at);
      if (last?.items.length && !last.without) clearItem(at, last.items.length - 1);
      else if (last) drop(at);
    },
    /** Esc: the text goes; false when there's none. */
    back: (): boolean => {
      const some = !!typed.value;
      text.value = '';
      return some;
    },
  };
}
