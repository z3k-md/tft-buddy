// `bun test`. How long ago something was.
import { expect, test } from 'bun:test';
import { ago } from './ago';

test('an age reads as a player says it', () => {
  expect(ago(0, 30_000)).toBe('just now');
  expect(ago(0, 12 * 60_000)).toBe('12 min ago');
  expect(ago(0, 3 * 3600_000)).toBe('3 h ago');
  expect(ago(0, 72 * 3600_000)).toBe('3 d ago');
});
