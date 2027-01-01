// The row of a list the keyboard is on.
import { computed, nextTick, ref, watch, type Ref } from 'vue';

/** `showing`: the list is on screen. While it isn't, the keyboard is on none of it and stays where
 * it was. Other rows, and it starts over. */
export function useCursor<Row extends { id: string }>(
  rows: () => readonly Row[],
  showing: () => boolean
) {
  /** -1 for none. */
  const at = ref(-1);
  watch(
    () =>
      rows()
        .map((r) => r.id)
        .join(),
    () => (at.value = -1)
  );
  const marked = computed(() => (showing() && rows()[at.value]) || null);

  return {
    marked,
    markedId: computed(() => marked.value?.id ?? null),
    /** ↑/↓: on to the next row; up from the first leaves the list. */
    move(step: 1 | -1) {
      if (showing()) at.value = Math.max(-1, Math.min(rows().length - 1, at.value + step));
    },
    mark(id: string | null) {
      at.value = rows().findIndex((r) => r.id === id);
    },
  };
}

/** Keeps the row with `markedId` in sight, the one of `list` that is `aria-current`. */
export function useMarkedInView(
  markedId: Readonly<Ref<string | null>>,
  list: Readonly<Ref<HTMLElement | null>>,
  /** Builds the rows that aren't there yet. */
  build?: () => void
) {
  watch(markedId, async (id) => {
    if (!id) return;
    build?.();
    await nextTick();
    list.value?.querySelector('[aria-current="true"]')?.scrollIntoView({ block: 'nearest' });
  });
}
