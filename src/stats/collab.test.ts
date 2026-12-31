// `bun test`. The stats window's Collab line.
import { describe, expect, test } from 'bun:test';
import type { CollabStatus } from '../planner/contract/types';
import { track, view, type Step } from './collab';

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
    told: null,
    seen,
    ruled_out,
    against: 0,
  };
}

describe('collab line', () => {
  test('the bar starts empty with every group possible and fills as they go', () => {
    let trail: Step[] = track([], status([0, 1, 2, 3]), null);
    expect(view(status([0, 1, 2, 3]), trail)).toEqual({
      kind: 'open',
      left: 4,
      total: 4,
      progress: 0,
      disagree: '',
    });
    const two = status([0, 1], [], ['DA_Kennen19', 'DA_Varus19']);
    trail = track(trail, two, '1-2');
    expect(view(two, trail)).toMatchObject({ kind: 'open', left: 2, progress: 0.5 });
  });

  test('once known the bar is full, with the champions and the round', () => {
    let trail: Step[] = [{ groups: '0,1,2,3', left: 4, round: null }];
    const known = status([0], ['DA_Taric19']);
    trail = track(trail, known, '2-1');
    expect(view(known, trail)).toEqual({
      kind: 'known',
      units: ['Taric', 'Miss Fortune'],
      picked: false,
      at: '2-1',
      progress: 1,
      disagree: '',
    });
    expect(track(trail, status([0, 1, 2, 3]), '1-1')).toEqual([
      { groups: '0,1,2,3', left: 4, round: null },
    ]);
  });

  test('the reads against the group are named', () => {
    const s = { ...status([0], ['DA_Taric19', 'DA_Sett19'], ['DA_MissFortune19']), against: 4 };
    expect(view(s, [{ groups: '0', left: 1, round: '2-1' }])).toMatchObject({
      disagree: 'Miss Fortune without, Sett with',
    });
    const picked = { ...status([0, 1, 2, 3]), group: 2, picked: 2 };
    expect(view(picked, [{ groups: '0,1,2,3', left: 4, round: null }])).toMatchObject({
      picked: true,
      at: null,
    });
  });
});

describe('collab trail', () => {
  test('one sole group corrected to another takes the round of the correction', () => {
    let trail: Step[] = track([], status([0, 1, 2, 3]), null);
    trail = track(trail, status([1], ['DA_Gnar19']), '2-1');
    const corrected = status([2], ['DA_Gnar19', 'DA_Kennen19', 'DA_Sett19']);
    trail = track(trail, corrected, '3-2');
    expect(view(corrected, trail)).toMatchObject({ kind: 'known', at: '3-2' });
    // The same group again adds nothing.
    expect(track(trail, corrected, '4-1')).toBe(trail);
  });

  test('the weight against every group is said as a weight', () => {
    const s = { ...status([0, 1]), against: 3 };
    expect(view(s, [])).toMatchObject({ disagree: 'reads weigh 3 against every group' });
  });
});
