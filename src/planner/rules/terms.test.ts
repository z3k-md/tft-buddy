// `bun test`. What the terms searched for do to one another.
import { expect, test } from 'bun:test';
import { CatalogIndex } from '../catalog';
import { set19 } from '../mock/set19';
import { MAX_TERMS, type Term } from '../../contract';
import {
  itemTerm,
  joinTerms,
  letGo,
  mergeTerms,
  stepTo,
  termKey,
  termName,
  termText,
  pickTerm,
  unitTerm,
} from './terms';

const index = new CatalogIndex(set19);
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

test('a term is the same one however its fields are ordered', () => {
  const { kind, id, ...more } = unit('Kayle') as Extract<Term, { kind: 'unit' }>;
  expect(termKey({ ...more, id, kind })).toBe(termKey(unit('Kayle')));
  expect(termKey({ kind, id, ...more, star: 3 })).not.toBe(termKey(unit('Kayle')));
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
  expect(pickTerm(index, [three], three)).toEqual([]);
  expect(names(pickTerm(index, [three], trait(5, 'Pentakill')))).toEqual(['5 Pentakill']);
});

test('an item clicked takes the place of the components', () => {
  const held = [unit('Kayle'), item('B.F. Sword'), item('Sparring Gloves')];
  expect(held[1].kind).toBe('component');
  expect(names(pickTerm(index, held, item('Infinity Edge')))).toEqual(['Kayle', 'Infinity Edge']);
});

test('an item goes on the last champion, and the first champion takes the items before it', () => {
  const [kayle, jinx] = [unit('Kayle'), unit('Jinx')];
  const [ie, bow] = [item('Infinity Edge'), item('Recurve Bow')];
  const emblem = itemTerm(index, index.emblems[0].item.id);
  const holders = (terms: Term[]) => terms.map((t) => (t.kind === 'item' ? t.on : t.kind));
  expect(holders(joinTerms(index, [kayle, jinx], [ie]))).toEqual(['unit', 'unit', jinx.id]);
  expect(holders(joinTerms(index, [ie], [kayle, jinx]))).toEqual([kayle.id, 'unit', 'unit']);
  expect(holders(joinTerms(index, [kayle], [emblem, bow]))).toEqual(['unit', null, 'component']);
  // Put on anyone, it stays so.
  expect(holders(joinTerms(index, [kayle, ie], [jinx]))).toEqual(['unit', null, 'unit']);
  expect(holders(letGo([{ ...ie, on: kayle.id } as Term, jinx]))).toEqual([null, 'unit']);
});

test('a search says a star that isn’t the usual one', () => {
  const kayle = unit('Kayle');
  const text = (more: object) => termText(index, { ...kayle, ...more } as Term);
  expect([text({}), text({ star: 3 }), text({ exact: true }), text({ star: 1 })]).toEqual([
    'Kayle',
    '3★ Kayle',
    '2★ Kayle',
    '1★+ Kayle',
  ]);
});

test('a count is the breakpoint it reaches, or the first', () => {
  expect([1, 3, 4, 6, 40].map((n) => stepTo(index, traitId('Pentakill'), n))).toEqual([
    3, 3, 3, 5, 7,
  ]);
});
