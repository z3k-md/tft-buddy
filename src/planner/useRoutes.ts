// The routes to Smeech from the board that's up (routes.ts), while the player has them open: they
// follow the board, the bench, the team's size and the champions the player keeps on.
import { computed, onBeforeUnmount, ref, shallowRef, watch, type Ref } from 'vue';
import type { CatalogIndex } from './catalog';
import type { PlanView } from './planView';
import { SMEECH, TEAM_SLOTS, type Route, type RouteAsk } from './routes';
import type { RouteAnswer, RouteJob } from './routesWorker';
import { activeTraits, tallyTraits, type Stars } from './tally';

/** More than augments and items give in any game. */
const MOST_SLOTS = 12;

/** Finds the routes for a board. */
export interface RouteFinder {
  find(index: CatalogIndex, ask: RouteAsk): Promise<Route[]>;
  stop(): void;
}

/** The search in a worker, started at the first question. */
export function workerFinder(): RouteFinder {
  let worker: Worker | null = null;
  let knows: CatalogIndex | null = null;
  let asked = 0;
  const waiting = new Map<number, (routes: Route[]) => void>();
  const send = (job: RouteJob) => worker!.postMessage(job);
  return {
    find(index, ask) {
      if (!worker) {
        worker = new Worker(new URL('./routesWorker.ts', import.meta.url), { type: 'module' });
        worker.onmessage = ({ data }: MessageEvent<RouteAnswer>) => {
          waiting.get(data.n)?.(data.routes);
          waiting.delete(data.n);
        };
      }
      if (knows !== index) {
        send({ catalog: index.catalog, unlockable: index.unlockable });
        knows = index;
      }
      const n = ++asked;
      return new Promise((answer) => {
        waiting.set(n, answer);
        send({ n, ask });
      });
    },
    stop: () => worker?.terminate(),
  };
}

export interface RouteOptions {
  index: Readonly<Ref<CatalogIndex>>;
  plan: Readonly<Ref<PlanView>>;
  /** Everyone the player has. */
  held: Readonly<Ref<Stars>>;
}

export type RouteList = ReturnType<typeof useRoutes>;

export function useRoutes(
  { index, plan, held }: RouteOptions,
  finder: RouteFinder = workerFinder()
) {
  const open = ref(false);
  const slots = ref(TEAM_SLOTS);
  /** The champions the player keeps on the board. */
  const pinned = shallowRef<ReadonlySet<string>>(new Set());
  const found = shallowRef<readonly Route[] | null>(null);
  onBeforeUnmount(finder.stop);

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
    return activeTraits(tallyTraits(index.value, others, bonus_traits, undefined, held.value));
  });

  watch(
    () => open.value && ([index.value, plan.value, held.value, pinned.value, slots.value] as const),
    async (now, _, onCleanup) => {
      if (!now) return;
      let current = true;
      onCleanup(() => (current = false));
      const [idx, { units, bonus_traits }, has, keeps, size] = now;
      const routes = await finder.find(idx, {
        board: units.map((u) => u.unit_id),
        held: has,
        bonus: bonus_traits,
        pinned: keeps,
        slots: size,
      });
      if (current) found.value = routes;
    }
  );

  return {
    open,
    slots,
    pinned,
    bench,
    missing,
    found,
    active,
    /** Keeps a champion on the board in every route, or lets them sit out again. */
    pin(id: string) {
      const next = new Set(pinned.value);
      if (!next.delete(id)) next.add(id);
      pinned.value = next;
    },
    resize(more: boolean) {
      slots.value = Math.min(MOST_SLOTS, Math.max(TEAM_SLOTS, slots.value + (more ? 1 : -1)));
    },
  };
}
