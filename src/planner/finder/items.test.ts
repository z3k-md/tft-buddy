import { expect, test } from 'bun:test';
import pack from '../../../crates/link/tests/fixtures/stats.json';
import setpack from '../../../crates/planner/tests/fixtures/setpack.set19.json';
import { catalogFromSetpack, type SetPackJson } from '../mock/setpack';
import { byComponents, holdItem } from './items';

test('items sit by component, the sword ones first and gloves on gloves last', () => {
  const counted = new Set(pack.items);
  const crafted = catalogFromSetpack(setpack as unknown as SetPackJson).items.filter((i) =>
    counted.has(i.id)
  );
  expect(crafted.length).toBe(36);
  const ids = byComponents(crafted).map((i) => i.id);
  expect(ids[0]).toBe('DA_Deathblade');
  expect(ids.at(-1)).toBe('DA_ThiefsGloves');
});

test('a click holds one more, the same item again included, and swaps the third when full', () => {
  expect(holdItem([], 'A')).toEqual(['A']);
  expect(holdItem(['A'], 'A')).toEqual(['A', 'A']);
  expect(holdItem(['A', 'A'], 'B')).toEqual(['A', 'A', 'B']);
  expect(holdItem(['A', 'A', 'B'], 'C')).toEqual(['A', 'A', 'C']);
  expect(holdItem(['A', 'B'], 'DA_ThiefsGloves')).toEqual(['DA_ThiefsGloves']);
  expect(holdItem(['DA_ThiefsGloves'], 'A')).toEqual(['A']);
  expect(holdItem(['A', 'B', 'C'], 'ARadiant')).toEqual(['ARadiant', 'B', 'C']);
  expect(holdItem(['A', 'B', 'C'], 'D_Radiant')).toEqual(['A', 'B', 'D_Radiant']);
});
