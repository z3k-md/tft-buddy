// `bun test`. What finds a Collab group in the picker.
import { expect, test } from 'bun:test';
import type { CollabStatus } from '../../contract';
import { CatalogIndex } from '../catalog';
import { set19 } from '../mock/set19';
import { groupsWith } from './collabGroups';

const index = new CatalogIndex(set19);
const named = (name: string) => index.units.find((u) => u.name === name)!.id;
const status = {
  groups: [['Dr. Mundo', 'Kayle'], ['Twisted Fate'], ['Miss Fortune', 'Kayle']].map((g) =>
    g.map(named)
  ),
  left: [1, 2],
} as Partial<CollabStatus> as CollabStatus;
const found = (typed: string) => groupsWith(index, status, typed).map((g) => g.i);

test('a group is found by what the search finds its champions by', () => {
  for (const [typed, group] of [
    ['mundo', 0],
    ['tf', 1],
    ['twisted fate', 1],
    ['mf', 2],
    ['fortune', 2],
  ] as const)
    expect([typed, ...found(typed)]).toEqual([typed, group]);
  expect(found('zed')).toEqual([]);
});

test('those still possible come first', () => {
  expect(found('')).toEqual([1, 2, 0]);
  expect(found('kayle')).toEqual([2, 0]);
});
