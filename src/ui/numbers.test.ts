// `bun test`. How numbers read.
import { expect, test } from 'bun:test';
import { fmtDelta, fmtShare, less } from './numbers';

test('a delta is what the two averages shown differ by', () => {
  expect(less(4.19, 4.25)).toBe(-0.06);
  expect(less(null, 4.25)).toBeNull();
});

test('a delta reads with a real minus sign and never as -0', () => {
  expect([-0.503, 0.165, -0.004, 0].map(fmtDelta)).toEqual(['−0.50', '+0.17', '±0.00', '±0.00']);
});

test('a share under one percent keeps a decimal', () => {
  expect([0.699, 0.0149, 0.0072].map(fmtShare)).toEqual(['70%', '1%', '0.7%']);
  expect([0.0003, 0].map(fmtShare)).toEqual(['<0.1%', '0.0%']);
});
