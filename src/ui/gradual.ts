// A long list built a few rows at a time: what fits on screen is painted first, and the rest is
// added over the next frames.
import { computed, onScopeDispose, ref, watch } from 'vue';

/** Rows built at once: a little more than the panel shows. */
export const STEP = 12;

/** Runs `then` once the page has painted what it has now. */
const afterPaint = (then: () => void) => requestAnimationFrame(() => setTimeout(then));

/**
 * How many of the rows `ids` names to build. Rows already built stay through a new order or a
 * small change; a list of mostly new ones starts over, unless `atTop` says it's scrolled down:
 * a shorter one would lose its place.
 */
export function useGradual(
  ids: () => readonly string[],
  atTop: () => boolean,
  painted: (then: () => void) => void = afterPaint
) {
  const limit = ref(Infinity);
  let run = 0;

  function more(from: number) {
    painted(() => {
      if (from !== run) return;
      limit.value += STEP;
      if (limit.value < ids().length) more(from);
      else limit.value = Infinity;
    });
  }
  /** Builds the rest now. */
  function finish() {
    run++;
    limit.value = Infinity;
  }
  watch(
    ids,
    (now, before = []) => {
      const built = new Set(before.slice(0, limit.value));
      if (now.filter((id) => !built.has(id)).length <= STEP || !atTop()) return;
      limit.value = STEP;
      more(++run);
    },
    { immediate: true }
  );
  onScopeDispose(finish);

  return { limit: computed(() => limit.value), finish };
}

/** The first `limit` rows of several lists in a row, without the lists there's no room for. */
export function firstRows<L extends { comps: readonly unknown[] }>(
  lists: readonly L[],
  limit: number
): readonly L[] {
  if (limit === Infinity) return lists;
  let left = limit;
  return lists.flatMap((list) => {
    if (left <= 0) return [];
    const comps = list.comps.slice(0, left);
    left -= comps.length;
    return [{ ...list, comps }];
  });
}
