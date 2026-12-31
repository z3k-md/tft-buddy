// `bun test`. Explorer over the frozen Set 19 set pack: its filters, what they ask the ranked
// boards, and the rows of the answer.
import { describe, expect, test } from 'bun:test';
import { shallowRef } from 'vue';
import setpack from '../../../crates/planner/tests/fixtures/setpack.set19.json';
import stats from '../../../crates/link/tests/fixtures/stats.json';
import { mountSetup, settled } from '../../testing';
import { CatalogIndex } from '../catalog';
import {
  dropTerm,
  fewestFor,
  MAX_FILTERS,
  orTerm,
  rowsOf,
  sortRows,
  twoStars,
  useExplorer,
  withFilter,
  type TableView,
} from './explorer';
import { catalogFromSetpack, type SetPackJson } from '../mock/setpack';
import type { Filter, OverviewPack, Table, TableRow, Term } from '../contract/statsTypes';
import { termName } from '../terms';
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
  units: [row(KAYLE, 1000, 4.3), row(SMEECH, 300, 4.1), row(YORICK, 9, 2), row('gone', 500, 1)],
  stars: [1, 2, 3].map((at) => row(KAYLE, 300, 5 - at / 2, { at })),
  items: [row(RAGEBLADE, 600, 4.2, { holder: KAYLE }), row(itemId('Recurve Bow'), 600, 4)],
  held: [{ unit_id: KAYLE, rows: [row(RAGEBLADE, 500, 4.25)] }],
  traits: [],
  comps: [row(pack.comps[0].key, 700, 4.2), row('unknown', 700, 4), row('', 100, 5.4)],
};
const view: TableView = { tab: 'champions', split: false, on: null, kind: 'all' };
const wants = (...any: Term[]): Filter => ({ any, without: false });
const kayle = twoStars(KAYLE);

/** "Kayle 2+", "not Smeech 2+ | Yorick 2+". */
const said = (filters: readonly Filter[]) =>
  filters.map(({ any, without }) => {
    const each = any.map((t) => {
      if (t.kind === 'unit') return `${index.nameOf(t.id)} ${t.star}${t.exact ? '' : '+'}`;
      return t.kind === 'item' && t.on
        ? `${termName(index, t)} on ${index.nameOf(t.on)}`
        : termName(index, t);
    });
    return `${without ? 'not ' : ''}${each.join(' | ')}`;
  });

describe('filters', () => {
  test('what is wanted already changes instead of being there twice', () => {
    const put = (...of: Parameters<typeof withFilter>) => withFilter(...of) ?? [];
    let all = put([wants(kayle)], { ...kayle, star: 2, exact: true } as Term);
    expect(said(all)).toEqual(['Kayle 2']);
    all = put(all, { ...kayle, star: 2, exact: true } as Term, true);
    expect(said(all)).toEqual(['not Kayle 2']);
    // Another star of it can be wanted with that.
    expect(said(put(all, kayle))).toEqual(['not Kayle 2', 'Kayle 2+']);
    // The same item twice is two of it.
    const blade: Term = { kind: 'item', id: RAGEBLADE, on: null };
    expect(put([wants(blade)], blade)).toHaveLength(2);
    expect(put(put([], blade, true), blade, true)).toHaveLength(1);
  });

  test('without a champion is without them at any star', () => {
    const without = withFilter([wants(kayle)], kayle, true)!;
    expect(said(without)).toEqual(['not Kayle 1+']);
    expect(said(withFilter(without, kayle)!)).toEqual(['Kayle 2+']);
    expect(said(orTerm(without, 0, twoStars(SMEECH)))).toEqual(['not Kayle 1+ | Smeech 1+']);
    const three = { ...kayle, star: 3 } as Term;
    expect(said(withFilter([], three, true)!)).toEqual(['not Kayle 3+']);
  });

  test('there are only so many', () => {
    const many = index.units.slice(0, MAX_FILTERS).map((u) => wants(twoStars(u.id)));
    const [first] = many[0].any;
    expect(withFilter(many, twoStars(index.units[MAX_FILTERS].id))).toBeNull();
    // Changing one of them needs no room.
    expect(withFilter(many, { ...first, star: 3 } as Term)).toHaveLength(MAX_FILTERS);
  });

  test('one takes any of its terms, and goes with the last', () => {
    const either = orTerm([wants(kayle)], 0, twoStars(SMEECH));
    expect(said(either)).toEqual(['Kayle 2+ | Smeech 2+']);
    expect(orTerm(either, 0, kayle)).toEqual(either);
    expect(said(dropTerm(either, 0, 0))).toEqual(['Smeech 2+']);
    expect(dropTerm(dropTerm(either, 0, 0), 0, 0)).toEqual([]);
  });
});

describe('rows', () => {
  const names = (filters: Filter[], v: Partial<TableView> = {}) =>
    rowsOf(index, pack, filters, table, { ...view, ...v }).map((r) => r.name);

  test('every champion is listed but the ones a filter gives every game', () => {
    expect(names([])).toEqual(['Kayle', 'Smeech', 'Yorick']);
    expect(names([wants(kayle)])).toEqual(['Smeech', 'Yorick']);
    // Either of two isn't on every board, nor is one left out.
    expect(names([wants(kayle, twoStars(SMEECH))])).toHaveLength(3);
    // Its stars still tell its games apart.
    const [one, , three] = rowsOf(index, pack, [wants(kayle)], table, { ...view, split: true });
    expect(one.term).toEqual({ ...kayle, star: 1, exact: true } as Term);
    expect(three.term).toEqual({ ...kayle, star: 3, exact: false } as Term);
  });

  test('items are anyone’s, or those on one champion', () => {
    expect(names([], { tab: 'items' })).toEqual(["Guinsoo's Rageblade"]);
    expect(names([], { tab: 'items', kind: 'radiant' })).toEqual([]);
    const [on] = rowsOf(index, pack, [wants(kayle)], table, { ...view, tab: 'items', on: KAYLE });
    expect(on).toMatchObject({ boards: 500, term: { on: KAYLE } });
    const held = wants({ kind: 'item', id: RAGEBLADE, on: KAYLE });
    expect(names([held], { tab: 'items', on: KAYLE })).toEqual([]);
    expect(names([held], { tab: 'items' })).toHaveLength(1);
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
  return { explorer, asked, type, filters: () => said(explorer.filters.value) };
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
    expect(filters()).toEqual(['Kayle 2+', "Guinsoo's Rageblade on Kayle"]);
    type('kayle 1');
    expect(filters()[0]).toBe('Kayle 1+');
    type('kayle 2');
    expect(filters()[0]).toBe('Kayle 2+');
    explorer.turn(1, 0);
    expect(filters()[1]).toBe("Guinsoo's Rageblade");
    explorer.erase();
    explorer.flip(0);
    expect(filters()).toEqual(['not Kayle 1+']);
    explorer.flip(0);
    expect(filters()).toEqual(['Kayle 2+']);
  });

  test('a number beside a trait says nothing of the champion before it', () => {
    const { type, filters } = setup();
    type('kayle 5 pentakill');
    expect(filters()).toEqual(['Kayle 2+', '5 Pentakill']);
    type('smeech 2 pentakill');
    expect(filters()[0]).toBe('Kayle 2+');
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
    expect(said(explorer.filters.value)).toEqual(['Kayle 2+']);
  });

  test('a search for a level alone comes along, and components as what they make', () => {
    const { explorer, filters } = setup();
    explorer.enter([], { from: 8, to: 8 });
    expect([filters(), explorer.levels.value]).toEqual([[], { from: 8, to: 8 }]);
    const part = (name: string): Term => ({ kind: 'component', id: itemId(name) });
    explorer.enter([part('B.F. Sword'), part('Sparring Gloves')], null);
    expect(filters()).toEqual(['Infinity Edge']);
    explorer.enter([part('B.F. Sword'), kayle, part('B.F. Sword')], null);
    expect(filters()).toEqual(['Kayle 2+', 'Deathblade']);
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
    expect([explorer.full.value, filters()]).toEqual([true, before]);
    explorer.addUnits([KAYLE, SMEECH]);
    expect([filters(), explorer.withUnits([KAYLE, SMEECH])]).toEqual([before, null]);
    type('kayle');
    expect(filters()).toHaveLength(MAX_FILTERS);
    const smeech = twoStars(SMEECH);
    expect([explorer.fits(smeech), explorer.fits(smeech, true)]).toEqual([false, false]);
    // But as one of two it goes into a filter that's there.
    explorer.into.value = 0;
    expect(explorer.fits(smeech)).toBe(true);
    type('smeech');
    expect(filters()).toHaveLength(MAX_FILTERS);
    expect(filters()[0]).toContain('Smeech 2+');
  });

  test('one of two in an "or" is still to be asked for by itself', () => {
    const { explorer, filters } = setup();
    explorer.add(kayle);
    explorer.into.value = 0;
    explorer.add(twoStars(SMEECH));
    explorer.addUnits([KAYLE, SMEECH]);
    expect(filters()).toEqual(['Kayle 2+ | Smeech 2+', 'Kayle 2+', 'Smeech 2+']);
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

  test('an "or" takes the next term, once', () => {
    const { explorer, type, filters } = setup();
    type('smeech');
    explorer.into.value = 0;
    type('yorick');
    type('kayle');
    expect(filters()).toEqual(['Smeech 2+ | Yorick 2+', 'Kayle 2+']);
    explorer.into.value = 0;
    expect(explorer.back()).toBe(true);
    expect(explorer.back()).toBe(false);
  });

  test('a search comes along once, and the board one champion at a time', () => {
    const { explorer, filters } = setup();
    // A search asks for any star until one is clicked.
    explorer.enter([{ ...kayle, star: 1 } as Term], null);
    explorer.toggleUnit(SMEECH);
    expect(filters()).toEqual(['Kayle 2+', 'Smeech 2+']);
    // The same search again leaves what was made of it.
    explorer.enter([{ ...kayle, star: 1 } as Term], null);
    expect(filters()).toHaveLength(2);
    explorer.addUnits([KAYLE, YORICK]);
    explorer.toggleUnit(KAYLE);
    expect(filters()).toEqual(['Smeech 2+', 'Yorick 2+']);
    explorer.enter([twoStars(YORICK)], { from: 9, to: 9 });
    expect(filters()).toEqual(['Yorick 2+']);
    explorer.clear();
    expect([filters(), explorer.levels.value]).toEqual([[], null]);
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
