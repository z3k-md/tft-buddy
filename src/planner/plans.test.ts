// `bun test`. The player's own boards, listed once each.
import { expect, test } from 'bun:test';
import setpack from '../../crates/planner/tests/fixtures/setpack.set19.json';
import { CatalogIndex } from './catalog';
import { planFaces, planWith, renamed, savedBoards } from './plans';
import { catalogFromSetpack, type SetPackJson } from './mock/setpack';
import type { Term } from './contract/statsTypes';
import type { PlanSummary } from './contract/types';

const index = new CatalogIndex(catalogFromSetpack(setpack as SetPackJson));
const plan = (id: string, ...unit_ids: string[]): PlanSummary => ({
  id,
  name: id,
  source: 'mine',
  saved: true,
  updated_ms: 0,
  unit_ids,
  bonus_traits: [],
});

const shown = (plans: PlanSummary[], text = '', ...terms: Term[]) =>
  savedBoards(plans, index, terms, text).map((p) => p.id);

test('saved boards show once each, and never an empty one', () => {
  const plans = [
    plan('a', 'x', 'y'),
    plan('empty'),
    plan('b', 'y', 'x', 'x'),
    plan('c', 'x'),
    plan('empty 2'),
  ];
  expect(shown(plans)).toEqual(['a', 'c']);
  // The one hidden is still found by its name.
  expect(shown(plans, 'b')).toEqual(['b']);

  expect(planWith(plans, ['y', 'x'], [], 'c')?.id).toBe('a');
  expect(planWith(plans, ['y', 'x'], [], 'b')?.id).toBe('b');
  expect(planWith(plans, ['y'], [], 'c')).toBeUndefined();
  // An emblem makes it another board.
  expect(planWith(plans, ['y', 'x'], ['jazz'], 'c')).toBeUndefined();
  expect(planWith(plans, [], [], 'empty')).toBeUndefined();

  // An unsaved board isn't listed, and never stands in for the saved one it matches.
  plans.unshift({ ...plan('draft', 'x'), saved: false });
  expect(shown(plans)).toEqual(['a', 'c']);
  expect(planWith(plans, ['x'], [], 'a')?.id).toBe('c');
});

test('a search finds the saved boards with everything in it, or by the text', () => {
  const pentakill = index.traits.find((t) => t.name === 'Pentakill')!;
  const [a, b, c] = index.membersOf(pentakill.id).map((u) => u.id);
  const emblem = index.emblems.find((e) => e.trait.id === pentakill.id)!.item.id;
  const three = plan('three', a, b, c);
  const spat = { ...plan('spat', a, b), bonus_traits: [pentakill.id] };
  const plans = [three, spat, plan('two', a, c)];
  const kayle: Term = { kind: 'unit', id: b, star: 2, exact: false };
  const at3: Term = { kind: 'trait', id: pentakill.id, count: 3 };
  expect(shown(plans, '', kayle)).toEqual(['three', 'spat']);
  expect(shown(plans, '', at3)).toEqual(['three', 'spat']);
  expect(shown(plans, '', kayle, { kind: 'item', id: emblem, on: null })).toEqual(['spat']);
  // A board has no other items.
  expect(shown(plans, '', { kind: 'item', id: 'DA_InfinityEdge', on: null })).toEqual([]);
  expect(shown(plans, 'two', kayle)).toEqual(['three', 'spat', 'two']);
});

test("a row shows ten champions, the plan's dearest", () => {
  const byCost = [...index.units].sort((a, b) => a.cost - b.cost);
  const [cheap, ...dear] = [byCost[0], ...byCost.slice(-10)].map((u) => u.id);
  const faces = planFaces(index, plan('a', ...dear, cheap, cheap));
  expect(faces).toHaveLength(10);
  expect(new Set(faces)).toEqual(new Set(dear));
});

test('a rename saves a new name; Enter alone saves an unsaved plan as it is', () => {
  const kept = { name: 'Jazz', saved: true };
  const draft = { name: 'Jazz', saved: false };
  expect(renamed(kept, ' Jazz 2 ', false)).toBe('Jazz 2');
  expect(renamed(kept, 'Jazz', true)).toBeNull();
  expect(renamed(draft, 'Jazz', true)).toBe('Jazz');
  expect(renamed(draft, 'Jazz', false)).toBeNull();
  expect(renamed(draft, '  ', true)).toBeNull();
});
