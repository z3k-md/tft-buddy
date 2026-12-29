// `bun test`. When the routes are looked for, and which answer stands.
import { expect, test } from 'bun:test';
import { shallowRef } from 'vue';
import pack from '../../crates/planner/tests/fixtures/setpack.set19.json';
import { mountSetup, pending, settled } from '../testing';
import { CatalogIndex } from './catalog';
import { createMockBridge } from './mock';
import { viewPlan } from './planView';
import type { Route, RouteAsk } from './routes';
import { catalogFromSetpack, type SetPackJson } from './setpack';
import { useRoutes } from './useRoutes';

const catalog = catalogFromSetpack(pack as SetPackJson);
const index = new CatalogIndex(catalog);
const state = await createMockBridge({ catalog }).state();

function setup() {
  const asked: { ask: RouteAsk; answer: (r: Route[]) => void }[] = [];
  const plan = shallowRef(viewPlan(index, state, null));
  const held = shallowRef<ReadonlyMap<string, number>>(new Map());
  const { result: routes, unmount } = mountSetup(() =>
    useRoutes(
      { index: shallowRef(index), plan, held },
      {
        find(_, ask) {
          const { promise, resolve } = pending<Route[]>();
          asked.push({ ask, answer: resolve });
          return promise;
        },
        stop: () => undefined,
      }
    )
  );
  return { routes, plan, held, asked, unmount };
}

test('nothing is looked for until the player opens them', async () => {
  const { routes, asked, held } = setup();
  held.value = new Map([['DA_Neeko19', 1]]);
  await settled();
  expect(asked).toEqual([]);
  routes.open.value = true;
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
  const { routes, asked } = setup();
  routes.open.value = true;
  await settled();
  routes.pin('DA_Lux19');
  await settled();
  expect([...asked[1].ask.pinned]).toEqual(['DA_Lux19']);
  const newer: Route[] = [];
  asked[1].answer(newer);
  asked[0].answer([]);
  await settled();
  expect(routes.found.value).toBe(newer);
});

test('the team is never smaller than level 9 has', () => {
  const { routes } = setup();
  routes.resize(false);
  expect(routes.slots.value).toBe(9);
  routes.resize(true);
  expect(routes.slots.value).toBe(10);
});

test('Smeech on the board adds nothing to his own unlock', () => {
  const { routes, plan } = setup();
  const units = ['DA_Lucian19', 'DA_Smeech19'].map((unit_id) => ({ unit_id, hex: null }));
  const active = { ...state.active, units, bonus_traits: [] };
  plan.value = viewPlan(index, { ...state, active }, null);
  expect(plan.value.activeTraits).toBe(1);
  expect(routes.active.value).toBe(0);
});
