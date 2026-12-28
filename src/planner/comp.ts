// A comp opened up in the Meta list: what the player picked to change its board, and the question
// that asks Rust (crates/link/src/boards/comp.rs). Only what they click here: nothing from a live match.
import { shallowRef, watch, type Ref } from 'vue';
import type { PlannerBridge } from './bridge';
import type { CatalogIndex } from './catalog';
import { useAnswers } from './answers';
import { pickLineup } from './stats';
import type { AddList, CompAsk, CompSwap, CompView, EmblemSplit, StatsComp } from './statsTypes';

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

export interface CompPicks {
  emblem: string | null;
  swap: CompSwap | null;
  adds: string[];
}
export const NO_PICKS: CompPicks = { emblem: null, swap: null, adds: [] };

/** A pick clicked, or let go of when it was already on. */
export const toggleEmblem = (p: CompPicks, id: string): CompPicks => ({
  ...p,
  emblem: p.emblem === id ? null : id,
});
export const toggleSwap = (p: CompPicks, { out, into }: CompSwap): CompPicks => ({
  ...p,
  swap: p.swap?.out === out && p.swap.into === into ? null : { out, into },
});
/** Champions who join: one a list, and changing one lets go of those picked after it. */
export function toggleAdd(p: CompPicks, lists: readonly AddList[], at: number, id: string) {
  const before = lists.slice(0, at).flatMap((l) => l.picked ?? []);
  return { ...p, adds: lists[at].picked === id ? before : [...before, id] };
}

export function compAsk(
  comp: StatsComp,
  lineup: readonly string[],
  filter: EmblemFilter,
  picks: CompPicks
): CompAsk {
  return {
    key: comp.key,
    lineup: [...lineup],
    with_emblem: filter === 'any' ? null : filter === 'with',
    ...picks,
    emblem: filter === 'without' ? null : picks.emblem,
  };
}

/** A board to add as a plan: its champions, and its emblems' traits. */
export interface CompBoard {
  unit_ids: string[];
  bonus_traits: string[];
}

/** What Add makes of a comp: the board shown, once it is open. */
export function boardToAdd(
  index: CatalogIndex,
  comp: StatsComp,
  view: CompView | null
): CompBoard | null {
  if (view)
    return {
      unit_ids: view.board.map((u) => u.unit_id),
      bonus_traits: view.board
        .flatMap((u) => u.item_ids)
        .flatMap((id) => index.item(id)?.grants_trait ?? []),
    };
  const lineup = pickLineup(comp);
  return lineup && { unit_ids: lineup.unit_ids, bonus_traits: [] };
}

/** Rust's answer for an opened comp. The last one stays up while the next is worked out. */
export const useOpenComp = (
  bridge: Pick<PlannerBridge, 'openComp'>,
  ask: () => CompAsk,
  boards: () => string | null,
  active: Ref<boolean>
) => useAnswers((a: CompAsk) => bridge.openComp(a), ask, JSON.stringify, boards, active);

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
