// The row the pointer is on, in the list of routes to Smeech or of boards with Sona, as the board
// shows it in the plan's place.
import { computed, shallowRef, watch, type Ref } from 'vue';
import { withJoining } from './board';
import type { PlannerBridge } from '../contract/bridge';
import type { CatalogIndex } from '../catalog';
import type { PlanView } from '../planView';
import { SMEECH, type Route } from './routes';
import { tallyTraits, type Stars } from '../tally';
import type { PlanUnit } from '../contract/types';
import type { FinishList, FinishRow } from './useFinishes';
import type { RouteList } from './useRoutes';

export interface PreviewOptions {
  index: Readonly<Ref<CatalogIndex>>;
  plan: Readonly<Ref<PlanView>>;
  /** Everyone the player has. */
  held: Readonly<Ref<Stars>>;
  routes: Pick<RouteList, 'open' | 'found'>;
  finishes: Pick<FinishList, 'open' | 'available' | 'rows' | 'mine'>;
  bridge: Pick<PlannerBridge, 'arrange'>;
  styleAt: (traitId: string, count: number) => number | null;
}

/** A row's board, with its champions in their places. */
interface Arranged {
  units: PlanUnit[];
  /** Where in `units` those who sit out are. */
  sits?: ReadonlySet<number>;
  joins?: ReadonlyMap<string, 'buy' | 'bench'>;
  /** Who counts towards its traits, and the emblems that do. */
  team: PlanUnit[];
  bonus_traits: readonly string[];
  /** A board to end on, which has none of the plan's own units. */
  finish: boolean;
}

export function usePreview(options: PreviewOptions) {
  const { index, plan, held, routes, finishes, bridge, styleAt } = options;
  const route = shallowRef<Route | null>(null);
  const finish = shallowRef<FinishRow | null>(null);
  const clear = () => (route.value = finish.value = null);
  // Another plan that comes up is there to be seen, though the pointer hasn't left the row.
  watch([routes.open, finishes.open, finishes.available, () => plan.value.id], clear);
  // The row under the pointer stays when it's in the next answer too.
  watch(routes.found, (now) => {
    const team = route.value?.team.join();
    route.value = now?.find((r) => r.team.join() === team) ?? null;
  });
  watch(finishes.rows, (now) => {
    const board = finish.value?.unit_ids.join();
    finish.value = now.find((f) => f.unit_ids.join() === board) ?? null;
  });

  const arranged = shallowRef<Arranged | null>(null);
  watch([route, finish], async ([route, finish], _, onCleanup) => {
    let current = true;
    onCleanup(() => (current = false));
    const next = route ? await ofRoute(route) : finish ? await ofFinish(finish) : null;
    if (current) arranged.value = next;
  });

  /** Champions in their places; without any when they can't be worked out. */
  async function placed(ids: string[]): Promise<PlanUnit[]> {
    const [hexes] = await bridge.arrange([ids]).catch(() => [[]]);
    return ids.map((unit_id, i) => ({ unit_id, hex: hexes[i] ?? null }));
  }

  async function ofFinish({ unit_ids }: FinishRow): Promise<Arranged> {
    const units = await placed(unit_ids);
    return { units, team: units, bonus_traits: [], finish: true };
  }

  async function ofRoute(route: Route): Promise<Arranged> {
    const { units, summons, bonus_traits } = plan.value;
    const joins = new Map([
      ...route.bench.map((id) => [id, 'bench'] as const),
      ...route.buys.map((b) => [b.id, 'buy'] as const),
    ]);
    const joining = await placed([...joins.keys()]);
    // Of a champion's copies, the last go first.
    const sits = new Set(units.flatMap((u, i) => (u.unit_id === SMEECH ? [i] : [])));
    for (const id of route.sits)
      sits.add(units.findLastIndex((u, i) => u.unit_id === id && !sits.has(i)));
    return {
      units: withJoining(units, summons, joining),
      sits,
      joins,
      team: route.team.map((unit_id) => ({ unit_id, hex: null })),
      bonus_traits,
      finish: false,
    };
  }

  /** The board to show in the plan's place; null shows the plan. */
  const shown = computed(() => {
    const board = arranged.value;
    if (!board) return null;
    const { team, bonus_traits, finish, ...rest } = board;
    return {
      ...rest,
      tallies: tallyTraits(index.value, team, bonus_traits, styleAt, held.value),
      /** The player's, on a board that isn't the plan's. */
      owned: finish ? finishes.mine.value : undefined,
    };
  });

  return { route, finish, shown };
}
