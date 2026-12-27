// `bun test`. The catalog index's trait kinds and emblems, over the frozen Set 19 set pack.
import { describe, expect, test } from 'bun:test';
import pack from '../../crates/planner/tests/fixtures/setpack.set19.json';
import { CatalogIndex } from './catalog';
import { catalogFromSetpack, type SetPackJson } from './setpack';

const index = new CatalogIndex(catalogFromSetpack(pack as SetPackJson));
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

  test('every champion sits under an origin, or has a trait of its own', () => {
    const origins = new Set(index.shared('origin').map((t) => t.id));
    for (const u of index.units) {
      const own = u.traits.some((t) => index.trait(t)?.kind === 'unique');
      expect(own || u.traits.some((t) => origins.has(t))).toBe(true);
    }
  });

  test('a catalog without kinds offers the single trait view', () => {
    const catalog = catalogFromSetpack(pack as SetPackJson);
    const bare = new CatalogIndex({
      ...catalog,
      traits: catalog.traits.map((t) => (t.unique ? t : { ...t, kind: null })),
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
