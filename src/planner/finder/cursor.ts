// The row of a list the keyboard is on.
import { computed, ref, watch } from 'vue';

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
