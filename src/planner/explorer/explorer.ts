// Explorer: the planner's other screen, a table of everything on the ranked boards some filters
// leave. Rust counts it (crates/link/src/boards/explorer/table.rs). Only what the player types or
// clicks: no shop, capture or match state (docs/compliance.md). The planner's board is one of the
// things to click.
import { computed, ref, type Ref } from 'vue';
import type { Levels, OverviewPack, Table, Term } from '../../contract';
import { useAnswers } from '../answers';
import type { PlannerBridge } from '../bridge';
import type { CatalogIndex } from '../catalog';
import type { TermSearch } from '../search/termSearch';
import { isAboutHolders, toFilters, unitsWanted, type Card } from './cards';
import { useFilters } from './filters';
import {
  EXPLORER_TABS,
  FEWEST,
  FEWEST_HELD,
  fewestFor,
  rowsOf,
  sortedBy,
  sortRows,
  type Column,
  type ExplorerTab,
  type ListedKind,
  type Sort,
} from './rows';
import { useTyped } from './typed';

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
  const filters = useFilters(index);
  const { cards } = filters;

  const boards = () => pack.value?.explorer_boards ?? null;
  const ranked = computed(() => !!boards());
  const answers = useAnswers<Question, Question & { from: string | null; table: Table }>({
    question: () => ({ cards: cards.value, levels: filters.levels.value }),
    ask: async (q) => ({
      ...q,
      from: boards(),
      table: await bridge.table(toFilters(q.cards), q.levels),
    }),
    boards,
    active: computed(() => open.value && ranked.value),
  });
  /** Never one from other boards: the ranks and regions beside it are these ones'. */
  const answer = computed(() => {
    const last = answers.result.value;
    return last && last.from === boards() ? last : null;
  });

  const tab = ref<ExplorerTab>('champions');
  const split = ref(false);
  const kind = ref<ListedKind>('all');
  /** The champions listed are who holds an item, by what it does for them. */
  const holding = computed(
    () => tab.value === 'champions' && isAboutHolders(answer.value?.cards ?? cards.value)
  );

  /** The champions whose items can be listed, those the filters want first. */
  const held = computed(() => {
    const there = answer.value?.table.held.map((h) => h.unit_id) ?? [];
    const wanted = unitsWanted(answer.value?.cards ?? []);
    return [...new Set([...wanted.filter((id) => there.includes(id)), ...there])];
  });
  /** Too many to choose among by their faces: they're a list by name. */
  const byName = computed(() => held.value.length > 5);
  /** Null for anyone's; undefined until one is picked. */
  const picked = ref<string | null>();
  /** Whose items are listed; null for anyone's. */
  const on = computed({
    get: () => {
      const want = picked.value;
      if (want === null || (want && held.value.includes(want))) return want;
      return held.value[0] ?? null;
    },
    set: (id) => (picked.value = id),
  });

  /** What a row adds says little of a whole comp, so those have a sort of their own, as holders do
   * for their own columns. */
  const sorts = ref<Record<'comps' | 'holders' | 'rest', Sort>>({
    comps: { by: 'average', up: true },
    holders: { by: 'delta', up: true },
    rest: { by: 'delta', up: true },
  });
  const list = computed(() => {
    if (holding.value) return 'holders';
    return tab.value === 'comps' ? 'comps' : 'rest';
  });
  const sort = computed(() => sorts.value[list.value]);

  /** The fewest games picked; null for as many as suit. */
  const fewest = ref<number | null>(null);
  const least = computed(() => {
    const enough = fewestFor(answer.value?.table.total.boards ?? 0);
    return fewest.value ?? (holding.value ? Math.max(FEWEST_HELD, enough) : enough);
  });
  const every = computed(() => {
    if (!index.value || !answer.value) return [];
    const view = { tab: tab.value, split: split.value, on: on.value, kind: kind.value };
    return rowsOf(index.value, pack.value, answer.value.cards, answer.value.table, view);
  });
  const rows = computed(() =>
    sortRows(
      every.value.filter((r) => r.boards >= least.value),
      sort.value
    )
  );

  /** The last search that came along. */
  let brought = '';
  /** Opens it, on what is searched for if that's new. */
  function enter(terms: readonly Term[], levels: Levels | null) {
    open.value = true;
    const key = JSON.stringify([terms, levels]);
    if ((!terms.length && !levels) || key === brought) return;
    brought = key;
    filters.start(terms, levels);
  }
  /** Opens it on who an item among `terms` does most for. */
  function seekHolders(terms: readonly Term[], levels: Levels | null) {
    open.value = true;
    tab.value = 'champions';
    // What is searched for isn't what's here any more.
    brought = '';
    filters.start(terms, levels);
  }

  return {
    open,
    enter,
    seekHolders,
    filters,
    ...useTyped(index, search, filters),
    ranked,
    table: computed(() => answer.value?.table ?? null),
    busy: answers.busy,
    error: answers.error,
    retry: answers.retry,
    tab,
    step: (by: 1 | -1) => {
      const next = EXPLORER_TABS.indexOf(tab.value) + by + EXPLORER_TABS.length;
      tab.value = EXPLORER_TABS[next % EXPLORER_TABS.length];
    },
    split,
    kind,
    holding,
    held,
    byName,
    on,
    sort,
    sortBy: (by: Column) => (sorts.value[list.value] = sortedBy(sort.value, by)),
    fewest,
    least,
    rows,
    /** How many more a lower choice of the fewest games would list. */
    hidden: computed(
      () => every.value.filter((r) => r.boards >= FEWEST[0]).length - rows.value.length
    ),
  };
}
