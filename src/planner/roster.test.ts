// `bun test`. The roster's groups over the frozen Set 19 pack.
import { describe, expect, test } from 'bun:test';
import setpack from '../../crates/planner/tests/fixtures/setpack.set19.json';
import { CatalogIndex } from './catalog';
import { groupFor, reached, rosterSections, sharedNames, traitOrder } from './roster';
import { catalogFromSetpack, type SetPackJson } from './setpack';
import { tallyTraits } from './tally';
import type { RosterGroup } from './types';

const index = new CatalogIndex(catalogFromSetpack(setpack as unknown as SetPackJson));
const tallies = (...ids: string[]) =>
  new Map(
    tallyTraits(
      index,
      ids.map((unit_id) => ({ unit_id, hex: null }))
    ).map((t) => [t.trait.id, t])
  );
const none = tallies();
const sections = (group: RosterGroup, units = index.units, byTrait = none) =>
  rosterSections(index, units, group, byTrait, traitOrder(index, byTrait));
const names = (units: readonly { name: string }[]) => units.map((u) => u.name);
const sorted = (list: string[]) => [...list].sort((a, b) => a.localeCompare(b));

test('a grouping the catalog can’t show gives way to the nearest one it can', () => {
  const all: RosterGroup[] = ['cost', 'origin', 'class', 'trait', 'name'];
  expect(all.map((g) => groupFor(g, true))).toEqual(['cost', 'origin', 'class', 'origin', 'name']);
  expect(all.map((g) => groupFor(g, false))).toEqual(['cost', 'trait', 'trait', 'trait', 'name']);
});

describe('rosterSections', () => {
  test('A–Z is one unnamed section', () => {
    const [all, ...rest] = sections('name');
    expect(rest).toEqual([]);
    expect(all.label).toBe('');
    expect(names(all.units)).toEqual(sorted(names(index.units)));
  });

  test('by cost: cheapest first, each by name, every unit once', () => {
    const all = sections('cost');
    const costs = all.map((s) => s.cost!);
    expect(costs).toEqual([...new Set(index.units.map((u) => u.cost))].sort((a, b) => a - b));
    for (const s of all) {
      expect(s.label).toBe(`${s.cost} cost`);
      expect(s.units.every((u) => u.cost === s.cost)).toBe(true);
      expect(names(s.units)).toEqual(sorted(names(s.units)));
    }
    expect(all.flatMap((s) => s.units)).toHaveLength(index.units.length);
  });

  test('by origin and class: only that kind, no empty section, nobody missing', () => {
    for (const kind of ['origin', 'class'] as const) {
      const all = sections(kind);
      const traits = all.filter((s) => s.trait);
      expect(traits.length).toBeGreaterThan(0);
      for (const s of traits) {
        expect(s.trait!.kind).toBe(kind);
        expect(s.units.length).toBeGreaterThan(0);
        const costs = s.units.map((u) => u.cost);
        expect(costs).toEqual([...costs].sort((a, b) => a - b));
      }
      expect(new Set(all.flatMap((s) => names(s.units)))).toEqual(new Set(names(index.units)));
    }
  });

  test('units no group holds close the list as "Other"', () => {
    const loner = { ...index.units[0], id: 'loner', name: 'Loner', traits: [] };
    const all = sections('trait', [loner, ...index.units]);
    expect(all.at(-1)!.key).toBe('other');
    expect(names(all.at(-1)!.units)).toContain('Loner');
  });

  test("the plan's traits lead, and hold still in a frozen order", () => {
    const [unit] = index.units.filter((u) =>
      index.shared('origin').some((t) => u.traits.includes(t.id))
    );
    const mine = tallies(unit.id);
    const first = sections('origin', index.units, mine)[0];
    expect(unit.traits).toContain(first.key);
    expect(first.have).toBe(1);

    // The order was frozen before the unit was added: the counts change, the places don't.
    const before = sections('origin');
    const after = rosterSections(index, index.units, 'origin', mine, traitOrder(index, none));
    expect(after.map((s) => s.key)).toEqual(before.map((s) => s.key));
    expect(after.find((s) => s.key === first.key)!.have).toBe(1);
  });
});

test('traits no unit in the plan has are ordered by name', () => {
  const label = (id: string) => index.trait(id)!.name;
  expect(traitOrder(index, none).map(label)).toEqual(sorted(names(index.traits)));
});

test('the breakpoint reached', () => {
  const trait = { ...index.traits[0], breakpoints: [2, 4, 6] };
  expect([0, 1, 2, 3, 4, 6, 9].map((n) => reached(trait, n))).toEqual([-1, -1, 0, 0, 1, 2, 2]);
});

test('only names two units share need the full one', () => {
  expect([...sharedNames(index.units)]).toEqual(['Akali']);
});
