import { expect, test } from 'bun:test';
import { createAim, SETTLE_MS } from './ticks';
import type { TickBox } from '../contract';

const box = (index: number, unit_id: string): TickBox => ({
  index,
  unit_id,
  ambiguous: false,
  flag: null,
  x: 0,
  y: 0,
  w: 1,
  h: 1,
});

test('a press counts once its box has shown the same champion long enough to be aimed at', () => {
  const aim = createAim();
  aim.show([box(0, 'jinx'), box(3, 'lux')], 0);
  expect(aim.meant(0, SETTLE_MS - 1)).toBe(false);
  // Sent again unchanged: still the same box.
  aim.show([box(0, 'jinx'), box(3, 'lux')], 200);
  expect(aim.meant(0, SETTLE_MS)).toBe(true);
  // A reroll puts Ashe under the cursor and takes slot 3's box away.
  aim.show([box(0, 'ashe')], 1000);
  expect(aim.meant(0, 1000 + SETTLE_MS - 1)).toBe(false);
  expect(aim.meant(0, 1000 + SETTLE_MS)).toBe(true);
  expect(aim.meant(3, 5000)).toBe(false);
});
