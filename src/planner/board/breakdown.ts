// What the ranked boards say of the board that's up, whoever built it (crates/link/src/boards/breakdown).
// It's the planner's board, however it was filled, and every board is treated alike
// (docs/compliance.md).
import { computed, type Ref } from 'vue';
import { useAnswers } from '../answers';
import type { PlannerBridge } from '../contract/bridge';
import type { PlanView } from '../planView';
import type { Breakdown, OverviewPack } from '../contract/statsTypes';
import type { PlanUnit } from '../contract/types';

/** Fewest different champions Rust has an answer for. */
export const MIN_TEAM = 6;

/** What each of `units` holds, in their order. A champion's copies can hold different items. */
export function heldBy(units: readonly PlanUnit[], breakdown: Breakdown | null): string[][] {
  const left = [...(breakdown?.units ?? [])];
  return units.map(({ unit_id }) => {
    const at = left.findIndex((u) => u.unit_id === unit_id);
    return at < 0 ? [] : left.splice(at, 1)[0].item_ids;
  });
}

/** The breakdown of the plan's board; null for one hardly begun, or one hardly anyone plays. The last
 * stays up while the next is worked out (`busy`). */
export function useBreakdown(opts: {
  /** Whether anyone sees it; nothing is asked meanwhile. */
  visible?: Readonly<Ref<boolean>>;
  plan: Readonly<Ref<PlanView>>;
  pack: Readonly<Ref<OverviewPack | null>>;
  bridge: Pick<PlannerBridge, 'breakdown'>;
}) {
  /** The same wherever its champions stand. */
  const board = computed(() => {
    const { units, bonus_traits } = opts.plan.value;
    return { unit_ids: units.map((u) => u.unit_id).sort(), bonus_traits };
  });
  const boards = () => opts.pack.value?.explorer_boards ?? null;
  const active = computed(
    () => opts.visible?.value !== false && opts.plan.value.copies.size >= MIN_TEAM && !!boards()
  );
  const { result, busy } = useAnswers(
    ({ unit_ids, bonus_traits }) => opts.bridge.breakdown(unit_ids, bonus_traits),
    () => board.value,
    JSON.stringify,
    boards,
    active
  );
  return { breakdown: computed(() => (active.value ? result.value : null)), busy };
}
