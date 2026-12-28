// What the left side of the planner shows: the champions the search or a pinned trait finds, else
// the tab the player opened.
import { computed, ref, type Ref } from 'vue';
import type { CatalogIndex, Emblem } from './catalog';
import type { Stats } from './stats';
import type { Search } from './useSearch';

export type Tab = 'units' | 'traits' | 'emblems';
export type Browser = ReturnType<typeof useBrowser>;

export function useBrowser(
  index: Readonly<Ref<CatalogIndex | null>>,
  stats: Pick<Stats, 'pack'>,
  search: Pick<Search, 'query' | 'pinned' | 'clear'>
) {
  const { query, pinned } = search;
  const tab = ref<Tab>('units');
  const shown = computed<Tab>(() => (query.value.trim() || pinned.value ? 'units' : tab.value));

  const hovered = ref<string | null>(null);
  /** The trait whose units light up on the board. */
  const lit = computed(() => hovered.value ?? pinned.value);

  const statsOf = ref<string | null>(null);
  /** The emblem whose stats are open. */
  const emblem = computed<Emblem | null>(() => {
    if (!stats.pack.value || shown.value !== 'emblems') return null;
    return index.value?.emblems.find((e) => e.item.id === statsOf.value) ?? null;
  });

  /** Opens a tab as if for the first time: no search, no trait pinned, no stats up. */
  function open(to: Tab) {
    search.clear();
    hovered.value = null;
    statsOf.value = null;
    tab.value = to;
  }

  /** A trait clicked: its units, or back to every one of them. */
  function pin(id: string) {
    hovered.value = null;
    statsOf.value = null;
    pinned.value = pinned.value === id ? null : id;
    if (pinned.value) tab.value = 'units';
  }

  function openStats(itemId: string) {
    statsOf.value = itemId;
  }
  /** Back to the emblems; false when no stats were up. */
  function closeStats(): boolean {
    if (!emblem.value) return false;
    statsOf.value = null;
    return true;
  }

  return { shown, pinned, hovered, lit, emblem, open, pin, openStats, closeStats };
}
