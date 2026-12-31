// `bun test`. Explorer's filters as cards, over the frozen Set 19 set pack.
import { describe, expect, test } from 'bun:test';
import setpack from '../../../crates/planner/tests/fixtures/setpack.set19.json';
import { CatalogIndex } from '../catalog';
import type { Table, Term } from '../contract/statsTypes';
import { catalogFromSetpack, type SetPackJson } from '../mock/setpack';
import {
  anyStar,
  brackets,
  dropCard,
  givenTo,
  itemsFor,
  joinCard,
  MAX_FILTERS,
  moveCard,
  room,
  toFilters,
  twoStars,
  wants,
  withItem,
  withTerm,
  type Card,
} from './cards';
import { saying } from './testing';

const index = new CatalogIndex(catalogFromSetpack(setpack as SetPackJson));
const said = saying(index);
const unitId = (name: string) => index.units.find((u) => u.name === name)!.id;
const itemId = (name: string) => index.catalog.items.find((i) => i.name === name)!.id;
const [KAYLE, SMEECH, YORICK] = ['Kayle', 'Smeech', 'Yorick'].map(unitId);
const [BLADE, EDGE] = ["Guinsoo's Rageblade", 'Infinity Edge'].map(itemId);
const [K, S, Y] = [KAYLE, SMEECH, YORICK].map((id) => wants(twoStars(id)));
const kayle3: Term = { kind: 'unit', id: KAYLE, star: 3, exact: true };
const item = (id: string, on: string | null = null): Term => ({ kind: 'item', id, on });
const put = (...of: Parameters<typeof withTerm>) => withTerm(...of) ?? [];

describe('adding', () => {
  test('a champion has one card, whose star changes and which turns to "not" and back', () => {
    let all = put([K], kayle3);
    expect(said(all)).toEqual(['Kayle 3']);
    all = put(all, anyStar(KAYLE), true);
    expect(said(all)).toEqual(['not Kayle']);
    expect(said(put(all, K.term))).toEqual(['Kayle 2']);
  });

  test('a trait changes its breakpoint, and an item on anyone twice is two of it', () => {
    const { id, breakpoints } = index.traits.find((t) => t.breakpoints.length > 1)!;
    const at = (n: number): Term => ({ kind: 'trait', id, count: breakpoints[n] });
    expect(put(put([], at(0)), at(1))).toEqual([wants(at(1))]);
    // Being at one and not at another can both be asked.
    expect(put(put([], at(0), true), at(1))).toHaveLength(2);
    expect(put([wants(item(BLADE))], item(BLADE))).toHaveLength(2);
    expect(put(put([], item(BLADE), true), item(BLADE), true)).toHaveLength(1);
  });

  test('an item on a champion goes on their card', () => {
    let all = put([K, S], item(BLADE, KAYLE));
    all = put(all, item(EDGE, KAYLE), true);
    expect(said(all)).toEqual(["Kayle 2 +Guinsoo's Rageblade -Infinity Edge", 'Smeech 2']);
    // Another star is still of the same Kayle.
    expect(said(put(all, kayle3))[0]).toBe("Kayle 3 +Guinsoo's Rageblade -Infinity Edge");
    // With no card of theirs it's on them at any star, and says nothing of who hasn't it.
    expect(said(put([S], item(BLADE, KAYLE)))).toEqual(['Smeech 2', "Kayle +Guinsoo's Rageblade"]);
    expect(withTerm([S], item(BLADE, KAYLE), true)).toBeNull();
    // One in an "or" isn't on every board, so it's not theirs to go on.
    expect(put(joinCard([S, K], 1), item(BLADE, KAYLE))).toHaveLength(3);
  });

  test('items on anyone go to one champion, who has to have room for them', () => {
    const blade = wants(item(BLADE));
    expect(said(givenTo([blade, S], KAYLE)!)).toEqual(['Smeech 2', "Kayle +Guinsoo's Rageblade"]);
    expect(said(givenTo([K, blade, wants(item(EDGE))], KAYLE)!)).toEqual([
      "Kayle 2 +Guinsoo's Rageblade +Infinity Edge",
    ]);
    const full = wants(
      K.term,
      [BLADE, EDGE, EDGE].map((id) => ({ id, without: false }))
    );
    expect(givenTo([full, blade], KAYLE)).toBeNull();
  });

  test('there are only so many', () => {
    const many = index.units.slice(0, MAX_FILTERS).map((u) => wants(twoStars(u.id)));
    expect(withTerm(many, twoStars(index.units[MAX_FILTERS].id))).toBeNull();
    // Changing one of them needs no room.
    expect(withTerm(many, { ...many[0].term, star: 3 } as Term)).toHaveLength(MAX_FILTERS);
  });
});

describe('items', () => {
  const held = (id: string, without = false) => ({ id, without });

  test('one is held, not held or neither, and three at most are held', () => {
    const two = withItem([held(BLADE)], BLADE)!;
    expect(two).toEqual([held(BLADE), held(BLADE)]);
    // Not one of it, whichever is clicked, and back again to one.
    expect(withItem(two, BLADE, true)).toEqual([held(BLADE, true)]);
    expect(withItem([held(BLADE, true), held(EDGE)], BLADE)).toEqual([held(BLADE), held(EDGE)]);
    const three = [...two, held(EDGE)];
    expect(withItem(three, BLADE)).toBeNull();
    expect(withItem(three, itemId('Deathblade'), true)).toHaveLength(4);
  });

  test('there is a box for each that can be added, three at the least', () => {
    expect(room([])).toBe(3);
    expect(room([held(BLADE), held(EDGE, true)])).toBe(1);
    expect(room([held(BLADE, true), held(BLADE, true), held(EDGE, true)])).toBe(1);
    expect(room([held(BLADE), held(BLADE), held(EDGE)])).toBe(0);
  });

  test('those to pick from are by kind, what the champion holds most first', () => {
    const rows = [EDGE, BLADE].map((id, i) => ({ id, boards: 10 + i }));
    const table = { held: [{ unit_id: KAYLE, rows }], items: [] } as unknown as Table;
    const [crafted] = itemsFor(index, table, KAYLE);
    expect([crafted.kind, ...crafted.ids.slice(0, 2)]).toEqual(['completed', BLADE, EDGE]);
    expect(itemsFor(index, null, KAYLE)[0].ids).toHaveLength(crafted.ids.length);
  });
});

describe('what Rust is asked', () => {
  const part = (term: Term, without = false) => ({ ...term, without });

  test('a run of "or" is one choice among the rest', () => {
    const all = joinCard([K, S, { ...Y, without: true }], 2);
    expect(said(all)).toEqual(['Kayle 2', 'Smeech 2', 'or not Yorick']);
    expect(brackets(all)).toEqual([[0], [1, 2]]);
    expect(toFilters(all)).toEqual([
      { any: [{ all: [part(K.term)] }] },
      { any: [{ all: [part(S.term)] }, { all: [part(anyStar(YORICK), true)] }] },
    ]);
    expect(joinCard(joinCard(all, 1), 1)).toEqual(all);
    // Nothing is before the first.
    expect(joinCard(all, 0)).toEqual(all);
  });

  test('a champion comes with their items, and none of it when left out', () => {
    const items = [
      { id: BLADE, without: false },
      { id: EDGE, without: true },
    ];
    const asked = (card: Card) => toFilters([card])[0].any[0].all;
    const both = [part(item(BLADE, KAYLE)), part(item(EDGE, KAYLE), true)];
    expect(asked({ ...K, items })).toEqual([part(K.term), ...both]);
    // Whoever holds one is there.
    expect(asked({ ...wants(anyStar(KAYLE)), items })).toEqual(both);
    expect(asked({ ...K, items, without: true })).toEqual([part(anyStar(KAYLE), true)]);
  });
});

describe('the chain', () => {
  test('without one of them, an "or" still joins only what it did', () => {
    const [andOr, orAnd] = [2, 1].map((at) => joinCard([K, S, Y], at));
    expect(said(dropCard(andOr, 1))).toEqual(['Kayle 2', 'Yorick 2']);
    expect(said(dropCard(orAnd, 1))).toEqual(['Kayle 2', 'Yorick 2']);
    expect(said(dropCard(orAnd, 0))).toEqual(['Smeech 2', 'Yorick 2']);
    const either = joinCard(andOr, 1);
    expect(said(dropCard(either, 1))).toEqual(['Kayle 2', 'or Yorick 2']);
    expect(said(dropCard(either, 0))).toEqual(['Smeech 2', 'or Yorick 2']);
    expect(dropCard([K], 0)).toEqual([]);
  });

  test('one moved between two that an "or" joins is a choice too', () => {
    const all = joinCard([K, S, Y], 1);
    expect(said(moveCard(all, 2, 1))).toEqual(['Kayle 2', 'or Yorick 2', 'or Smeech 2']);
    expect(said(moveCard(all, 2, 0))).toEqual(['Yorick 2', 'Kayle 2', 'or Smeech 2']);
    expect(said(moveCard(all, 0, 2))).toEqual(['Smeech 2', 'Yorick 2', 'Kayle 2']);
    expect(moveCard(all, 1, 1)).toEqual(all);
  });
});
