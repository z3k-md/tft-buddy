// `bun test`. What's shown of the emblems when there's little room.
import { expect, test } from 'bun:test';
import { chipsIn } from './emblemChips';

test('every chip is shown while they fit, side by side', () => {
  expect(chipsIn(3 * 84 + 2 * 6, 3)).toBe(3);
  expect(chipsIn(Infinity, 9)).toBe(9);
});

test('one pixel less, and the last makes way for a chip that counts it', () => {
  expect(chipsIn(3 * 84 + 2 * 6 - 1, 3)).toBe(2);
  // Which has to fit beside those left, too.
  expect(chipsIn(2 * 84 + 2 * 6 + 36, 3)).toBe(2);
  expect(chipsIn(2 * 84 + 2 * 6 + 35, 3)).toBe(1);
});

test('with no room for a chip they are all counted', () => {
  expect(chipsIn(40, 2)).toBe(0);
  expect(chipsIn(0, 2)).toBe(0);
});
