// The ranked comps' boards: which of them count, and one to open as a plan.
import { shallowRef, watch } from 'vue';
import type { PlannerBridge } from '../contract/bridge';
import type { EmblemSplit, StatsComp } from '../contract/statsTypes';

/** Which of a comp's boards count: all, those with an emblem, or those without. */
export type EmblemFilter = 'any' | 'without' | 'with';

/** The comps with their numbers over the boards the filter keeps, and the board played most among
 * those. One with too few such boards is left out. */
export function filterComps(
  comps: readonly StatsComp[],
  split: readonly EmblemSplit[] | null,
  filter: EmblemFilter
): StatsComp[] {
  if (filter === 'any' || !split) return [...comps];
  const sides = new Map(split.map((s) => [s.key, s[filter]]));
  return comps.flatMap((c) => {
    const side = sides.get(c.key);
    if (!side) return [];
    const { lineup, ...numbers } = side;
    return [{ ...c, ...numbers, lineups: lineup ? [lineup] : c.lineups }];
  });
}

/** A board to open as a plan: its champions, and its emblems' traits. */
export interface CompBoard {
  unit_ids: string[];
  bonus_traits: string[];
}

/** Every comp split by emblem, asked for once the ranked boards are here and again on new ones.
 * Null until then, or when it can't be had. */
export function useEmblemSplit(
  bridge: Pick<PlannerBridge, 'emblemSplit'>,
  boards: () => string | null
) {
  const split = shallowRef<EmblemSplit[] | null>(null);
  watch(
    boards,
    async (from, _, onCleanup) => {
      let current = true;
      onCleanup(() => (current = false));
      if (!from) {
        split.value = null;
        return;
      }
      try {
        const answer = await bridge.emblemSplit();
        if (current) split.value = answer;
      } catch {
        // The list works without it.
        if (current) split.value = null;
      }
    },
    { immediate: true }
  );
  return split;
}
