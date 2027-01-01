// The Comps tab's list: the player's saved boards, then the ranked comps. With nothing searched
// those are the stats pack's; otherwise the ones the ranked boards with everything searched play.
import { computed, ref, type Ref } from 'vue';
import type { PlannerBridge } from '../bridge';
import { nameKey, type CatalogIndex } from '../catalog';
import { useCursor } from './cursor';
import { filterComps, useEmblemSplit, type EmblemFilter } from './emblemSplit';
import type { Finder } from './finder';
import { fromAnswer, fromPack, type ListedComp } from './listedComp';
import { savedBoards } from '../plans';
import { compMatches, pickLineup, sortComps, type CompSort } from '../comps';
import type { OverviewPack, PlanSummary, StatsComp, Term } from '../../contract';
import { termName } from '../rules/terms';

/** The comps of the games with everything searched, or of those without some of it. */
export interface CompSection {
  without: readonly Term[];
  comps: ListedComp[];
}

/** A section's heading; `all` for the one with everything searched. */
export function headingOf(index: CatalogIndex, without: readonly Term[], all: string): string {
  const named = without.map((t) => {
    const on = t.kind === 'item' && t.on;
    return on ? `${index.nameOf(t.id)} on ${index.nameOf(on)}` : termName(index, t);
  });
  return named.length ? `Without ${named.join(' + ')}` : all;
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
export function topComps(comps: readonly ListedComp[], key: string | null = null): ListedComp[] {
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

type CompListRow = { id: string; board: PlanSummary } | { id: string; comp: ListedComp };

export type CompList = ReturnType<typeof useCompList>;

export function useCompList({ index, bridge, pack, plans, finder }: CompListOptions) {
  const { terms: chips, question, levels, text, hit, comp, answer, ranked, tab } = finder;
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
    index.value
      ? savedBoards(plans.value, index.value, chips.value, {
          text: text.value,
          terms: hit.value && question.value,
        })
      : []
  );

  const unsorted = computed<CompSection[]>(() => {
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
      return [{ without: [], comps: comps.filter(finds).flatMap((c) => fromPack(idx, c) ?? []) }];
    }
    const { terms = [], explored } = answer.value ?? {};
    const sections = (explored?.comps ?? []).map(({ without, rows }) => ({
      without: without.map((at) => terms[at]),
      comps: rows.map((row) => fromAnswer(row, without)).filter(finds),
    }));
    return sections.filter((s) => s.comps.length);
  });
  const sections = computed(() =>
    unsorted.value.map((s) => ({ ...s, comps: sortComps(s.comps, by.value) }))
  );

  /** What Top has of the list: of its first section. A comp named is ahead of the player's boards,
   * but for one of that name. */
  const top = computed(() => {
    const key = comp.value;
    const typed = nameKey(text.value);
    const boards = saved.value.filter((p) => !key || nameKey(p.name).startsWith(typed));
    const { without = [], comps = [] } = unsorted.value.at(0) ?? {};
    return {
      saved: boards.slice(0, 2),
      without,
      comps: topComps(comps, key),
      total: saved.value.length + unsorted.value.reduce((sum, s) => sum + s.comps.length, 0),
    };
  });

  const rows = computed<CompListRow[]>(() => {
    const brief = tab.value === 'top';
    const boards = brief ? top.value.saved : saved.value;
    const comps = brief ? top.value.comps : sections.value.flatMap((s) => s.comps);
    return [
      ...boards.map((board) => ({ id: board.id, board })),
      ...comps.map((comp) => ({ id: comp.id, comp })),
    ];
  });
  const cursor = useCursor(
    () => rows.value,
    () => tab.value === 'comps' || tab.value === 'top'
  );

  return {
    ...cursor,
    saved,
    sections,
    top,
    /** The comp a match names, as the search has it when it does. */
    named(key: string): ListedComp | null {
      const searched = unsorted.value.flatMap((s) => s.comps).find((c) => c.key === key);
      const known = pack.value?.comps.find((c) => c.key === key);
      return searched ?? (index.value && known ? fromPack(index.value, known) : null);
    },
    sort: by,
    sorts,
    sortBy: (to: CompSort) => (sort.value = to),
    /** Null when a comp's boards with an emblem can't be told from the others, or in a search. */
    emblems: computed(() => (split.value && !searching.value ? emblems.value : null)),
    filterEmblems: (to: EmblemFilter) => (emblems.value = to),
    /** There is something in the list. */
    found: computed(() => rows.value.length > 0),
  };
}
