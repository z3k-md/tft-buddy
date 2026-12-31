// `bun test`. How the stats window shows a held, covered or doubted field.
import { describe, expect, test } from 'bun:test';
import { STALE_MS, show } from './known';
import type { Known } from '../contract';

const NOW = 100_000;
const known = (over: Partial<Known<number>>): Known<number> => ({
  value: 4,
  confirmed_ms: NOW,
  changed_ms: NOW,
  sight: 'seen',
  raw: '',
  doubt: null,
  ...over,
});
const lvl = (over: Partial<Known<number>>) => show(known(over), NOW, (v) => `L${v}`);

describe('a known field', () => {
  test('in sight it is plain', () => {
    expect(lvl({})).toEqual({ text: 'L4', dim: false, bad: '' });
  });

  test('covered, its held value is dimmed', () => {
    expect(lvl({ sight: 'hidden' })).toEqual({ text: 'L4', dim: true, bad: '' });
  });

  test('unreadable, the text read stands beside the held value', () => {
    expect(lvl({ sight: 'unreadable', raw: 'Lv?' })).toEqual({ text: 'L4', dim: true, bad: 'Lv?' });
    expect(lvl({ sight: 'unreadable' }).bad).toBe('?');
  });

  test('a value in doubt stands beside the trusted one', () => {
    const doubt = { value: 9, t_ms: NOW };
    expect(lvl({ sight: 'doubted', doubt })).toEqual({ text: 'L4', dim: true, bad: 'L9?' });
    // An older doubt isn't what a covered field shows.
    expect(lvl({ sight: 'hidden', doubt }).bad).toBe('');
  });

  test('never read is a dash, or only what was read', () => {
    expect(lvl({ value: null, sight: 'hidden' }).text).toBe('—');
    expect(lvl({ value: null, sight: 'unreadable', raw: 'x' })).toMatchObject({
      text: '',
      bad: 'x',
    });
  });

  test('a lane that stopped leaves its value held', () => {
    expect(lvl({ confirmed_ms: NOW - STALE_MS - 1 }).dim).toBe(true);
  });
});
