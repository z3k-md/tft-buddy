// `bun test`. The debug panel's Collab line.
import { describe, expect, test } from 'bun:test';
import type { CollabStatus } from '../contract';
import { narrowed, view } from './collab';

const groups = [
  ['DA_Taric19', 'DA_MissFortune19'],
  ['DA_Gnar19', 'DA_Nasus19'],
  ['DA_Kennen19', 'DA_Sett19'],
  ['DA_Varus19', 'DA_Vayne19'],
];

function status(left: number[], seen: string[] = [], ruled_out: string[] = []): CollabStatus {
  return {
    trait_id: 'DA_Collab19',
    always: ['DA_Sona19'],
    groups,
    left,
    group: left.length === 1 ? left[0] : null,
    picked: null,
    seen,
    ruled_out,
    against: 0,
  };
}

const all = status([0, 1, 2, 3]);
const nameOf = (id: string) => id.slice('DA_'.length, -'19'.length);

describe('collab line', () => {
  test('the bar starts empty with every group possible and fills as they go', () => {
    expect(view(all, narrowed(null, all, null), nameOf)).toEqual({
      kind: 'open',
      left: 4,
      total: 4,
      progress: 0,
      disagree: '',
    });
    const two = status([0, 1], [], ['DA_Kennen19', 'DA_Varus19']);
    expect(view(two, null, nameOf)).toMatchObject({ kind: 'open', left: 2, progress: 0.5 });
  });

  test('once known the bar is full, with the champions and the round', () => {
    const known = status([0], ['DA_Taric19']);
    expect(view(known, narrowed(narrowed(null, all, null), known, '2-1'), nameOf)).toEqual({
      kind: 'known',
      units: ['Taric', 'MissFortune'],
      picked: false,
      at: '2-1',
      progress: 1,
      disagree: '',
    });
  });

  test('the reads against the group are named', () => {
    const s = { ...status([0], ['DA_Taric19', 'DA_Sett19'], ['DA_MissFortune19']), against: 4 };
    expect(view(s, null, nameOf)).toMatchObject({ disagree: 'MissFortune without, Sett with' });
  });

  test('a picked group has no round it became known', () => {
    const picked = { ...status([2], ['DA_Kennen19']), picked: 2 };
    expect(view(picked, narrowed(null, picked, '2-1'), nameOf)).toMatchObject({
      picked: true,
      at: null,
    });
  });

  test('the weight against every group is said as a weight', () => {
    const s = { ...status([0, 1]), against: 3 };
    expect(view(s, null, nameOf)).toMatchObject({ disagree: 'reads weigh 3 against every group' });
  });
});

describe('the round the group became known', () => {
  const at = (...seen: [CollabStatus, string][]) =>
    seen.reduce<ReturnType<typeof narrowed> | null>(
      (last, [s, round]) => narrowed(last, s, round),
      null
    )?.round;
  const gnar = status([1], ['DA_Gnar19']);

  test('stays while the same group is left', () => {
    expect(at([all, '1-1'], [gnar, '2-1'], [gnar, '4-1'])).toBe('2-1');
  });

  test('is the correction’s when one sole group is corrected to another', () => {
    const corrected = status([2], ['DA_Gnar19', 'DA_Kennen19', 'DA_Sett19']);
    expect(at([gnar, '2-1'], [corrected, '3-2'])).toBe('3-2');
  });

  test('is forgotten with a new game', () => {
    expect(at([gnar, '2-1'], [all, '1-1'])).toBeNull();
  });
});
