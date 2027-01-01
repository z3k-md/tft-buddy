// `bun test`. How numbers read.
import { expect, test } from 'bun:test';
import { fmtDelta, fmtGames, fmtShare, less } from './numbers';

test('a delta is what the two averages shown differ by', () => {
  expect(less(4.19, 4.25)).toBe(-0.06);
  expect(less(null, 4.25)).toBeNull();
});

test('a delta reads with a real minus sign and never as -0', () => {
  expect([-0.503, 0.165, -0.004, 0].map(fmtDelta)).toEqual(['−0.50', '+0.17', '±0.00', '±0.00']);
});

test('one game is never "1 games"', () => {
  expect([1, 0, 16_882].map((n) => fmtGames(n))).toEqual(['1 game', '0 games', '16,882 games']);
  expect(fmtGames(16_882, true)).toBe('16.9k games');
});

test('a share under one percent keeps a decimal', () => {
  expect([0.699, 0.0149, 0.0072].map(fmtShare)).toEqual(['70%', '1%', '0.7%']);
  expect([0.0003, 0].map(fmtShare)).toEqual(['<0.1%', '0.0%']);
});
