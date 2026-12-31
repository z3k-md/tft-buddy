// `bun test`. Picking final levels.
import { expect, test } from 'bun:test';
import { averageAt, columnOf, covers, levelsText, toggleLevel } from './levels';
import type { Levels } from './contract/statsTypes';

/** The columns picked after clicking these. */
function clicked(...columns: number[]) {
  const levels = columns.reduce<Levels | null>(toggleLevel, null);
  return levels && [0, 1, 2, 3].filter((at) => covers(levels, at));
}

test('a level clicked joins the ones beside it, and leaves when it is at an end', () => {
  expect(clicked(1)).toEqual([1]);
  expect(clicked(1, 1)).toBeNull();
  expect(clicked(1, 0)).toEqual([0, 1]);
  expect(clicked(0, 1, 2)).toEqual([0, 1, 2]);
  expect(clicked(0, 1, 0)).toEqual([1]);
  expect(clicked(0, 1, 1)).toEqual([0]);
  // Not beside them, or inside: it starts over.
  expect(clicked(0, 3)).toEqual([3]);
  expect(clicked(0, 1, 2, 1)).toEqual([1]);
});

test('every level is no filter at all', () => {
  expect(clicked(0, 1, 2, 3)).toBeNull();
});

test('levels average by their games', () => {
  const cells = [6, 5, null, 2].map((average, i) => ({ average, boards: 100 * (i + 1) }));
  expect(averageAt(cells, { from: 0, to: 8 })).toBeCloseTo(5.33, 2);
  expect(averageAt(cells, { from: 8, to: 9 })).toBe(5);
  expect(averageAt(cells, { from: 9, to: 9 })).toBeNull();
});

test('the levels picked are said in words', () => {
  const text = (...columns: number[]) =>
    levelsText(columns.reduce<Levels | null>(toggleLevel, null)!);
  expect([text(0), text(1), text(3)]).toEqual([
    'level 7 or lower',
    'level 8',
    'level 10 or higher',
  ]);
  expect([text(0, 1), text(1, 2), text(2, 3)]).toEqual([
    'level 8 or lower',
    'levels 8 and 9',
    'level 9 or higher',
  ]);
  expect([6, 7, 8, 10, 11].map(columnOf)).toEqual([0, 0, 1, 3, 3]);
});
