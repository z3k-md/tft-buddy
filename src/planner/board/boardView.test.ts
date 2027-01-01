// `bun test`. What the board shows for the row the pointer is on, and until when.
import { expect, test } from 'bun:test';
import { computed, ref, shallowRef } from 'vue';
import { mountSetup, settled } from '../../testing';
import { CatalogIndex } from '../catalog';
import { viewPlan } from '../planView';
import type { Route } from './routes';
import { set19, set19Bridge } from '../mock/set19';
import type { FinishRow } from './useFinishes';
import { useBoardView, type BoardView, type Row, type Under } from './boardView';

const catalog = set19;
const index = new CatalogIndex(catalog);
const state = await set19Bridge().state();
const KDA = 'DA_KDA19';
const STAR = catalog.units.find((u) => u.traits.includes(KDA))!.id;

const planOf = (id: string, board: string[]) => {
  const units = board.map((unit_id) => ({ unit_id, hex: null }));
  return viewPlan(index, { ...state, active: { ...state.active, id, units } });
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

function setup(start: Under = 'finishes') {
  const plan = shallowRef(planOf('a', ['DA_Gnar19']));
  const held = shallowRef<ReadonlyMap<string, number>>(new Map());
  const rows = shallowRef<FinishRow[]>([finishOf('DA_Sona19', STAR), finishOf('DA_Sona19')]);
  const found = shallowRef<readonly Route[] | null>(null);
  const under = ref(start);
  const { result } = mountSetup(() =>
    useBoardView({
      index: shallowRef(index),
      plan,
      breakdown: ref(null),
      held,
      under,
      routes: { found },
      finishes: {
        rows: computed(() => rows.value),
        mine: computed(() => (held.value.size ? held.value : plan.value.copies)),
      },
      bridge: set19Bridge(),
    })
  );
  const point = async (row: Row | null) => {
    result.point(row);
    await settled();
  };
  /** The board as it is, which has to be of this kind. */
  function shown<K extends BoardView['kind']>(kind: K) {
    const view = result.view.value;
    expect(view.kind).toBe(kind);
    return view as Extract<BoardView, { kind: K }>;
  }
  const board = () => result.view.value.units.map((u) => u.unit_id);
  return { point, shown, plan, held, rows, found, under, board };
}
const finishRow = (finish: FinishRow): Row => ({ kind: 'finish', finish });

test('a board to end on takes the place of the plan while the pointer is on it', async () => {
  const { point, shown, rows, under, board } = setup();
  expect(shown('plan').items).toEqual([[]]);
  await point(finishRow(rows.value[0]));
  shown('finish');
  expect(board()).toEqual(['DA_Sona19', STAR]);
  await point(null);
  shown('plan');
  expect(board()).toEqual(['DA_Gnar19']);
  await point(finishRow(rows.value[0]));
  under.value = 'stats';
  await settled();
  shown('plan');
});

test('its champions and traits follow what the player has', async () => {
  const { point, shown, held, rows } = setup();
  await point(finishRow(rows.value[0]));
  const stars = () => shown('finish').tallies.find((t) => t.trait.id === KDA)!.count;
  expect([...shown('finish').owned.keys()]).toEqual(['DA_Gnar19']);
  expect(stars()).toBe(1);
  held.value = new Map([[STAR, 2]]);
  expect([...shown('finish').owned.keys()]).toEqual([STAR]);
  expect(stars()).toBe(2);
});

test('another plan that comes up is shown, not the row', async () => {
  const { point, shown, plan, rows } = setup();
  await point(finishRow(rows.value[0]));
  // The same plan, edited.
  plan.value = planOf('a', ['DA_Taric19']);
  await settled();
  shown('finish');
  plan.value = planOf('b', ['DA_Taric19']);
  await settled();
  shown('plan');
});

test('a row stays while the next answer has it, and goes with it', async () => {
  const { point, shown, rows, board } = setup();
  await point(finishRow(rows.value[0]));
  rows.value = [finishOf('DA_Sona19'), finishOf('DA_Sona19', STAR)];
  await settled();
  expect(board()).toEqual(['DA_Sona19', STAR]);
  rows.value = [finishOf('DA_Sona19')];
  await settled();
  shown('plan');
});

test('a route shows the plan with those who join and those who sit out', async () => {
  const { point, shown, plan, found, board } = setup('routes');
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
  await settled();
  await point({ kind: 'route', route });
  const { sits, joins, tallies } = shown('route');
  expect(board()).toEqual(['DA_Gnar19', 'DA_Taric19', 'DA_Neeko19']);
  expect([...sits]).toEqual([1]);
  expect([...joins]).toEqual([['DA_Neeko19', 'bench']]);
  // A trait lights those of them who fight.
  for (const { trait, contributors } of tallies)
    for (const i of contributors) {
      expect(sits.has(i)).toBe(false);
      expect(index.unit(board()[i])!.traits).toContain(trait.id);
    }
  expect(new Set(tallies.flatMap((t) => t.contributors))).toEqual(new Set([0, 2]));
});
