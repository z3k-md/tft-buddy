// `bun test`. The rows Explorer makes of an answer, over the frozen Set 19 set pack.
import { describe, expect, test } from 'bun:test';
import { anyStar, twoStars, wants, type Card } from './cards';
import { fewestFor, rowsOf, sortRows, type TableView } from './rows';
import { index, KAYLE, pack, PENTAKILL, RAGEBLADE, SMEECH, table } from './testing';

const view: TableView = { tab: 'champions', split: false, on: null, kind: 'all' };
const kayle = twoStars(KAYLE);

describe('rows', () => {
  const names = (cards: Card[], v: Partial<TableView> = {}) =>
    rowsOf(index, pack, cards, table, { ...view, ...v }).map((r) => r.name);

  test('every champion is listed but the ones a filter gives every game', () => {
    expect(names([])).toEqual(['Kayle', 'Smeech', 'Yorick']);
    expect(names([wants(kayle)])).toEqual(['Smeech', 'Yorick']);
    // Either of two isn't on every board, nor is one left out.
    expect(names([wants(kayle), { ...wants(twoStars(SMEECH)), or: true }])).toHaveLength(3);
    // Its stars still tell its games apart.
    const [one, , three] = rowsOf(index, pack, [wants(kayle)], table, { ...view, split: true });
    expect(one).toMatchObject({ term: { ...kayle, star: 1 }, out: null });
    expect(three).toMatchObject({ term: { ...kayle, star: 3 } });
    // Listed without them, they're left out whole.
    const [smeech] = rowsOf(index, pack, [wants(kayle)], table, view);
    expect(smeech).toMatchObject({ term: twoStars(SMEECH), out: anyStar(SMEECH) });
  });

  test('with an item on anyone, the champions are who holds it, by what it adds', () => {
    const blade = wants({ kind: 'item', id: RAGEBLADE, on: null });
    const rows = sortRows(rowsOf(index, pack, [blade], table, view), { by: 'delta', up: true });
    expect(rows.map((r) => [r.name, r.delta])).toEqual([
      ['Smeech', -0.3],
      ['Kayle', -0.05],
    ]);
    // On somebody, left out or one of two, it isn't about that.
    const on = wants({ kind: 'item', id: RAGEBLADE, on: KAYLE });
    for (const cards of [[on], [{ ...blade, without: true }], [blade, { ...on, or: true }]])
      expect(names(cards)).toEqual(['Kayle', 'Smeech', 'Yorick']);
  });

  test('items are anyone’s, or those on one champion', () => {
    expect(names([], { tab: 'items' })).toEqual(["Guinsoo's Rageblade"]);
    expect(names([], { tab: 'items', kind: 'radiant' })).toEqual([]);
    const [on] = rowsOf(index, pack, [wants(kayle)], table, { ...view, tab: 'items', on: KAYLE });
    expect(on).toMatchObject({ boards: 500, term: { on: KAYLE } });
    const held = wants(kayle, [{ id: RAGEBLADE, without: false }]);
    expect(names([held], { tab: 'items', on: KAYLE })).toEqual([]);
    expect(names([held], { tab: 'items' })).toHaveLength(1);
    // Not held, or not known to be, it can be asked for.
    const not = wants(kayle, [{ id: RAGEBLADE, without: true }]);
    expect(names([not], { tab: 'items', on: KAYLE })).toHaveLength(1);
  });

  test('a trait is listed at each breakpoint, unless a filter says which it is at', () => {
    const tab = 'traits';
    expect(names([], { tab })).toEqual(['3 Pentakill', '5 Pentakill']);
    const [three] = rowsOf(index, pack, [], table, { ...view, tab });
    const term = { kind: 'trait', id: PENTAKILL, count: 3 } as const;
    expect(three).toMatchObject({ term, out: term });
    expect(names([wants(term)], { tab })).toEqual([]);
    expect(names([{ ...wants(term), without: true }], { tab })).toHaveLength(2);
  });

  test('a delta is the adjusted average against that of all the games', () => {
    const [, smeech] = rowsOf(index, pack, [], table, view);
    expect(smeech).toMatchObject({ play: 0.3, delta: -0.2 });
  });

  test('the boards of no comp are a row, with nothing to open', () => {
    expect(names([], { tab: 'comps' })).toEqual([pack.comps[0].name, 'Other']);
  });

  test('they sort either way, with what has no number last', () => {
    const rows = rowsOf(index, pack, [], table, view);
    rows[0] = { ...rows[0], delta: null };
    const by = (up: boolean) => sortRows(rows, { by: 'delta', up }).map((r) => r.name);
    expect(by(true)).toEqual(['Yorick', 'Smeech', 'Kayle']);
    expect(by(false)).toEqual(['Smeech', 'Yorick', 'Kayle']);
    const named = sortRows(rows, { by: 'name', up: false }).map((r) => r.name);
    expect(named).toEqual(['Yorick', 'Smeech', 'Kayle']);
  });

  test('more games ask for more of them behind each row', () => {
    expect([0, 1000, 7000, 46_000, 480_000].map(fewestFor)).toEqual([10, 10, 30, 100, 100]);
  });
});
