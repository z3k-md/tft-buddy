// The routes to Smeech from the board that's up (routes.ts), while the player has them open: they
// follow the board, the bench, the team's size and the champions the player keeps on.
import { computed, onBeforeUnmount, ref, shallowRef, watch, type Ref } from 'vue';
import type { CatalogIndex } from '../catalog';
import { plural } from '../../ui/numbers';
import type { PlanView } from '../planView';
import { workerFinder, type RouteFinder } from './routeFinder';
import { SMEECH, TEAM_SLOTS, type Route, type RouteAsk } from './routes';
import { activeTraits, tallyTraits, type Stars } from '../tally';

/** More than augments and items give in any game. */
const MOST_SLOTS = 12;

export interface RouteOptions {
  /** Whether the player has them open. */
  open: Readonly<Ref<boolean>>;
  index: Readonly<Ref<CatalogIndex>>;
  plan: Readonly<Ref<PlanView>>;
  /** Everyone the player has. */
  held: Readonly<Ref<Stars>>;
}

export type RouteList = ReturnType<typeof useRoutes>;

export function useRoutes(
  { open, index, plan, held }: RouteOptions,
  finder: RouteFinder = workerFinder()
) {
  const slots = ref(TEAM_SLOTS);
  const kept = shallowRef<ReadonlySet<string>>(new Set());
  /** The champions the player keeps on the board. */
  const pinned = computed(() => new Set([...kept.value].filter((id) => plan.value.copies.has(id))));
  const found = shallowRef<readonly Route[] | null>(null);
  /** What's found is for the board as it was; the next answer is on its way. */
  const busy = ref(false);
  /** The last search broke down. */
  const failed = ref(false);
  onBeforeUnmount(finder.stop);

  const planId = computed(() => plan.value.id);
  watch(planId, () => (kept.value = new Set()));
  watch([open, planId], () => {
    found.value = null;
    failed.value = false;
  });
  // A new map comes with each snapshot, and an empty one once the match is over.
  watch(held, ({ size }) => {
    slots.value = size
      ? Math.min(MOST_SLOTS, Math.max(slots.value, plan.value.teamSize))
      : TEAM_SLOTS;
  });

  const bench = computed(() =>
    [...held.value.keys()].filter((id) => id !== SMEECH && !plan.value.copies.has(id))
  );

  /** Who on the board the player didn't have at the last snapshot; no one before there is one. */
  const missing = computed(() =>
    held.value.size
      ? [...plan.value.copies.keys()].filter((id) => id !== SMEECH && !held.value.has(id))
      : []
  );

  /** The board's active traits. Smeech's own don't count: he isn't there until he's unlocked. */
  const active = computed(() => {
    const { units, copies, bonus_traits, activeTraits: all } = plan.value;
    if (!copies.has(SMEECH)) return all;
    const others = units.filter((u) => u.unit_id !== SMEECH);
    return activeTraits(tallyTraits(index.value, others, bonus_traits, held.value));
  });

  /** The board needs no change. */
  const ready = computed(() => {
    const best = found.value?.[0];
    return !!best && !best.buys.length && !best.bench.length && !best.sits.length;
  });
  const verdict = computed(() => {
    if (failed.value) return 'Couldn’t search';
    if (!found.value) return '';
    const [best] = found.value;
    if (!best) return 'No short route';
    const n = best.buys.length;
    if (ready.value) return 'Ready';
    if (!n) return 'No buys needed';
    const buys = `${n} ${plural(n, 'buy')}`;
    return found.value.length > 1 ? `${buys} each` : `Best route · ${buys}`;
  });

  const question = computed((): RouteAsk => ({
    board: plan.value.units.map((u) => u.unit_id),
    held: held.value,
    bonus: plan.value.bonus_traits,
    pinned: pinned.value,
    slots: slots.value,
  }));
  // A plan changes in ways that change no route: its name, its flag, where a unit stands.
  const asked = computed(() => {
    const { held, pinned, ...rest } = question.value;
    return JSON.stringify([rest, [...held], [...pinned]]);
  });
  watch([open, index, asked, planId], async ([on], _, onCleanup) => {
    busy.value = on;
    if (!on) return;
    let current = true;
    onCleanup(() => (current = false));
    const routes = await finder.find(index.value, question.value);
    if (!current) return;
    busy.value = false;
    failed.value = !routes;
    found.value = routes;
  });

  return {
    slots,
    pinned,
    bench,
    missing,
    found,
    busy,
    ready,
    verdict,
    active,
    /** Keeps a champion on the board in every route, or lets them sit out again. */
    pin(id: string) {
      const next = new Set(pinned.value);
      if (!next.delete(id)) next.add(id);
      kept.value = next;
    },
    resize(more: boolean) {
      slots.value = Math.min(MOST_SLOTS, Math.max(TEAM_SLOTS, slots.value + (more ? 1 : -1)));
    },
  };
}
