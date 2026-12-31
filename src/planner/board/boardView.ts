// What the board shows: the plan, or in its place the row the pointer is on, in the list of routes
// to Smeech or of boards with Sona under it.
import { computed, shallowRef, watch, type Ref } from 'vue';
import { withJoining } from './board';
import { heldBy } from './breakdown';
import type { PlannerBridge } from '../contract/bridge';
import type { CatalogIndex } from '../catalog';
import type { PlanView } from '../planView';
import { SMEECH, type Route } from './routes';
import { tallyTraits, type Stars, type TraitTally } from '../tally';
import type { Breakdown } from '../contract/statsTypes';
import type { PlanSummon, PlanUnit } from '../contract/types';
import type { FinishList, FinishRow } from './useFinishes';
import type { RouteList } from './useRoutes';

/** What's under the board: what the ranked boards say of it, or the list the player opened. */
export type Under = 'stats' | 'routes' | 'finishes';

/** A row of either list. */
export type Row = { kind: 'route'; route: Route } | { kind: 'finish'; finish: FinishRow };

export type BoardView =
  | {
      kind: 'plan';
      units: readonly PlanUnit[];
      summons: readonly PlanSummon[];
      tallies: readonly TraitTally[];
      /** What each of `units` holds. */
      items: readonly (readonly string[])[];
    }
  /** The plan's board with those who join it. */
  | {
      kind: 'route';
      units: readonly PlanUnit[];
      summons: readonly PlanSummon[];
      /** Of those who fight, not of all of `units`. */
      tallies: readonly TraitTally[];
      /** Where in `units` those who sit out are. */
      sits: ReadonlySet<number>;
      joins: ReadonlyMap<string, 'buy' | 'bench'>;
    }
  /** A board to end on, which has none of the plan's own units. */
  | {
      kind: 'finish';
      units: readonly PlanUnit[];
      tallies: readonly TraitTally[];
      /** The champions the player has. */
      owned: ReadonlyMap<string, unknown>;
    };

/** A row's board, with its champions in their places. */
type Placed =
  | { kind: 'finish'; units: PlanUnit[] }
  | {
      kind: 'route';
      units: PlanUnit[];
      sits: ReadonlySet<number>;
      joins: ReadonlyMap<string, 'buy' | 'bench'>;
      fighting: PlanUnit[];
      bonus_traits: readonly string[];
    };

const idOf = (row: Row) =>
  row.kind === 'route' ? row.route.team.join() : row.finish.unit_ids.join();

export function useBoardView(options: {
  index: Readonly<Ref<CatalogIndex>>;
  plan: Readonly<Ref<PlanView>>;
  breakdown: Readonly<Ref<Breakdown | null>>;
  /** Everyone the player has. */
  held: Readonly<Ref<Stars>>;
  under: Readonly<Ref<Under>>;
  routes: Pick<RouteList, 'found'>;
  finishes: Pick<FinishList, 'rows' | 'mine'>;
  bridge: Pick<PlannerBridge, 'arrange'>;
  styleAt: (traitId: string, count: number) => number | null;
}) {
  const { index, plan, breakdown, held, under, routes, finishes, bridge, styleAt } = options;

  const rows = computed((): Row[] => {
    if (under.value === 'routes')
      return (routes.found.value ?? []).map((route) => ({ kind: 'route', route }));
    if (under.value === 'finishes')
      return finishes.rows.value.map((finish) => ({ kind: 'finish', finish }));
    return [];
  });
  /** The same row in the list as it is now. */
  const listed = (row: Row | null) =>
    row && (rows.value.find((r) => idOf(r) === idOf(row)) ?? null);
  const pointed = shallowRef<Row | null>(null);
  // Another plan that comes up is there to be seen, though the pointer hasn't left the row.
  watch([under, () => plan.value.id], () => (pointed.value = null));
  // The row under the pointer stays when it's in the next answer too.
  watch(rows, () => (pointed.value = listed(pointed.value)));

  const placed = shallowRef<Placed | null>(null);
  watch(pointed, async (row, _, onCleanup) => {
    let current = true;
    onCleanup(() => (current = false));
    const next = row && (await place(row));
    if (current) placed.value = next;
  });

  async function place(row: Row): Promise<Placed> {
    if (row.kind === 'finish') return { kind: 'finish', units: await arrange(row.finish.unit_ids) };
    const { route } = row;
    const { units, summons, bonus_traits } = plan.value;
    const joins = new Map([
      ...route.bench.map((id) => [id, 'bench'] as const),
      ...route.buys.map((b) => [b.id, 'buy'] as const),
    ]);
    const joining = await arrange([...joins.keys()]);
    // Of a champion's copies, the last go first.
    const sits = new Set(units.flatMap((u, i) => (u.unit_id === SMEECH ? [i] : [])));
    for (const id of route.sits)
      sits.add(units.findLastIndex((u, i) => u.unit_id === id && !sits.has(i)));
    return {
      kind: 'route',
      units: withJoining(units, summons, joining),
      sits,
      joins,
      fighting: route.team.map((unit_id) => ({ unit_id, hex: null })),
      bonus_traits,
    };
  }

  /** Champions in their places; without any when they can't be worked out. */
  async function arrange(ids: string[]): Promise<PlanUnit[]> {
    const [hexes] = await bridge.arrange([ids]).catch(() => [[]]);
    return ids.map((unit_id, i) => ({ unit_id, hex: hexes[i] ?? null }));
  }

  const tally = (units: readonly PlanUnit[], bonus_traits: readonly string[]) =>
    tallyTraits(index.value, units, bonus_traits, styleAt, held.value);

  const view = computed((): BoardView => {
    const board = placed.value;
    const { units, summons, tallies } = plan.value;
    if (!board)
      return { kind: 'plan', units, summons, tallies, items: heldBy(units, breakdown.value) };
    if (board.kind === 'finish')
      return { ...board, tallies: tally(board.units, []), owned: finishes.mine.value };
    const { fighting, bonus_traits, ...route } = board;
    return { ...route, summons, tallies: tally(fighting, bonus_traits) };
  });

  return {
    view,
    /** The pointer is on this row, or on none. */
    point: (row: Row | null) => (pointed.value = listed(row)),
  };
}
