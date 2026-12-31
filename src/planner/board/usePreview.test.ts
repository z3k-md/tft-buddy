// `bun test`. What the board shows for the row the pointer is on, and until when.
import { expect, test } from 'bun:test';
import { computed, ref, shallowRef } from 'vue';
import setpack from '../../../crates/planner/tests/fixtures/setpack.set19.json';
import { mountSetup, settled } from '../../testing';
import { CatalogIndex } from '../catalog';
import { createMockBridge } from '../mock/mock';
import { viewPlan } from '../planView';
import type { Route } from './routes';
import { catalogFromSetpack, type SetPackJson } from '../mock/setpack';
import type { FinishRow } from './useFinishes';
import { usePreview } from './usePreview';

const catalog = catalogFromSetpack(setpack as SetPackJson);
const index = new CatalogIndex(catalog);
const state = await createMockBridge({ catalog }).state();
const KDA = 'DA_KDA19';
const STAR = catalog.units.find((u) => u.traits.includes(KDA))!.id;

const planOf = (id: string, board: string[]) => {
  const units = board.map((unit_id) => ({ unit_id, hex: null }));
  return viewPlan(index, { ...state, active: { ...state.active, id, units } }, null);
};
const finishOf = (...unit_ids: string[]): FinishRow => ({
  unit_ids,
  team: unit_ids,
  kept: 0,
  more: 3,
  from: [],
  top2: 0.7,
  win: 0.5,
});

function setup() {
  const plan = shallowRef(planOf('a', ['DA_Gnar19']));
  const held = shallowRef<ReadonlyMap<string, number>>(new Map());
  const rows = shallowRef<FinishRow[]>([finishOf('DA_Sona19', STAR), finishOf('DA_Sona19')]);
  const found = shallowRef<readonly Route[] | null>(null);
  const open = ref(true);
  const { result } = mountSetup(() =>
    usePreview({
      index: shallowRef(index),
      plan,
      held,
      routes: { open: ref(false), found },
      finishes: {
        open,
        available: computed(() => true),
        rows: computed(() => rows.value),
        mine: computed(() => (held.value.size ? held.value : plan.value.copies)),
      },
      bridge: createMockBridge({ catalog }),
      styleAt: () => null,
    })
  );
  const board = () => result.shown.value?.units.map((u) => u.unit_id) ?? null;
  return { preview: result, plan, held, rows, found, open, board };
}

test('a board to end on takes the place of the plan while the pointer is on it', async () => {
  const { preview, rows, open, board } = setup();
  expect(board()).toBeNull();
  preview.finish.value = rows.value[0];
  await settled();
  expect(board()).toEqual(['DA_Sona19', STAR]);
  preview.finish.value = null;
  await settled();
  expect(board()).toBeNull();
  preview.finish.value = rows.value[0];
  await settled();
  open.value = false;
  await settled();
  expect(board()).toBeNull();
});

test('its champions and traits follow what the player has', async () => {
  const { preview, held, rows } = setup();
  preview.finish.value = rows.value[0];
  await settled();
  const stars = () => preview.shown.value!.tallies.find((t) => t.trait.id === KDA)!.count;
  expect([...preview.shown.value!.owned!.keys()]).toEqual(['DA_Gnar19']);
  expect(stars()).toBe(1);
  held.value = new Map([[STAR, 2]]);
  expect([...preview.shown.value!.owned!.keys()]).toEqual([STAR]);
  expect(stars()).toBe(2);
});

test('another plan that comes up is shown, not the row', async () => {
  const { preview, plan, rows, board } = setup();
  preview.finish.value = rows.value[0];
  await settled();
  // The same plan, edited.
  plan.value = planOf('a', ['DA_Taric19']);
  await settled();
  expect(board()).not.toBeNull();
  plan.value = planOf('b', ['DA_Taric19']);
  await settled();
  expect(board()).toBeNull();
});

test('a row stays while the next answer has it, and goes with it', async () => {
  const { preview, rows, board } = setup();
  preview.finish.value = rows.value[0];
  await settled();
  rows.value = [finishOf('DA_Sona19'), finishOf('DA_Sona19', STAR)];
  await settled();
  expect(preview.finish.value).toBe(rows.value[1]);
  expect(board()).toEqual(['DA_Sona19', STAR]);
  rows.value = [finishOf('DA_Sona19')];
  await settled();
  expect(board()).toBeNull();
});

test('a route shows the plan with those who join and those who sit out', async () => {
  const { preview, plan, found } = setup();
  plan.value = planOf('a', ['DA_Gnar19', 'DA_Taric19']);
  const route: Route = {
    team: ['DA_Gnar19', 'DA_Neeko19'],
    bench: ['DA_Neeko19'],
    buys: [],
    sits: ['DA_Taric19'],
    gains: [],
    losses: [],
  };
  found.value = [route];
  preview.route.value = route;
  await settled();
  const shown = preview.shown.value!;
  expect(shown.units.map((u) => u.unit_id)).toEqual(['DA_Gnar19', 'DA_Taric19', 'DA_Neeko19']);
  expect([...shown.sits!]).toEqual([1]);
  expect([...shown.joins!]).toEqual([['DA_Neeko19', 'bench']]);
  expect(shown.owned).toBeUndefined();
});
