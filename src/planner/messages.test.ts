// `bun test`. The planner's toasts, word for word.
import { expect, test } from 'bun:test';
import { importText, refusedText, snapshotText } from './messages';

test('a snapshot says what it copied and what it left out', () => {
  const plain = {
    added: 8,
    unread: 0,
    extra: 0,
    round: null,
    changing: false,
    emblems_read: true,
    held: [],
  };
  expect(snapshotText(plain)).toBe('Copied 8 units');
  expect(snapshotText({ ...plain, added: 1, round: '3-2' })).toBe('Copied 1 unit from 3-2');
  expect(snapshotText({ ...plain, extra: 1 })).toBe('Copied 8 units · 1 extra copy left out');
  expect(snapshotText({ ...plain, emblems_read: false })).toBe(
    'Copied 8 units · emblems couldn’t be read'
  );
  expect(
    snapshotText({
      ...plain,
      added: 7,
      unread: 1,
      extra: 2,
      round: '4-1',
      changing: true,
      emblems_read: false,
    })
  ).toBe(
    'Copied 7 units from 4-1 · 1 couldn’t be read · 2 extra copies left out · board was still changing'
  );
});

test('an import counts its units, skips and all', () => {
  const report = { added: ['a'], unknown_ids: [], set: 'TFTSet19' };
  expect(importText(report)).toBe('Imported 1 unit');
  expect(importText({ added: ['a', 'b'], unknown_ids: [4095], set: 'None' })).toBe(
    'Imported 2 units · 1 unknown skipped · PBE code'
  );
});

test('a refused team code says why', () => {
  expect(refusedText('empty', [])).toBe('Add units to get a team code');
  expect(refusedText('too_many', [])).toBe('A team code holds 10 different units');
  expect(refusedText('no_id', ['Ahri', 'Elise'])).toBe('No team-code id for Ahri, Elise');
});
