// `bun test`. Trait tallies over the shared fixture catalog and plans.
import { describe, expect, test } from 'bun:test';
import catalog from '../../crates/planner/tests/fixtures/catalog.json';
import plans from '../../crates/planner/tests/fixtures/plans.json';
import { CatalogIndex } from './catalog';
import { activeTraits, nextSteps, styleFor, tallyTraits } from './tally';
import type { Catalog, Plan, PlanUnit } from './contract/types';

const index = new CatalogIndex(catalog as Catalog);
const plan = (name: string) =>
  (plans as { name: string; value: Plan }[]).find((c) => c.name === name)!.value;
const u = (unit_id: string): PlanUnit => ({
  unit_id,
  hex: null,
});
const byName = (units: PlanUnit[], bonus: string[] = []) =>
  Object.fromEntries(tallyTraits(index, units, bonus).map((t) => [t.trait.name, t]));

describe('tallyTraits', () => {
  test('an empty plan has no traits', () => {
    expect(tallyTraits(index, [])).toEqual([]);
  });

  test('each distinct unit counts once', () => {
    const t = byName([u('DA_Jinx19'), u('DA_Jinx19'), u('DA_Lux19')]);
    expect(t['Ionic Spark'].count).toBe(2);
    expect(t['Hitmaker'].count).toBe(1);
    // Both copies light up as contributors.
    expect(t['Hitmaker'].contributors).toEqual([0, 1]);
  });

  test('breakpoints: tier, next and the +1 hint', () => {
    const t = byName([u('DA_Jinx19'), u('DA_Lux19'), u('DA_Elise19')]);
    const ionic = t['Ionic Spark'];
    expect(ionic.count).toBe(3);
    expect(ionic.tier).toBe(1);
    expect(ionic.next).toBe(5);
    expect(ionic.toNext).toBe(2);
    expect(ionic.style).toBe(1);
  });

  test('a +1 trait adds one, even with no unit of it', () => {
    const t = byName([u('DA_Jinx19'), u('DA_Lux19')], ['DA_Prodigy19']);
    expect(t['Prodigy'].count).toBe(2);
    expect(t['Prodigy'].bonus).toBe(1);
    expect(t['Prodigy'].contributors).toEqual([1]);
    expect(t['Ionic Spark'].bonus).toBe(0);
    const alone = byName([], ['DA_Prodigy19']);
    expect(alone['Prodigy'].count).toBe(1);
    expect(alone['Prodigy'].contributors).toEqual([]);
  });

  test('two matching emblems count twice and two matching champions count once', () => {
    const t = byName([u('DA_Jinx19'), u('DA_Jinx19')], ['DA_IonicSpark19', 'DA_IonicSpark19']);
    expect(t['Ionic Spark']).toMatchObject({ count: 3, bonus: 2, tier: 1, next: 5 });
  });

  test('Collab is marked lobby-dependent and counts fixed contributions only', () => {
    const collab = index.catalog.traits.find((t) => t.id === 'DA_Collab19')!;
    const members = index.membersOf(collab.id);
    expect(members.length).toBeGreaterThan(0);
    const t = byName(members.map((m) => u(m.id)));
    expect(t['Collab'].lobby).toBe(true);
    expect(t['Collab'].count).toBe(members.length);
    expect(byName([u('DA_Jinx19')])['Collab']).toBeUndefined();
  });

  test('sorted like the game: active by tier, then one away, then the rest', () => {
    const tallies = tallyTraits(index, plan('ionic_spark').units);
    const groups = tallies.map((t) => (t.tier > 0 ? 0 : t.toNext === 1 ? 1 : 2));
    expect([...groups].sort()).toEqual(groups);
    const active = tallies.filter((t) => t.tier > 0);
    for (let i = 1; i < active.length; i++) {
      expect(active[i - 1].style).toBeGreaterThanOrEqual(active[i].style);
    }
  });

  test('unique traits are active at one', () => {
    const unique = index.catalog.traits.find((t) => t.breakpoints.length === 1);
    if (!unique) throw new Error('the catalog has no unique trait');
    const holder = index.membersOf(unique.id)[0];
    const t = byName([u(holder.id)]);
    expect(t[unique.name].tier).toBe(1);
    expect(t[unique.name].style).toBe(3);
  });
});

describe('activeTraits', () => {
  test('counts shared traits at a breakpoint, not one short of it', () => {
    // Ionic Spark reaches 3; every other trait here is below its first breakpoint.
    const units = [u('DA_Jinx19'), u('DA_Lux19'), u('DA_Elise19')];
    expect(activeTraits(tallyTraits(index, units))).toBe(1);
    expect(activeTraits(tallyTraits(index, units.slice(0, 2)))).toBe(0);
  });

  test('leaves out a unique trait, though it is active', () => {
    const unique = index.catalog.traits.find((t) => t.unique)!;
    const tallies = tallyTraits(index, [u(index.membersOf(unique.id)[0].id)]);
    expect(tallies.find((t) => t.trait.id === unique.id)!.tier).toBe(1);
    expect(activeTraits(tallies)).toBe(0);
  });
});

test('nextSteps names the breakpoint one more champion reaches', () => {
  // Ionic Spark has 2 of 3; at 3 the next is two away.
  const steps = (...ids: string[]) => nextSteps(tallyTraits(index, ids.map(u)));
  expect(steps('DA_Jinx19', 'DA_Lux19').get('DA_IonicSpark19')).toBe(3);
  expect(steps('DA_Jinx19', 'DA_Lux19', 'DA_Elise19').has('DA_IonicSpark19')).toBe(false);
});

describe('styleFor', () => {
  test('matches the game', () => {
    expect(styleFor([2, 4, 6], 0)).toBe(0);
    expect(styleFor([2, 4, 6], 1)).toBe(1);
    expect(styleFor([2, 4, 6], 2)).toBe(2);
    expect(styleFor([2, 4, 6], 3)).toBe(4);
    expect(styleFor([1], 1)).toBe(3);
    expect(styleFor([3, 5, 7, 10, 13], 4)).toBe(4);
    expect(styleFor([3, 5, 7, 10, 13], 5)).toBe(5);
  });
});
