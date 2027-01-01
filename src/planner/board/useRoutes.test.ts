// `bun test`. When the routes are looked for, and which answer stands.
import { expect, test } from 'bun:test';
import { ref, shallowRef } from 'vue';
import { mountSetup, pending, settled } from '../../testing';
import { CatalogIndex } from '../catalog';
import { viewPlan } from '../planView';
import type { Route, RouteAsk } from './routes';
import { set19, set19Bridge } from '../mock/set19';
import { useRoutes } from './useRoutes';

const catalog = set19;
const index = new CatalogIndex(catalog);
const state = await set19Bridge().state();

function setup() {
  const asked: { ask: RouteAsk; answer: (r: Route[] | null) => void }[] = [];
  const plan = shallowRef(viewPlan(index, state));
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

test('closed, or with another board up, the routes are gone until the next answer', async () => {
  const { routes, asked, plan, open } = setup();
  const answered = async () => {
    asked.at(-1)!.answer([]);
    await settled();
  };
  open.value = true;
  await settled();
  await answered();
  expect(routes.found.value).toEqual([]);
  plan.value = viewPlan(index, { ...state, active: { ...state.active, id: 'another' } });
  await settled();
  expect(routes.found.value).toBeNull();
  await answered();
  expect(routes.found.value).toEqual([]);
  open.value = false;
  await settled();
  expect(routes.found.value).toBeNull();
});

test('while the board on screen is another than the routes are for, they say so', async () => {
  const { routes, asked, open } = setup();
  open.value = true;
  await settled();
  expect(routes.busy.value).toBe(true);
  asked[0].answer([]);
  await settled();
  expect(routes.busy.value).toBe(false);
  routes.resize(true);
  await settled();
  expect([routes.found.value, routes.busy.value]).toEqual([[], true]);
  asked[1].answer([]);
  await settled();
  expect(routes.busy.value).toBe(false);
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
  plan.value = viewPlan(index, { ...state, active: { ...state.active, units } });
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
  plan.value = viewPlan(index, { ...state, active: without });
  expect(routes.pinned.value.size).toBe(0);
  plan.value = viewPlan(index, { ...state, active: { ...active, id: 'another' } });
  await settled();
  expect(routes.pinned.value.size).toBe(0);
});

test('the search is asked everything it depends on, and again only when that changes', async () => {
  const { routes, plan, held, asked, open } = setup();
  const bonus_traits = [index.emblems[0].trait.id];
  const active = { ...state.active, bonus_traits };
  plan.value = viewPlan(index, { ...state, active });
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
  plan.value = viewPlan(index, { ...state, active: { ...active, name: 'Another' } });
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
    const { value } = routes.verdict;
    open.value = false;
    await settled();
    return value;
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
  plan.value = viewPlan(index, { ...state, active });
  expect(plan.value.activeTraits).toBe(1);
  expect(routes.active.value).toBe(0);
});
