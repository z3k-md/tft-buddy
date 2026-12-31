// What the ranked boards say of the board that's up, whoever built it (crates/link/src/boards/breakdown).
// It's the planner's board, however it was filled, and every board is treated alike
// (docs/compliance.md).
import { computed, type Ref } from 'vue';
import { useAnswers } from './answers';
import type { PlannerBridge } from './bridge';
import type { PlanView } from './planView';
import type { OverviewPack } from './statsTypes';

/** Fewest champions Rust has an answer for. */
const MIN_TEAM = 6;

/** The breakdown of the plan's board; null for one hardly begun, or one hardly anyone plays. The last
 * stays up while the next is worked out. */
export function useBreakdown(opts: {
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
  const active = computed(() => opts.plan.value.copies.size >= MIN_TEAM && !!boards());
  const { result, busy } = useAnswers(
    ({ unit_ids, bonus_traits }) => opts.bridge.breakdown(unit_ids, bonus_traits),
    () => board.value,
    JSON.stringify,
    boards,
    active
  );
  return { breakdown: computed(() => (active.value ? result.value : null)), busy };
}
