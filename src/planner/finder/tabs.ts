// The finder's tabs: the four there always are, and Top, the best of each, while something is
// searched.
import { computed, ref, watch, type Ref } from 'vue';

const BROWSE_TABS = ['champions', 'comps', 'items', 'traits'] as const;
type BrowseTab = (typeof BROWSE_TABS)[number];
export type FinderTab = 'top' | BrowseTab;

export function useTabs(searching: Readonly<Ref<boolean>>, typed: () => boolean) {
  /** The tab that's up while something is searched, and the one to go back to after. */
  const found = ref<FinderTab>('top');
  const browsed = ref<BrowseTab>('champions');
  const tab = computed<FinderTab>({
    get: () => (searching.value ? found.value : browsed.value),
    set: (to) => {
      if (searching.value) found.value = to;
      else if (to !== 'top') browsed.value = to;
    },
  });
  const tabs = computed<readonly FinderTab[]>(() =>
    searching.value ? ['top', ...BROWSE_TABS] : BROWSE_TABS
  );
  // Typing starts at the top; something clicked in a tab is about that tab.
  watch(searching, (on) => on && (found.value = typed() ? 'top' : browsed.value), {
    flush: 'sync',
  });
  function step(by: 1 | -1) {
    const all = tabs.value;
    tab.value = all[(all.indexOf(tab.value) + by + all.length) % all.length];
  }
  return { tab, tabs, step };
}
