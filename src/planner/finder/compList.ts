// The Comps tab's list: the player's saved boards, then the ranked comps. With nothing searched
// those are the stats pack's; otherwise the ones the ranked boards with everything searched play.
import { computed, ref, watch, type Ref } from 'vue';
import type { PlannerBridge } from '../bridge';
import { nameKey, type CatalogIndex } from '../catalog';
import { filterComps, useEmblemSplit, type EmblemFilter } from './emblemSplit';
import type { Finder } from './finder';
import { savedBoards, type CompBoard } from '../plans';
import { byCarries, compMatches, pickLineup, sortComps, type CompSort } from '../comps';
import {
  THIN_COPIES,
  type CompRow,
  type OverviewPack,
  type PlanSummary,
  type StatsComp,
  type Term,
} from '../../contract';
import { termName } from '../terms';

/** A ranked comp as the list shows it. */
export interface ListedComp {
  /** Its own in the list: a comp can be there at two depths of its trait, and again without a term. */
  id: string;
  key: string;
  name: string;
  /** On too few of the sample's boards to say much: dimmed, after the rest. */
  thin: boolean;
  avg_place: number;
  count: number;
  /** Null for comps found by a search. */
  top4_rate: number | null;
  win_rate: number | null;
  /** Everyone on its board, whoever holds items first. */
  unit_ids: string[];
  /** Who holds what, where that's known already. */
  items: ReadonlyMap<string, readonly string[]>;
}

export interface CompSection {
  title: string;
  comps: ListedComp[];
}

/** The first `limit` rows of several sections, without the sections there's no room for. */
export function firstRows(sections: readonly CompSection[], limit: number): CompSection[] {
  let left = limit;
  return sections.flatMap((section) => {
    if (left <= 0) return [];
    const comps = section.comps.slice(0, left);
    left -= comps.length;
    return [{ ...section, comps }];
  });
}

/** A comp of the pack on its most played late board; null for one with no board. */
export function fromPack(index: CatalogIndex, comp: StatsComp): ListedComp | null {
  const lineup = pickLineup(comp);
  if (!lineup) return null;
  const { key, name, avg_place, top4_rate, win_rate, count, carries } = comp;
  const unit_ids = byCarries(index, lineup.unit_ids, carries);
  const items = new Map<string, readonly string[]>();
  const thin = count < THIN_COPIES;
  return { id: key, key, name, thin, avg_place, top4_rate, win_rate, count, unit_ids, items };
}

function fromAnswer(row: CompRow, without: readonly number[]): ListedComp {
  return {
    id: [row.key, row.depth?.count, without].join(' '),
    key: row.key,
    name: row.name,
    thin: false,
    avg_place: row.average,
    count: row.boards,
    top4_rate: null,
    win_rate: null,
    unit_ids: [...row.carriers.map((c) => c.unit_id), ...row.unit_ids],
    items: new Map(row.carriers.map((c) => [c.unit_id, c.item_ids])),
  };
}

/** A comp's board, with the emblems searched for that it holds. */
export function boardOf(
  index: CatalogIndex,
  comp: ListedComp,
  question: readonly Term[]
): CompBoard {
  const asked = new Set(question.flatMap((t) => (t.kind === 'item' ? [t.id] : [])));
  const held = [...comp.items.values()].flat().filter((id) => asked.has(id));
  const bonus_traits = held.flatMap((id) => index.item(id)?.grants_trait ?? []);
  return { unit_ids: [...comp.unit_ids], bonus_traits };
}

/** The pack's comps that have every champion, trait and emblem searched, for before the ranked
 * boards are here to ask. */
export function packCompsWith(pack: OverviewPack, terms: readonly Term[]): StatsComp[] {
  const emblems = new Map(pack.emblems.map((e) => [e.item_id, e.comps.map((c) => c.key)]));
  return pack.comps.filter((c) =>
    terms.every((t) => {
      if (t.kind === 'unit') return pickLineup(c)?.unit_ids.includes(t.id);
      if (t.kind === 'trait') return c.trait_ids.includes(t.id);
      return emblems.get(t.id)?.includes(c.key) ?? true;
    })
  );
}

/** The most comps under Top, and the least share of a search's games one needs to go before others. */
const TOP = 3;
const TOP_SHARE = 0.03;

/** The few comps a search is mostly about, the best first: the one with `key`, those on enough of
 * its games, then the rest. */
export function topComps(comps: readonly ListedComp[], key?: string): ListedComp[] {
  const least = TOP_SHARE * comps.reduce((sum, c) => sum + c.count, 0);
  const rank = (c: ListedComp) => (c.key === key ? 0 : c.count >= least ? 1 : 2);
  return sortComps(comps, 'avg_place')
    .sort((a, b) => rank(a) - rank(b))
    .slice(0, TOP);
}

export interface CompListOptions {
  index: Readonly<Ref<CatalogIndex | null>>;
  bridge: Pick<PlannerBridge, 'emblemSplit'>;
  pack: Readonly<Ref<OverviewPack | null>>;
  /** Every plan, in Rust's order. */
  plans: Readonly<Ref<readonly PlanSummary[]>>;
  finder: Finder;
}

/** What the keyboard is on. */
export type CompListRow = { board: PlanSummary } | { comp: ListedComp };

export type CompList = ReturnType<typeof useCompList>;

export function useCompList({ index, bridge, pack, plans, finder }: CompListOptions) {
  const { question, levels, text, hit, answer, ranked } = finder;
  const sort = ref<CompSort>('avg_place');
  /** Which of a comp's boards count, with nothing searched. */
  const emblems = ref<EmblemFilter>('any');
  const split = useEmblemSplit(bridge, () => pack.value?.explorer_boards ?? null);

  /** The ranked boards have the comps, not the pack. */
  const asked = computed(() => ranked.value && (question.value.length > 0 || !!levels.value));
  const searching = computed(() => question.value.length > 0 || asked.value || !!text.value.trim());
  /** A search's comps have an average and a number of games, no more. */
  const sorts = computed<CompSort[]>(() =>
    asked.value ? ['avg_place', 'count'] : ['avg_place', 'top4_rate', 'win_rate', 'count']
  );
  const by = computed(() => (sorts.value.includes(sort.value) ? sort.value : 'avg_place'));

  const saved = computed(() =>
    index.value ? savedBoards(plans.value, index.value, question.value, text.value) : []
  );

  const sections = computed<CompSection[]>(() => {
    const idx = index.value;
    const from = pack.value;
    if (!idx || !from) return [];
    // What's typed that no match takes narrows the list by name.
    const typed = hit.value ? '' : text.value;
    const finds = (comp: StatsComp | ListedComp) => compMatches(comp, typed, idx);
    if (!asked.value) {
      const comps = searching.value
        ? packCompsWith(from, question.value)
        : filterComps(from.comps, split.value, emblems.value);
      const listed = comps.filter(finds).flatMap((c) => fromPack(idx, c) ?? []);
      return [{ title: 'Ranked', comps: listed }];
    }
    const { terms = [], explored } = answer.value ?? {};
    const groups = (explored?.comps ?? []).map(({ without, rows }) => ({
      title: without.length
        ? `Without ${without.map((at) => termName(idx, terms[at])).join(' + ')}`
        : 'Ranked',
      comps: rows.map((row) => fromAnswer(row, without)).filter(finds),
    }));
    return groups.filter((g) => g.comps.length);
  });
  const shown = computed(() =>
    sections.value.map((s) => ({ ...s, comps: sortComps(s.comps, by.value) }))
  );

  /** What Top has of the list: of the first section with any. A comp named is ahead of the player's
   * boards, but for one of that name. */
  const top = computed(() => {
    const all = sections.value;
    const key = hit.value?.comp;
    const typed = nameKey(text.value);
    const boards = saved.value.filter((p) => !key || nameKey(p.name).startsWith(typed));
    const { title, comps } = all.find((s) => s.comps.length) ?? { title: '', comps: [] };
    return {
      saved: boards.slice(0, 2),
      title: title === 'Ranked' ? 'Comps' : title,
      comps: topComps(comps, key),
      total: saved.value.length + all.reduce((sum, s) => sum + s.comps.length, 0),
    };
  });

  const rows = computed<CompListRow[]>(() => {
    const brief = finder.tab.value === 'top';
    const boards = brief ? top.value.saved : saved.value;
    const comps = brief ? top.value.comps : shown.value.flatMap((s) => s.comps);
    return [...boards.map((board) => ({ board })), ...comps.map((comp) => ({ comp }))];
  });
  /** The row the keyboard is on; -1 for none. */
  const at = ref(-1);
  /** The tab that's up shows the list. */
  const listed = computed(() => finder.tab.value === 'comps' || finder.tab.value === 'top');
  const marked = computed<CompListRow | null>(() => (listed.value && rows.value[at.value]) || null);
  const idOf = (row: CompListRow) => ('board' in row ? row.board.id : row.comp.id);
  watch(
    () => rows.value.map(idOf).join(),
    () => (at.value = -1)
  );

  return {
    saved,
    sections: shown,
    top,
    /** The comp a match names, as the search has it when it does. */
    named(key: string): ListedComp | null {
      const found = sections.value.flatMap((s) => s.comps).find((c) => c.key === key);
      const known = pack.value?.comps.find((c) => c.key === key);
      return found ?? (index.value && known ? fromPack(index.value, known) : null);
    },
    sort: by,
    sorts,
    sortBy: (to: CompSort) => (sort.value = to),
    /** Null when a comp's boards with an emblem can't be told from the others, or in a search. */
    emblems: computed(() => (split.value && !searching.value ? emblems.value : null)),
    filterEmblems: (to: EmblemFilter) => (emblems.value = to),
    marked,
    markedId: computed(() => marked.value && idOf(marked.value)),
    /** There is something in the list. */
    found: computed(() => rows.value.length > 0),
    /** ↑/↓: on to the next row; up from the first leaves the list. */
    move(step: 1 | -1) {
      if (listed.value) at.value = Math.max(-1, Math.min(rows.value.length - 1, at.value + step));
    },
    mark(id: string | null) {
      at.value = id === null ? -1 : rows.value.findIndex((r) => idOf(r) === id);
    },
  };
}
