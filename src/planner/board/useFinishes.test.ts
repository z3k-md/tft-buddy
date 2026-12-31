// `bun test`. What the list of boards with Sona says of a match, and when it asks for them.
import { expect, test } from 'bun:test';
import { ref, shallowRef } from 'vue';
import setpack from '../../../crates/planner/tests/fixtures/setpack.set19.json';
import statuses from '../../../crates/planner/tests/fixtures/collab_statuses.json';
import { mountSetup, settled } from '../../testing';
import { CatalogIndex } from '../catalog';
import { withCollab } from '../finder/collab';
import { createMockBridge } from '../mock/mock';
import { viewPlan } from '../planView';
import { catalogFromSetpack, type SetPackJson } from '../mock/setpack';
import type { CollabStatus } from '../contract/types';
import { useFinishes } from './useFinishes';

const catalog = catalogFromSetpack(setpack as SetPackJson);
const state = await createMockBridge({ catalog }).state();
const fresh = statuses.find((s) => s.name === 'fresh')!.value as CollabStatus;
const GROUP = ['DA_Gnar19', 'DA_Taric19', 'DA_Illaoi19', 'DA_Malzahar19', 'DA_19_Ahri'];
const known: CollabStatus = { ...fresh, groups: [GROUP], left: [0], group: 0 };

function setup(status: CollabStatus | null, board: string[] = []) {
  const index = new CatalogIndex(withCollab(catalog, status));
  const units = board.map((unit_id) => ({ unit_id, hex: null }));
  const plan = viewPlan(index, { ...state, active: { ...state.active, units } }, null);
  const mock = createMockBridge({ catalog });
  const asked: string[][] = [];
  let changed = () => {};
  const collab = shallowRef(status);
  const held = shallowRef<ReadonlyMap<string, number>>(new Map());
  const open = ref(false);
  const { result } = mountSetup(() =>
    useFinishes({
      open,
      index: shallowRef(index),
      plan: shallowRef(plan),
      collab,
      held,
      bridge: {
        finishes: (group) => (asked.push(group), mock.finishes(group)),
        onStats: async (cb) => ((changed = cb), () => undefined),
      },
    })
  );
  return { finishes: result, open, collab, held, asked, changed: () => changed() };
}

test('each board says who is left to play until Sona, of those not on it', async () => {
  const { finishes, open } = setup(known);
  open.value = true;
  await settled();
  for (const row of finishes.rows.value) {
    expect(row.team).toHaveLength(row.unit_ids.length - 1);
    expect(row.team).not.toContain('DA_Sona19');
    const kept = GROUP.filter((id) => row.unit_ids.includes(id));
    expect(new Set(row.team.slice(0, kept.length))).toEqual(new Set(kept));
    expect(new Set([...kept, ...row.from])).toEqual(new Set(GROUP));
    expect([row.kept, row.more]).toEqual([kept.length, Math.max(0, 3 - kept.length)]);
  }
  expect(finishes.rows.value[0].more).toBe(1);
});

test("the board's Collab is counted without Sona's own", () => {
  const { finishes } = setup(known, ['DA_Gnar19', 'DA_Taric19', 'DA_Neeko19', 'DA_Sona19']);
  expect([finishes.count.value, finishes.needed.value]).toEqual([2, 3]);
});

test('the player has whom the last snapshot saw, or without one whom the board that is up has', () => {
  const { finishes, held } = setup(known, ['DA_Gnar19']);
  expect([...finishes.mine.value.keys()]).toEqual(['DA_Gnar19']);
  held.value = new Map([['DA_Illaoi19', 2]]);
  expect([...finishes.mine.value.keys()]).toEqual(['DA_Illaoi19']);
});

test('they are asked for once open, and again for another group or newer stats', async () => {
  const { finishes, open, collab, asked, changed } = setup(fresh);
  changed();
  await settled();
  expect(asked).toEqual([]);
  open.value = true;
  await settled();
  expect(asked).toEqual([[]]);
  expect(finishes.rows.value.every((row) => row.from.length === 0)).toBe(true);
  // A sign that settles nothing.
  collab.value = { ...fresh, seen: ['DA_Gnar19'] };
  await settled();
  expect(asked).toHaveLength(1);
  collab.value = known;
  await settled();
  expect(new Set(asked[1])).toEqual(new Set(GROUP));
  changed();
  await settled();
  expect(asked).toHaveLength(3);
});

test('closed, the list forgets the order it had', async () => {
  const { finishes, open } = setup(known);
  open.value = true;
  await settled();
  expect(finishes.rows.value).not.toEqual([]);
  open.value = false;
  await settled();
  expect(finishes.found.value).toBeNull();
});

test('they are there for a known group or a board, in a set with Collab', () => {
  const available = (status: CollabStatus | null, board?: string[]) =>
    setup(status, board).finishes.available.value;
  expect(available(known)).toBe(true);
  expect(available(fresh, ['DA_Gnar19'])).toBe(true);
  expect(available(fresh)).toBe(false);
  expect(available(null, ['DA_Gnar19'])).toBe(false);
});
