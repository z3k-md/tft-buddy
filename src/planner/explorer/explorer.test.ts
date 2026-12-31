// `bun test`. Explorer over the frozen Set 19 set pack: its filters, what they ask the ranked
// boards, and the rows of the answer.
import { describe, expect, test } from 'bun:test';
import { shallowRef } from 'vue';
import setpack from '../../../crates/planner/tests/fixtures/setpack.set19.json';
import stats from '../../../crates/link/tests/fixtures/stats.json';
import { mountSetup, settled } from '../../testing';
import { CatalogIndex } from '../catalog';
import { anyStar, twoStars, wants, type Card } from './cards';
import { fewestFor, rowsOf, sortRows, useExplorer, type TableView } from './explorer';
import { saying } from './testing';
import { catalogFromSetpack, type SetPackJson } from '../mock/setpack';
import {
  MAX_FILTERS,
  type Filter,
  type OverviewPack,
  type Table,
  type TableRow,
  type Term,
} from '../../contract';
import { TermSearch } from '../finder/termSearch';

const index = new CatalogIndex(catalogFromSetpack(setpack as SetPackJson));
const unitId = (name: string) => index.units.find((u) => u.name === name)!.id;
const itemId = (name: string) => index.catalog.items.find((i) => i.name === name)!.id;
const [KAYLE, SMEECH, YORICK] = ['Kayle', 'Smeech', 'Yorick'].map(unitId);
const RAGEBLADE = itemId("Guinsoo's Rageblade");
const pack = { ...stats, items: [], explorer_boards: 'boards' } as unknown as OverviewPack;

const row = (id: string, boards: number, adjusted: number, more: Partial<TableRow> = {}) => ({
  ...{ id, at: null, holder: null, boards, average: adjusted, adjusted, top4: 0.5, win: 0.1 },
  ...more,
});
const table: Table = {
  overall: 4.5,
  total: { boards: 1000, average: 4.4, adjusted: 4.3, top4: 0.5, win: 0.1 },
  levels: [0, 0, 0, 0].map(() => ({ average: null, boards: 0 })),
  stars: [
    row(KAYLE, 300, 4.5, { at: 1 }),
    row(KAYLE, 1000, 4.3, { at: 2 }),
    row(KAYLE, 300, 3.5, { at: 3 }),
    row(SMEECH, 300, 4.1, { at: 2 }),
    row(YORICK, 9, 2, { at: 2 }),
    row('gone', 500, 1, { at: 2 }),
  ],
  items: [row(RAGEBLADE, 600, 4.2, { holder: KAYLE }), row(itemId('Recurve Bow'), 600, 4)],
  held: [{ unit_id: KAYLE, rows: [row(RAGEBLADE, 500, 4.25)] }],
  holders: [
    { unit_id: KAYLE, boards: 400, share: 0.1, with: 4, without: 4.05 },
    { unit_id: SMEECH, boards: 200, share: 0.2, with: 4.6, without: 4.9 },
  ],
  traits: [],
  comps: [row(pack.comps[0].key, 700, 4.2), row('unknown', 700, 4), row('', 100, 5.4)],
};
const view: TableView = { tab: 'champions', split: false, on: null, kind: 'all' };
const kayle = twoStars(KAYLE);

const said = saying(index);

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
    expect([one.term, one.out]).toEqual([{ ...kayle, star: 1 } as Term, null]);
    expect(three.term).toEqual({ ...kayle, star: 3 } as Term);
    // Listed without them, they're left out whole.
    const [smeech] = rowsOf(index, pack, [wants(kayle)], table, view);
    expect([smeech.term, smeech.out]).toEqual([twoStars(SMEECH), anyStar(SMEECH)]);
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

function setup() {
  const asked: Filter[][] = [];
  const explorer = mountSetup(() =>
    useExplorer({
      index: shallowRef(index),
      pack: shallowRef(pack),
      search: shallowRef(new TermSearch(index)),
      bridge: {
        table: async (filters) => {
          asked.push(filters);
          return table;
        },
      },
    })
  ).result;
  const type = (text: string) => {
    explorer.text.value = text;
    explorer.take();
  };
  return { explorer, asked, type, filters: () => said(explorer.cards.value) };
}

describe('useExplorer', () => {
  test('it asks nothing until it is open', async () => {
    const { explorer, asked } = setup();
    await settled();
    expect(asked).toHaveLength(0);
    explorer.enter([], null);
    await settled();
    expect(asked).toEqual([[]]);
    // Yorick is on too few games for any choice.
    expect(explorer.rows.value.map((r) => r.name)).toEqual(['Smeech', 'Kayle']);
    expect(explorer.hidden.value).toBe(0);
    explorer.fewest.value = 1000;
    expect(explorer.rows.value.map((r) => r.name)).toEqual(['Kayle']);
    expect(explorer.hidden.value).toBe(1);
  });

  test('what is typed becomes filters, a champion at two stars unless another is typed', () => {
    const { explorer, type, filters } = setup();
    type('kayle guinsoo');
    expect(filters()).toEqual(["Kayle 2 +Guinsoo's Rageblade"]);
    type('kayle 1');
    expect(filters()).toEqual(["Kayle 1 +Guinsoo's Rageblade"]);
    // Naming them again without a star leaves the one they're at.
    type('kayle infinity edge');
    expect(filters()).toEqual(["Kayle 1 +Guinsoo's Rageblade +Infinity Edge"]);
    // An item alone is on anyone.
    type('guinsoo');
    expect(filters()[1]).toBe("Guinsoo's Rageblade");
    explorer.erase();
    explorer.erase();
    expect(filters()).toEqual(["Kayle 1 +Guinsoo's Rageblade"]);
  });

  test('a "not" and back keeps what a champion was wanted with', () => {
    const { explorer, type, filters } = setup();
    type('kayle guinsoo');
    explorer.flip(0);
    expect(filters()).toEqual(['not Kayle']);
    explorer.flip(0);
    expect(filters()).toEqual(["Kayle 2 +Guinsoo's Rageblade"]);
    explorer.hold(0, RAGEBLADE, true);
    expect(filters()).toEqual(["Kayle 2 -Guinsoo's Rageblade"]);
    explorer.clearItem(0, 0);
    expect(filters()).toEqual(['Kayle 2']);
    explorer.hold(0, RAGEBLADE);
    explorer.flip(0);
    // What it hides isn't there to take off: the whole card goes.
    explorer.erase();
    expect(filters()).toEqual([]);
  });

  test('a fourth item is not added, and the box says why', () => {
    const { explorer, type, filters } = setup();
    for (let n = 0; n < 3; n++) type('kayle guinsoo');
    const before = filters();
    type('kayle guinsoo');
    expect([explorer.full.value, filters()]).toEqual(['3 items at most', before]);
  });

  test('a number beside a trait says nothing of the champion before it', () => {
    const { type, filters } = setup();
    type('kayle 5 pentakill');
    expect(filters()).toEqual(['Kayle 2', '5 Pentakill']);
    type('smeech 2 pentakill');
    expect(filters()[0]).toBe('Kayle 2');
  });

  test('comps go by their average, and keep a sort of their own', () => {
    const { explorer } = setup();
    explorer.sortBy('boards');
    explorer.tab.value = 'comps';
    expect(explorer.sort.value).toEqual({ by: 'average', up: true });
    explorer.sortBy('average');
    explorer.tab.value = 'items';
    expect(explorer.sort.value).toEqual({ by: 'boards', up: false });
    explorer.tab.value = 'comps';
    expect(explorer.sort.value).toEqual({ by: 'average', up: false });
  });

  test('Collab is no filter: the boards say nothing of whose it was', () => {
    const { explorer } = setup();
    explorer.text.value = 'collab';
    expect(explorer.hits.value.filter((h) => h.term.kind === 'trait')).toEqual([]);
    explorer.text.value = '3 collab kayle';
    expect(explorer.hits.value).toEqual([]);
    const collab = index.traits.find((t) => t.lobby_dependent)!;
    explorer.enter([kayle, { kind: 'trait', id: collab.id, count: 3 }], null);
    expect(said(explorer.cards.value)).toEqual(['Kayle 2']);
  });

  test('a search for a level alone comes along, and components as what they make', () => {
    const { explorer, filters } = setup();
    explorer.enter([], { from: 8, to: 8 });
    expect([filters(), explorer.levels.value]).toEqual([[], { from: 8, to: 8 }]);
    const part = (name: string): Term => ({ kind: 'component', id: itemId(name) });
    explorer.enter([part('B.F. Sword'), part('Sparring Gloves')], null);
    expect(filters()).toEqual(['Infinity Edge']);
    explorer.enter([part('B.F. Sword'), kayle, part('B.F. Sword')], null);
    expect(filters()).toEqual(['Kayle 2', 'Deathblade']);
    // They are of the one asked for by name, not of another.
    const edge: Term = { kind: 'item', id: itemId('Infinity Edge'), on: null };
    explorer.enter([edge, part('B.F. Sword'), part('Sparring Gloves')], null);
    expect(filters()).toEqual(['Infinity Edge']);
    explorer.enter([part('B.F. Sword')], null);
    expect(filters()).toEqual(['B.F. Sword']);
  });

  test('what there is no room for is not added, not even in part', () => {
    const { explorer, type, filters } = setup();
    const others = index.units.filter((u) => u.id !== KAYLE && u.id !== SMEECH).map((u) => u.id);
    explorer.addUnits(others.slice(0, MAX_FILTERS - 1));
    const before = filters();
    expect(before).toHaveLength(MAX_FILTERS - 1);
    type('kayle smeech');
    expect([explorer.full.value, filters()]).toEqual(['16 filters at most', before]);
    explorer.addUnits([KAYLE, SMEECH]);
    expect([filters(), explorer.withUnits([KAYLE, SMEECH])]).toEqual([before, null]);
    type('kayle');
    expect(filters()).toHaveLength(MAX_FILTERS);
    const smeech = twoStars(SMEECH);
    expect([explorer.fits(smeech), explorer.fits(smeech, true)]).toEqual([false, false]);
  });

  test('one of two in an "or" is still to be asked for by itself', () => {
    const { explorer, filters } = setup();
    explorer.addUnits([KAYLE, SMEECH]);
    explorer.join(1);
    explorer.addUnits([KAYLE, SMEECH]);
    expect(filters()).toEqual(['Kayle 2', 'or Smeech 2', 'Kayle 2', 'Smeech 2']);
  });

  test('other boards take the table down until they have answered', async () => {
    const shown = shallowRef<OverviewPack | null>(pack);
    let answer = () => {};
    const { result: explorer } = mountSetup(() =>
      useExplorer({
        index: shallowRef(index),
        pack: shown,
        search: shallowRef(new TermSearch(index)),
        bridge: { table: () => new Promise((done) => (answer = () => done(table))) },
      })
    );
    explorer.enter([], null);
    await settled();
    answer();
    await settled();
    expect(explorer.table.value).not.toBeNull();
    shown.value = { ...pack, explorer_boards: 'others' };
    await settled();
    expect(explorer.table.value).toBeNull();
    answer();
    await settled();
    expect(explorer.table.value).not.toBeNull();
    shown.value = { ...pack, explorer_boards: null };
    expect(explorer.table.value).toBeNull();
  });

  test('what is typed goes on the end with an "and", whatever joins the rest', async () => {
    const { explorer, asked, type, filters } = setup();
    explorer.enter([], null);
    type('smeech yorick');
    explorer.join(1);
    type('kayle');
    expect(filters()).toEqual(['Smeech 2', 'or Yorick 2', 'Kayle 2']);
    await settled();
    expect(asked.at(-1)!.map((f) => f.any.length)).toEqual([2, 1]);
    explorer.carry(2, 1);
    expect(filters()).toEqual(['Smeech 2', 'or Kayle 2', 'or Yorick 2']);
    explorer.text.value = 'a';
    expect([explorer.back(), explorer.back()]).toEqual([true, false]);
  });

  test('a search comes along once, and the board one champion at a time', () => {
    const { explorer, filters } = setup();
    // A search asks for any star until one is clicked.
    explorer.enter([anyStar(KAYLE)], null);
    explorer.toggleUnit(SMEECH);
    expect(filters()).toEqual(['Kayle 2', 'Smeech 2']);
    // The same search again leaves what was made of it.
    explorer.enter([anyStar(KAYLE)], null);
    expect(filters()).toHaveLength(2);
    explorer.addUnits([KAYLE, YORICK]);
    explorer.toggleUnit(KAYLE);
    expect(filters()).toEqual(['Smeech 2', 'Yorick 2']);
    explorer.enter([twoStars(YORICK)], { from: 9, to: 9 });
    expect(filters()).toEqual(['Yorick 2']);
    explorer.clear();
    expect([filters(), explorer.levels.value]).toEqual([[], null]);
  });

  test('an item looked up replaces what was there, and goes on whoever is picked', async () => {
    const { explorer, filters } = setup();
    explorer.enter([kayle], null);
    explorer.tab.value = 'traits';
    explorer.sortBy('boards');
    explorer.seekHolders([{ kind: 'item', id: RAGEBLADE, on: null }], null);
    await settled();
    expect(filters()).toEqual(["Guinsoo's Rageblade"]);
    expect(explorer.tab.value as string).toBe('champions');
    // Sorted by what it adds, whatever the other lists are.
    expect([explorer.holding.value, explorer.sort.value.by]).toEqual([true, 'delta']);
    expect(explorer.rows.value.map((r) => r.name)).toEqual(['Smeech', 'Kayle']);
    explorer.giveTo(SMEECH);
    await settled();
    expect([filters(), explorer.holding.value]).toEqual([["Smeech +Guinsoo's Rageblade"], false]);
    // The search is still there to go back to.
    explorer.enter([kayle], null);
    expect(filters()).toEqual(['Kayle 2']);
  });

  test('items are listed on the first champion wanted, until another is picked', async () => {
    const { explorer } = setup();
    explorer.enter([kayle], null);
    await settled();
    expect(explorer.on.value).toBe(KAYLE);
    explorer.on.value = null;
    explorer.toggleUnit(SMEECH);
    await settled();
    expect(explorer.on.value).toBeNull();
  });
});
