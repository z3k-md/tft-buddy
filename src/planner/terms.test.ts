// `bun test`. What the terms in Explorer's bar do to one another, and what a comp makes on a board.
import { expect, test } from 'bun:test';
import setpack from '../../crates/planner/tests/fixtures/setpack.set19.json';
import { CatalogIndex } from './catalog';
import { catalogFromSetpack, type SetPackJson } from './setpack';
import type { CompRow, Term } from './statsTypes';
import {
  activeTraits,
  boardOf,
  itemTerm,
  less,
  MAX_TERMS,
  mergeTerms,
  stepTo,
  termName,
  toggleTerm,
  unitTerm,
} from './terms';

const index = new CatalogIndex(catalogFromSetpack(setpack as SetPackJson));
const item = (name: string) =>
  itemTerm(index, index.catalog.items.find((i) => i.name === name)!.id);
const unit = (name: string) => unitTerm(index, index.units.find((u) => u.name === name)!.id);
const traitId = (name: string) => index.traits.find((t) => t.name === name)!.id;
const trait = (count: number, name: string): Term => ({ kind: 'trait', id: traitId(name), count });
const names = (terms: Term[]) => terms.map((t) => termName(index, t));

test('a champion starts at the star it is played at', () => {
  expect(unit('Kayle')).toMatchObject({ star: 2 });
  const legendary = index.units.find((u) => u.cost === 5)!;
  expect(unitTerm(index, legendary.id)).toMatchObject({ star: 1 });
});

test('a champion or trait is there once; items can be there twice, six terms in all', () => {
  const kayle = unit('Kayle');
  const at3 = { ...kayle, star: 3 } as Term;
  expect(mergeTerms([kayle, trait(3, 'Pentakill')], [at3, trait(5, 'Pentakill')])).toEqual([
    at3,
    trait(5, 'Pentakill'),
  ]);
  const ie = item('Infinity Edge');
  expect(mergeTerms([ie], [ie])).toHaveLength(2);
  expect(mergeTerms([kayle], Array(MAX_TERMS).fill(ie))).toEqual(Array(MAX_TERMS).fill(ie));
});

test('a click on a trait’s own breakpoint takes it off, on another moves it there', () => {
  const three = trait(3, 'Pentakill');
  expect(toggleTerm([three], three)).toEqual([]);
  expect(names(toggleTerm([three], trait(5, 'Pentakill')))).toEqual(['5 Pentakill']);
});

test('an item clicked takes the place of the components', () => {
  const held = [unit('Kayle'), item('B.F. Sword'), item('Sparring Gloves')];
  expect(held[1].kind).toBe('component');
  expect(names(toggleTerm(held, item('Infinity Edge')))).toEqual(['Kayle', 'Infinity Edge']);
});

test('a count is the breakpoint it reaches, or the first', () => {
  expect([1, 3, 4, 6, 40].map((n) => stepTo(index, traitId('Pentakill'), n))).toEqual([
    3, 3, 3, 5, 7,
  ]);
});

test('a delta is what the two averages shown differ by', () => {
  expect(less(4.19, 4.25)).toBe(-0.06);
  expect(less(null, 4.25)).toBeNull();
});

test('a comp copies to the planner with its emblems, and shows the depths it was found by', () => {
  const emblem = index.emblems.find((e) => e.trait.name === 'Slayer')!;
  const id = (name: string) => unit(name).id;
  const row: CompRow = {
    key: 'k',
    name: 'Comp',
    average: 4,
    boards: 100,
    level: 8,
    reroll: null,
    depth: { trait_id: traitId('Pentakill'), count: 5 },
    carriers: [{ unit_id: id('Kayle'), item_ids: [emblem.item.id] }],
    unit_ids: [id('Olaf'), id('Yorick')],
  };
  expect(boardOf(index, row)).toEqual({
    unit_ids: [id('Kayle'), id('Olaf'), id('Yorick')],
    bonus_traits: [emblem.trait.id],
  });
  const on = activeTraits(index, row, [trait(2, 'Slayer')], () => null);
  const counts = Object.fromEntries(on.map((t) => [t.name, t.count]));
  expect(counts).toMatchObject({ Pentakill: 5, Slayer: 2 });
});
