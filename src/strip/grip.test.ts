// `bun test`. The plan strip's grip.
import { expect, test } from 'bun:test';
import { wanted } from './grip';

test('the corner follows a pointer along the diagonal', () => {
  expect(wanted(573, 74, 0, 0)).toBe(1);
  expect(wanted(573, 74, 573, 74)).toBeCloseTo(2);
  expect(wanted(573, 74, -573 / 2, -74 / 2)).toBeCloseTo(0.5);
});

test('a pointer straight across the diagonal changes nothing, and past the top left stops', () => {
  expect(wanted(100, 100, 30, -30)).toBeCloseTo(1);
  expect(wanted(573, 74, -2000, 0)).toBe(0);
});
