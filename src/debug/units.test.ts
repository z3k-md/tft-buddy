// `bun test`. How the debug panel lists the player's units.
import { expect, test } from 'bun:test';
import type { BoardUnit } from '../contract';
import { benched, unitLines } from './units';

test('what is not known is a question mark', () => {
  const px = { x: 0, y: 0, w: 1, h: 1 };
  const unit = (over: Partial<BoardUnit>): BoardUnit => ({
    spot: 'A4',
    star: 2,
    unit_id: 'DA_Jinx19',
    size: 100,
    bar: px,
    body: px,
    ...over,
  });
  const bench = unit({ spot: 'bench3', star: null, unit_id: null });
  expect(unitLines([unit({}), bench], () => 'Jinx')).toEqual([
    { spot: 'A4', name: 'Jinx', star: '2★' },
    { spot: 'b3', name: '?', star: '?' },
  ]);
  expect([unit({}), bench].map(benched)).toEqual([false, true]);
});
