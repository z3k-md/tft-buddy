// `bun test`. The roster over the frozen Set 19 pack.
import { expect, test } from 'bun:test';
import { CatalogIndex } from '../catalog';
import { costTiers, sharedNames } from './roster';
import { set19 } from '../mock/set19';

const { units } = new CatalogIndex(set19);
const sorted = (list: string[]) => [...list].sort((a, b) => a.localeCompare(b));

test('by cost: cheapest first, each by name, every unit once', () => {
  const tiers = costTiers(units);
  expect(tiers.map((t) => t.cost)).toEqual([1, 2, 3, 4, 5, 7]);
  for (const tier of tiers) {
    expect(tier.units.every((u) => u.cost === tier.cost)).toBe(true);
    const names = tier.units.map((u) => u.name);
    expect(names).toEqual(sorted(names));
  }
  expect(tiers.flatMap((t) => t.units)).toHaveLength(units.length);
});

test('only names two units share need the full one', () => {
  expect([...sharedNames(units)]).toEqual(['Akali']);
});
