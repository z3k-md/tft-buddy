// `bun test`. The roster over the frozen Set 19 pack.
import { expect, test } from 'bun:test';
import setpack from '../../../crates/planner/tests/fixtures/setpack.set19.json';
import { CatalogIndex } from '../catalog';
import { costTiers, sharedNames } from './roster';
import { catalogFromSetpack, type SetPackJson } from '../mock/setpack';

const { units } = new CatalogIndex(catalogFromSetpack(setpack as unknown as SetPackJson));
const sorted = (list: string[]) => [...list].sort((a, b) => a.localeCompare(b));

test('by cost: cheapest first, each by name, every unit once', () => {
  const tiers = costTiers(units);
  const costs = [...new Set(units.map((u) => u.cost))].sort((a, b) => a - b);
  expect(tiers.map((t) => t.cost)).toEqual(costs);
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
