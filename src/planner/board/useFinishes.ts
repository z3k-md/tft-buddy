// The boards to end on with Sona, whom Collab unlocks at level 10, while the player has them open:
// the same few win most in every match, so Rust puts first the ones that keep this match's Collab
// champions (crates/link/src/collab.rs).
import { computed, onMounted, shallowRef, watch, type Ref } from 'vue';
import type { PlannerBridge } from '../contract/bridge';
import { byCostThenName, type CatalogIndex } from '../catalog';
import { useSubscriptions } from '../../lifecycle';
import { latest } from '../../ui/latest';
import type { PlanView } from '../planView';
import type { Finish } from '../contract/statsTypes';
import type { Stars } from '../tally';
import type { CollabStatus } from '../contract/types';

export interface FinishOptions {
  /** Whether the player has them open. */
  open: Readonly<Ref<boolean>>;
  index: Readonly<Ref<CatalogIndex>>;
  plan: Readonly<Ref<PlanView>>;
  collab: Readonly<Ref<CollabStatus | null>>;
  /** Everyone the player has. */
  held: Readonly<Ref<Stars>>;
  bridge: Pick<PlannerBridge, 'finishes' | 'onStats'>;
}

/** A finish as the list shows it. */
export interface FinishRow extends Finish {
  /** Its champions without Sona: the group's, then the rest, each the cheapest first. */
  team: string[];
  /** How many more Collab champions unlocking her takes, and who there is that isn't in it. */
  more: number;
  from: string[];
}

export type FinishList = ReturnType<typeof useFinishes>;

export function useFinishes({ open, index, plan, collab, held, bridge }: FinishOptions) {
  const keep = useSubscriptions();
  const found = shallowRef<readonly Finish[] | null>(null);

  /** Sona, in a set that has Collab. */
  const sona = computed(() => {
    const id = collab.value?.always[0];
    return id !== undefined && index.value.unit(id) ? id : null;
  });
  /** The match's group, the cheapest first; empty while it isn't known. */
  const group = computed(() => {
    const { groups, group } = collab.value ?? { groups: [], group: null };
    const ids = group === null ? [] : (groups[group] ?? []);
    return cheapest(ids);
  });
  const known = computed(() => group.value.length > 0);
  /** There's a match or a board to list them for. */
  const available = computed(() => sona.value !== null && (known.value || plan.value.teamSize > 0));
  /** The Collab that counts towards unlocking her: 20 times inspired, so it has to be on. */
  const needed = computed(
    () => index.value.trait(collab.value?.trait_id ?? '')?.breakpoints[0] ?? 3
  );
  /** The board's. Her own doesn't count: she isn't there until she's unlocked. */
  const count = computed(() => {
    const all = plan.value.byTrait.get(collab.value?.trait_id ?? '')?.count ?? 0;
    return sona.value && plan.value.copies.has(sona.value) ? all - 1 : all;
  });
  /** Everyone the player had at the last snapshot; before there is one, the board that's up. */
  const mine = computed(() => (held.value.size ? held.value : plan.value.copies));

  function cheapest(ids: readonly string[]): string[] {
    const units = ids.flatMap((id) => index.value.unit(id) ?? []);
    return units.sort(byCostThenName).map((u) => u.id);
  }

  const rows = computed((): FinishRow[] =>
    (found.value ?? []).map((finish) => {
      const has = new Set(finish.unit_ids);
      const kept = group.value.filter((id) => has.has(id));
      const rest = finish.unit_ids.filter((id) => id !== sona.value && !kept.includes(id));
      return {
        ...finish,
        team: [...kept, ...cheapest(rest)],
        more: Math.max(0, needed.value - kept.length),
        from: group.value.filter((id) => !has.has(id)),
      };
    })
  );

  const { load, accept } = latest<readonly Finish[] | null>(
    () => bridge.finishes(group.value),
    (finishes) => (found.value = finishes)
  );
  // Closed, it forgets them: they may be in another group's order when it opens again.
  const refresh = () => {
    if (open.value) void load();
    else accept(null);
  };
  // A new status comes with each sign of Collab the game shows; most name the same group.
  watch([open, () => group.value.join()], refresh);
  onMounted(() => void keep(bridge.onStats(refresh)));

  return { available, sona, group, known, needed, count, mine, found, rows };
}
