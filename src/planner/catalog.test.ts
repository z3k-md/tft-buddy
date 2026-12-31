// `bun test`. The catalog index's trait kinds and emblems, over the frozen Set 19 set pack.
import { describe, expect, test } from 'bun:test';
import { CatalogIndex } from './catalog';
import { set19 } from './mock/set19';

const index = new CatalogIndex(set19);
const names = (ts: { name: string }[]) => ts.map((t) => t.name);

describe('trait kinds', () => {
  test('Set 19 tells every trait apart, so the browser splits origins from classes', () => {
    expect(index.hasKinds).toBe(true);
    expect(names(index.shared('origin'))).toContain('K/DA');
    expect(names(index.shared('origin'))).not.toContain('Bodyguard');
    expect(names(index.shared('class'))).toContain('Slayer');
    // Unit-own traits are in neither: they'd be a section per unit.
    expect(names(index.shared(null))).not.toContain('Freestyle');
  });

  test('a catalog without kinds offers the single trait view', () => {
    const catalog = set19;
    const bare = new CatalogIndex({
      ...catalog,
      traits: catalog.traits.map((t) => (t.kind === 'unique' ? t : { ...t, kind: null })),
    });
    expect(bare.hasKinds).toBe(false);
    expect(bare.shared(null).length).toBe(index.shared(null).length);
  });
});

describe('emblems', () => {
  test('each emblem comes with its trait, by trait name', () => {
    expect(index.emblems.length).toBe(index.emblemTraits.length);
    expect(index.emblems.every((e) => e.item.grants_trait === e.trait.id)).toBe(true);
    const order = index.emblems.map((e) => e.trait.name);
    expect(order).toEqual([...order].sort((a, b) => a.localeCompare(b)));
  });
});

test('anything goes by its name, and an emblem by its trait where there is little room', () => {
  const [unit] = index.units;
  const [{ item, trait }] = index.emblems;
  expect([unit.id, item.id, 'gone'].map((id) => index.nameOf(id))).toEqual([
    unit.name,
    item.name,
    'gone',
  ]);
  expect([unit.id, item.id, 'gone'].map((id) => index.shortNameOf(id))).toEqual([
    unit.name,
    trait.name,
    'gone',
  ]);
});

test("a trait's style is the game's own, or else what its breakpoints tell", () => {
  const steps: Record<string, number[]> = { own: [1], three: [2, 4, 6], five: [3, 5, 7, 10, 13] };
  const traits = Object.entries(steps).map(([id, breakpoints]) => ({
    ...set19.traits[0],
    id,
    breakpoints,
  }));
  const styled = new CatalogIndex({ ...set19, traits }, undefined, (id, count) =>
    id === 'three' && count === 4 ? 5 : null
  );
  const styles = (id: string, ...counts: number[]) => counts.map((n) => styled.styleOf(id, n));
  expect(styles('own', 0, 1)).toEqual([0, 3]);
  expect(styles('three', 1, 2, 3, 4, 6)).toEqual([0, 1, 1, 5, 4]);
  expect(styles('five', 3, 5, 7, 10, 13, 20)).toEqual([1, 2, 2, 4, 5, 5]);
});
