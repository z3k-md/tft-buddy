// The rows of a long list that are laid out. Champions star by star are hundreds, slow to lay out:
// only those in sight are there, with some to scroll to on either side.
import { computed, ref, type Ref } from 'vue';

/** A row's height, in the page's pixels. */
export const ROW = 37;
/** They change so many at a time. */
const STEP = 10;
const SHOWN = 5 * STEP;

export type RowWindow<T> = ReturnType<typeof useRowWindow<T>>;

export function useRowWindow<T>(
  rows: Readonly<Ref<readonly T[]>>,
  /** What scrolls them. */
  list: Readonly<Ref<Pick<Element, 'scrollTop'> | null>>
) {
  const scrolled = ref(0);
  const first = computed(() => {
    const from = Math.floor(scrolled.value / ROW / STEP) * STEP - STEP;
    return Math.max(0, Math.min(from, rows.value.length - SHOWN));
  });
  const shown = computed(() => rows.value.slice(first.value, first.value + SHOWN));
  return {
    /** How many are left out before those shown. */
    first,
    shown,
    /** And how many after. */
    after: computed(() => rows.value.length - first.value - shown.value.length),
    onScroll: () => (scrolled.value = list.value?.scrollTop ?? 0),
    toTop() {
      if (list.value) list.value.scrollTop = 0;
      scrolled.value = 0;
    },
  };
}
