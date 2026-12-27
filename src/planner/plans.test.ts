// `bun test`. The player's own boards, listed once each.
import { expect, test } from 'bun:test';
import setpack from '../../crates/planner/tests/fixtures/setpack.set19.json';
import { CatalogIndex } from './catalog';
import { findPlans, planFaces, planWith, renamed } from './plans';
import { catalogFromSetpack, type SetPackJson } from './setpack';
import type { PlanSummary } from './types';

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

test('saved plans: the active one first, each board once, never an empty one', () => {
  const plans = [
    plan('a', 'x', 'y'),
    plan('empty'),
    plan('b', 'y', 'x', 'x'),
    plan('c', 'x'),
    plan('empty 2'),
  ];
  const shown = (active: string) => findPlans(plans, '', index, active).map((p) => p.id);
  expect(shown('c')).toEqual(['c', 'a']);
  expect(shown('b')).toEqual(['b', 'c']);
  expect(shown('empty')).toEqual(['a', 'c']);

  expect(planWith(plans, ['y', 'x'], [], 'c')?.id).toBe('a');
  expect(planWith(plans, ['y', 'x'], [], 'b')?.id).toBe('b');
  expect(planWith(plans, ['y'], [], 'c')).toBeUndefined();
  // An emblem makes it another board.
  expect(planWith(plans, ['y', 'x'], ['jazz'], 'c')).toBeUndefined();
  expect(planWith(plans, [], [], 'empty')).toBeUndefined();

  // An unsaved board never stands in for the saved one it matches.
  plans.unshift({ ...plan('draft', 'x'), saved: false });
  expect(shown('draft')).toEqual(['draft', 'a', 'c']);
  expect(planWith(plans, ['x'], [], 'a')?.id).toBe('c');
});

test("a row shows ten champions, the plan's dearest, and counts the rest", () => {
  const byCost = [...index.units].sort((a, b) => a.cost - b.cost);
  const [cheap, ...dear] = [byCost[0], ...byCost.slice(-10)];
  const ids = [...dear, cheap, cheap].map((u) => u.id);
  const { faces, more } = planFaces(index, plan('a', ...ids));
  expect(faces).toHaveLength(10);
  expect(new Set(faces)).toEqual(new Set(dear));
  expect(faces.map((u) => u.cost)).toEqual(dear.map((u) => u.cost));
  expect(more).toBe(1);
  expect(planFaces(index, plan('b', cheap.id)).more).toBeLessThan(1);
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
