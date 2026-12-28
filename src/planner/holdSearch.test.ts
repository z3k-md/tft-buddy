// `bun test`. Explorer's search over the set 19 catalog.
import { expect, test } from 'bun:test';
import setpack from '../../crates/planner/tests/fixtures/setpack.set19.json';
import { CatalogIndex } from './catalog';
import { HoldSearch } from './holdSearch';
import { catalogFromSetpack, type SetPackJson } from './setpack';

const index = new CatalogIndex(catalogFromSetpack(setpack as SetPackJson));
const search = new HoldSearch(index);
const names = (query: string) =>
  search.search(query).map((id) => index.item(id)?.name ?? index.unit(id)?.name);
const top = (query: string) => names(query)[0];

test('finds a thing by its name or the start of a word in it', () => {
  expect(top('infinity edge')).toBe('Infinity Edge');
  expect(top('rageblade')).toBe("Guinsoo's Rageblade");
  expect(top('sword')).toBe('B.F. Sword');
  expect(top('glove')).toBe('Sparring Gloves');
  expect(top('jinx')).toBe('Jinx');
  expect(names('zzz')).toEqual([]);
  expect(names('  ')).toEqual([]);
});

test('finds it by what players call it', () => {
  const called = {
    ie: 'Infinity Edge',
    bt: 'Bloodthirster',
    jg: 'Jeweled Gauntlet',
    gs: 'Giant Slayer',
    lw: 'Last Whisper',
    hoj: 'Hand Of Justice',
    qss: 'Quicksilver',
    tf: 'Twisted Fate',
    mf: 'Miss Fortune',
  };
  const known = new Set([...index.catalog.items, ...index.units].map((x) => x.name));
  for (const [short, name] of Object.entries(called))
    if (known.has(name)) expect([short, top(short)]).toEqual([short, name]);
});

test("a radiant goes by its item's short name, after it", () => {
  expect(top('ie')).toBe('Infinity Edge');
  expect(names('ie')).toContain('Radiant Infinity Edge');
  expect(top('radiant ie')).toBe('Radiant Infinity Edge');
  expect(top('radiant bt')).toBe('Radiant Bloodthirster');
});

test('puts the plain item before its radiant, and an emblem before a word inside a name', () => {
  expect(names('infinity edge').slice(0, 2)).toEqual(['Infinity Edge', 'Radiant Infinity Edge']);
  expect(names('slayer').slice(0, 2)).toEqual(['Slayer Emblem', 'Giant Slayer']);
});

test("finds champions by a trait, after everything it's the name of", () => {
  const found = names('pentakill');
  expect(found[0]).toBe('Pentakill Emblem');
  expect(found).toContain('Kayle');
});

test('forgives a typo when nothing fits as typed', () => {
  expect(top('kaykle')).toBe('Kayle');
  expect(top('guinsos')).toBe("Guinsoo's Rageblade");
  expect(top('infintiy')).toBe('Infinity Edge');
  expect(top('wisper')).toBe('Last Whisper');
  // Short words have to be right.
  expect(names('jnx')).toEqual([]);
});
