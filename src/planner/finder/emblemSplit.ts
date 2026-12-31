// The ranked comps by their boards with an emblem, or without.
import { shallowRef, watch } from 'vue';
import { latest } from '../../ui/latest';
import type { PlannerBridge } from '../bridge';
import type { EmblemSplit, StatsComp } from '../../contract';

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

/** Every comp split by emblem, asked for once the ranked boards are here and again on new ones.
 * Null until then, or when it can't be had. */
export function useEmblemSplit(
  bridge: Pick<PlannerBridge, 'emblemSplit'>,
  boards: () => string | null
) {
  const split = shallowRef<EmblemSplit[] | null>(null);
  const { load, accept } = latest<EmblemSplit[] | null>(
    // The list works without it.
    () => bridge.emblemSplit().catch(() => null),
    (answer) => (split.value = answer)
  );
  watch(boards, (from) => (from ? load() : accept(null)), { immediate: true });
  return split;
}
