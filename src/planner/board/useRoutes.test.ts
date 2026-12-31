// `bun test`. When the routes are looked for, and which answer stands.
import { expect, test } from 'bun:test';
import { ref, shallowRef } from 'vue';
import pack from '../../../crates/planner/tests/fixtures/setpack.set19.json';
import { mountSetup, pending, settled } from '../../testing';
import { CatalogIndex } from '../catalog';
import { createMockBridge } from '../mock/mock';
import { viewPlan } from '../planView';
import type { Route, RouteAsk } from './routes';
import type { RouteJob } from './routesWorker';
import { catalogFromSetpack, type SetPackJson } from '../mock/setpack';
import { useRoutes, workerFinder } from './useRoutes';

const catalog = catalogFromSetpack(pack as SetPackJson);
const index = new CatalogIndex(catalog);
const state = await createMockBridge({ catalog }).state();

function setup() {
  const asked: { ask: RouteAsk; answer: (r: Route[] | null) => void }[] = [];
  const plan = shallowRef(viewPlan(index, state, null));
  const held = shallowRef<ReadonlyMap<string, number>>(new Map());
  const open = ref(false);
  const { result: routes } = mountSetup(() =>
    useRoutes(
      { open, index: shallowRef(index), plan, held },
      {
        find(_, ask) {
          const { promise, resolve } = pending<Route[] | null>();
          asked.push({ ask, answer: resolve });
          return promise;
        },
        stop: () => undefined,
      }
    )
  );
  return { routes, open, plan, held, asked };
}

test('nothing is looked for until the player opens them', async () => {
  const { asked, held, open } = setup();
  held.value = new Map([['DA_Neeko19', 1]]);
  await settled();
  expect(asked).toEqual([]);
  open.value = true;
  await settled();
  expect(asked).toHaveLength(1);
});

test('the bench is everyone the player has who is not on the board', () => {
  const { routes, plan, held } = setup();
  expect(routes.missing.value).toEqual([]);
  const [first] = plan.value.units;
  held.value = new Map([
    [first.unit_id, 2],
    ['DA_Neeko19', 1],
  ]);
  expect(routes.bench.value).toEqual(['DA_Neeko19']);
  expect(routes.missing.value).toEqual(
    [...plan.value.copies.keys()].filter((id) => id !== first.unit_id)
  );
});

test('an answer for a board that changed since is dropped', async () => {
  const { routes, asked, plan, open } = setup();
  open.value = true;
  await settled();
  const [{ unit_id }] = plan.value.units;
  routes.pin(unit_id);
  await settled();
  expect([...asked[1].ask.pinned]).toEqual([unit_id]);
  const newer: Route[] = [];
  asked[1].answer(newer);
  asked[0].answer([]);
  await settled();
  expect(routes.found.value).toBe(newer);
});

test('the team is never smaller than level 9 has, nor larger than a game gives', () => {
  const { routes } = setup();
  routes.resize(false);
  expect(routes.slots.value).toBe(9);
  routes.resize(true);
  expect(routes.slots.value).toBe(10);
  for (let i = 0; i < 9; i++) routes.resize(true);
  expect(routes.slots.value).toBe(12);
});

test('a snapshot of a bigger team makes room for it, and the end of the match takes it back', async () => {
  const { routes, plan, held } = setup();
  const units = catalog.units.slice(0, 11).map(({ id }) => ({ unit_id: id, hex: null }));
  plan.value = viewPlan(index, { ...state, active: { ...state.active, units } }, null);
  await settled();
  expect(routes.slots.value).toBe(9);
  held.value = new Map(units.map((u) => [u.unit_id, 1]));
  await settled();
  expect(routes.slots.value).toBe(plan.value.teamSize);
  held.value = new Map();
  await settled();
  expect(routes.slots.value).toBe(9);
});

test('whom to keep goes with the board', async () => {
  const { routes, plan } = setup();
  const [first, second] = plan.value.units.map((u) => u.unit_id);
  routes.pin(first);
  routes.pin(second);
  routes.pin(first);
  expect([...routes.pinned.value]).toEqual([second]);
  const { active } = state;
  const without = { ...active, units: active.units.filter((u) => u.unit_id !== second) };
  plan.value = viewPlan(index, { ...state, active: without }, null);
  expect(routes.pinned.value.size).toBe(0);
  plan.value = viewPlan(index, { ...state, active: { ...active, id: 'another' } }, null);
  await settled();
  expect(routes.pinned.value.size).toBe(0);
});

test('the search is asked everything it depends on, and again only when that changes', async () => {
  const { routes, plan, held, asked, open } = setup();
  const bonus_traits = [index.emblems[0].trait.id];
  const active = { ...state.active, bonus_traits };
  plan.value = viewPlan(index, { ...state, active }, null);
  held.value = new Map([['DA_Neeko19', 2]]);
  open.value = true;
  routes.resize(true);
  await settled();
  expect(asked).toHaveLength(1);
  expect(asked[0].ask).toEqual({
    board: active.units.map((u) => u.unit_id),
    held: held.value,
    bonus: bonus_traits,
    pinned: new Set(),
    slots: 10,
  });
  plan.value = viewPlan(index, { ...state, active: { ...active, name: 'Another' } }, null);
  await settled();
  expect(asked).toHaveLength(1);
});

test('the verdict says how long the way is, or that it could not be found', async () => {
  const { routes, asked, open } = setup();
  const route = (...buys: string[]): Route => ({
    buys: buys.map((id) => ({ id, or: [] })),
    bench: [],
    sits: [],
    team: buys,
    gains: [],
    losses: [],
  });
  const says = async (found: Route[] | null) => {
    open.value = true;
    await settled();
    asked.at(-1)!.answer(found);
    await settled();
    open.value = false;
    await settled();
    return routes.verdict.value;
  };
  expect(await says([route('a', 'b')])).toBe('Best route · 2 buys');
  expect(await says([route('a'), route('b')])).toBe('1 buy each');
  expect(await says([{ ...route(), bench: ['a'] }])).toBe('No buys needed');
  expect(await says([route()])).toBe('Ready');
  expect(await says([])).toBe('No short route');
  expect(await says(null)).toBe('Couldn’t search');
});

test('Smeech on the board adds nothing to his own unlock', () => {
  const { routes, plan } = setup();
  const units = ['DA_Lucian19', 'DA_Smeech19'].map((unit_id) => ({ unit_id, hex: null }));
  const active = { ...state.active, units, bonus_traits: [] };
  plan.value = viewPlan(index, { ...state, active }, null);
  expect(plan.value.activeTraits).toBe(1);
  expect(routes.active.value).toBe(0);
});

test('only the newest question waits, and a worker that fails is started again', async () => {
  const sent: RouteJob[] = [];
  const workers: Worker[] = [];
  const finder = workerFinder(() => {
    const worker = { postMessage: (job: RouteJob) => sent.push(job), terminate: () => undefined };
    workers.push(worker as unknown as Worker);
    return workers.at(-1)!;
  });
  const ask = (slots: number): RouteAsk => ({
    board: [],
    held: new Map(),
    bonus: [],
    pinned: new Set(),
    slots,
  });
  const slots = () => sent.flatMap((job) => ('ask' in job ? [job.ask.slots] : []));
  const answer = (routes: Route[]) =>
    workers.at(-1)!.onmessage!({ data: { routes } } as MessageEvent);

  const [first, second, third] = [9, 10, 11].map((n) => finder.find(index, ask(n)));
  expect(await second).toBeNull();
  expect(slots()).toEqual([9]);
  const routes: Route[] = [];
  answer(routes);
  expect(await first).toBe(routes);
  expect(slots()).toEqual([9, 11]);

  workers[0].onerror!({ message: 'out of memory' } as ErrorEvent);
  expect(await third).toBeNull();
  const again = finder.find(index, ask(12));
  expect(workers).toHaveLength(2);
  expect(sent.filter((job) => 'catalog' in job)).toHaveLength(2);
  answer(routes);
  expect(await again).toBe(routes);
});
