import { expect, test } from 'bun:test';

import { entries, type Exported } from './augments';

const augment = (apiName: string, icon: string, rarity: string, rounds?: string[]): Exported => ({
  apiName,
  name: apiName,
  icon,
  rarity,
  rounds,
});

test('an augment without an icon goes by one with its art, in its own colour', () => {
  const all = [
    augment('Scheme', 'pyramid', 'Gold', ['2-1', '3-2']),
    augment('Scheme2', 'pyramid', 'Silver'),
    augment('Tax', 'tax', 'Silver', ['2-1']),
  ];
  const [found, missing] = entries(all, new Set(['Scheme']));
  expect(found.map((e) => [e.info.id, e.icon, e.recoloured])).toEqual([
    ['Scheme', 'Scheme', false],
    ['Scheme2', 'Scheme', true],
  ]);
  expect(found[0].info.tier).toBe('gold');
  expect(found[0].info.rounds).toEqual([
    { stage: 2, round: 1 },
    { stage: 3, round: 2 },
  ]);
  expect(missing.map((a) => a.apiName)).toEqual(['Tax']);
});

test('art of its own tier comes first', () => {
  const all = [
    augment('Gold', 'art', 'Gold'),
    augment('Silver', 'art', 'Silver'),
    augment('Silver+', 'art', 'Silver'),
  ];
  const [found] = entries(all, new Set(['Gold', 'Silver']));
  expect(found[2]).toMatchObject({ icon: 'Silver', recoloured: false });
});
