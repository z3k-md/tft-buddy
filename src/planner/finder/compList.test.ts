// `bun test`. What the Comps tab lists, over a real stats pack and Rust's answers.
import { describe, expect, test } from 'bun:test';
import { nextTick, shallowRef } from 'vue';
import answers from '../../../crates/link/tests/fixtures/explorer.json';
import stats from '../../../crates/link/tests/fixtures/stats.json';
import { mountSetup, settled } from '../../testing';
import { CatalogIndex } from '../catalog';
import { firstRows, headingOf, packCompsWith, topComps, useCompList } from './compList';
import { boardOf, type ListedComp } from './listedComp';
import { useFinder } from './finder';
import { set19 } from '../mock/set19';
import type { Explored, OverviewPack, PlanSummary } from '../../contract';
import { itemTerm, unitTerm } from '../rules/terms';

const index = new CatalogIndex(set19);
const idOf = (name: string) => index.units.find((u) => u.name === name)!.id;
const kayle = unitTerm(index, idOf('Kayle'));
const pack = { ...stats, items: [], explorer_boards: 'boards' } as unknown as OverviewPack;
const explored = (answers as unknown as Explored[]).find((a) =>
  a.comps.some((g) => !g.without.length && g.rows.length)
)!;
const plan = (name: string, unit: string): PlanSummary => ({
  id: name,
  name,
  source: 'mine',
  saved: true,
  unit_ids: [idOf(unit)],
  bonus_traits: [],
  empty: false,
});

/** With Kayle and another term: the comps with both, then those without either. */
const without = (answers as unknown as Explored[]).find(
  (a) => a.comps.filter((g) => g.rows.length).length > 2
)!;

function setup(from: OverviewPack = pack, answer = explored) {
  return mountSetup(() => {
    const opts = { index: shallowRef(index), pack: shallowRef(from) };
    const finder = useFinder({ ...opts, bridge: { explore: async () => answer } });
    const comps = useCompList({
      ...opts,
      finder,
      plans: shallowRef([plan('Reroll', 'Jinx'), plan('Late', 'Kayle')]),
      bridge: { emblemSplit: async () => [] },
    });
    const names = () => comps.sections.value.flatMap((s) => s.comps.map((c) => c.name));
    return { finder, comps, names, saved: () => comps.saved.value.map((p) => p.name) };
  }).result;
}

describe('useCompList', () => {
  test('with nothing searched, every saved board and every comp of the pack', () => {
    const { comps, names, saved } = setup();
    expect(saved()).toEqual(['Reroll', 'Late']);
    expect(comps.sections.value.map((s) => s.without)).toEqual([[]]);
    expect(names()).toHaveLength(pack.comps.filter((c) => c.lineups.length).length);
    expect(comps.sorts.value).toContain('win_rate');
  });

  test('a search lists the saved boards with it, and the comps the ranked boards play', async () => {
    const { finder, comps, names, saved } = setup();
    comps.sortBy('win_rate');
    finder.pick(kayle);
    await settled();
    expect(saved()).toEqual(['Late']);
    const found = explored.comps.flatMap((g) => g.rows.map((r) => r.name));
    expect(names().sort()).toEqual(found.sort());
    // Those have no win rate to sort by; the choice is back with the pack's.
    expect([comps.sort.value, comps.emblems.value]).toEqual(['avg_place', null]);
    finder.back();
    expect(comps.sort.value).toBe('win_rate');
  });

  test('final levels alone list the comps of the games that ended there', async () => {
    const { finder, comps, names, saved } = setup();
    finder.pickLevel(1);
    await settled();
    expect(names().sort()).toEqual(explored.comps.flatMap((g) => g.rows.map((r) => r.name)).sort());
    expect(comps.sorts.value).toEqual(['avg_place', 'count']);
    expect(saved()).toEqual(['Reroll', 'Late']);
    finder.pickLevel(1);
    expect(names()).toHaveLength(pack.comps.filter((c) => c.lineups.length).length);
  });

  test('text that is no champion, item or trait finds a board by its name', () => {
    const { finder, comps, saved } = setup();
    finder.text.value = 'reroll';
    expect(finder.hits.value).toEqual([]);
    expect(saved()).toEqual(['Reroll']);
    finder.text.value = 'zzzz';
    expect(comps.found.value).toBe(false);
  });

  test('text no match takes narrows the comps of the games searched', async () => {
    const jinx = { ...explored.comps[0].rows[0], key: 'jinx', name: 'Renegade', carriers: [] };
    const rows = [...explored.comps[0].rows, { ...jinx, unit_ids: [idOf('Jinx')] }];
    const { finder, names } = setup(pack, { ...explored, comps: [{ ...explored.comps[0], rows }] });
    finder.pick(kayle);
    finder.text.value = 'nx';
    await settled();
    expect(finder.hits.value).toEqual([]);
    expect(names()).toEqual(['Renegade']);
    finder.text.value = '';
    expect(names()).toHaveLength(rows.length);
  });

  test('until the ranked boards are here, the pack answers', () => {
    const { finder, names } = setup({ ...pack, explorer_boards: null });
    finder.pick(kayle);
    expect(names().sort()).toEqual(
      packCompsWith(pack, [kayle])
        .map((c) => c.name)
        .sort()
    );
    expect(names().length).toBeGreaterThan(0);
    expect(names().length).toBeLessThan(pack.comps.length);
  });

  test('Top has the best of the comps most of the games are, the one named first', () => {
    const comp = (key: string, avg_place: number, count: number) =>
      ({ key, avg_place, count, thin: false }) as ListedComp;
    const comps = [
      comp('lucky', 3, 10),
      comp('b', 4.2, 500),
      comp('a', 4.1, 400),
      comp('c', 4.3, 90),
    ];
    const keys = (key?: string) => topComps(comps, key).map((c) => c.key);
    expect(keys()).toEqual(['a', 'b', 'c']);
    expect(keys('lucky')).toEqual(['lucky', 'a', 'b']);
    // Better a rare one than none.
    expect(topComps(comps.slice(0, 2)).map((c) => c.key)).toEqual(['b', 'lucky']);
  });

  test('a comp named comes before the boards that only have its carry', async () => {
    const { finder, comps } = setup();
    const named = pack.comps.find((c) => c.lineups.length && c.name.includes(' Kayle'))!;
    finder.text.value = 'kayle';
    expect(comps.top.value.saved.map((p) => p.name)).toEqual(['Late']);
    finder.text.value = named.name;
    await settled();
    expect(finder.comp.value).toBe(named.key);
    expect(comps.top.value.saved).toEqual([]);
    expect(comps.named(named.key)?.name).toBe(named.name);
  });

  test('under Top ↓ goes through only the comps it shows', async () => {
    const { finder, comps } = setup();
    finder.text.value = 'kayle';
    await settled();
    expect(finder.tab.value).toBe('top');
    const shown = comps.top.value.saved.length + comps.top.value.comps.length;
    for (let i = 0; i < 20; i++) comps.move(1);
    expect(comps.marked.value).toMatchObject({ comp: comps.top.value.comps.at(-1)! });
    expect(shown).toBeLessThanOrEqual(5);
    expect(comps.top.value.total).toBeGreaterThanOrEqual(shown);
  });

  test('↓ goes through the saved boards into the ranked, and a new list starts over', async () => {
    const { finder, comps } = setup();
    finder.tab.value = 'comps';
    comps.move(1);
    expect(comps.marked.value).toMatchObject({ board: { name: 'Reroll' } });
    comps.move(1);
    comps.move(1);
    const first = comps.sections.value[0].comps[0];
    expect(comps.marked.value).toMatchObject({ comp: first });
    comps.mark(null);
    expect(comps.marked.value).toBeNull();
    comps.mark(first.id);
    expect(comps.marked.value).toMatchObject({ comp: first });
    finder.text.value = 'reroll';
    await nextTick();
    expect(comps.marked.value).toBeNull();
    comps.move(1);
    comps.move(-1);
    expect(comps.marked.value).toBeNull();
  });

  test('a comp also listed without a term is marked in one place', async () => {
    const { finder, comps } = setup(pack, without);
    finder.ask([kayle, unitTerm(index, idOf('Jinx'))], 'comps');
    await settled();
    const listed = comps.sections.value.flatMap((s) => s.comps);
    expect(headingOf(index, comps.sections.value[1].without, 'All')).toBe('Without Kayle');
    const last = listed.findLast((c) => listed.find((o) => o.key === c.key) !== c)!;
    comps.mark(last.id);
    expect(comps.marked.value).toMatchObject({ comp: last });
    expect(listed.filter((c) => c.id === comps.markedId.value)).toEqual([last]);
  });

  test('comps without an item say whose', () => {
    const item = index.catalog.items.find((i) => i.name === 'Infinity Edge')!;
    const on = (unit: string) =>
      headingOf(index, [{ kind: 'item', id: item.id, on: idOf(unit) }], 'All');
    expect([on('Kayle'), on('Jinx')]).toEqual([
      'Without Infinity Edge on Kayle',
      'Without Infinity Edge on Jinx',
    ]);
    expect(headingOf(index, [itemTerm(index, item.id)], 'All')).toBe('Without Infinity Edge');
  });

  test('the keyboard is on no row while another tab is up', () => {
    const { finder, comps } = setup();
    finder.tab.value = 'comps';
    comps.move(1);
    finder.tab.value = 'items';
    expect(comps.marked.value).toBeNull();
    comps.move(1);
    finder.tab.value = 'comps';
    expect(comps.marked.value).toMatchObject({ board: { name: 'Reroll' } });
  });
});

test('a comp opens with the emblems searched for that it holds', () => {
  const [emblem, other] = index.emblems.map((e) => e.item);
  const comp = {
    unit_ids: [idOf('Kayle')],
    items: new Map([[idOf('Kayle'), [emblem.id, other.id]]]),
  } as Partial<ListedComp> as ListedComp;
  const { unit_ids } = comp;
  expect(boardOf(index, comp, [])).toEqual({ unit_ids: [...unit_ids], bonus_traits: [] });
  expect(boardOf(index, comp, [kayle, itemTerm(index, emblem.id)]).bonus_traits).toEqual([
    emblem.grants_trait!,
  ]);
});

test('the first rows are taken over the sections in turn', () => {
  const comps = (...ids: string[]) => ids.map((id) => ({ id }) as ListedComp);
  const sections = [
    { without: [], comps: comps('1', '2', '3') },
    { without: [kayle], comps: comps('4', '5', '6') },
    { without: [kayle, kayle], comps: comps('7') },
  ];
  const built = (limit: number) =>
    firstRows(sections, limit).map((s) =>
      [s.without.length, ...s.comps.map((c) => c.id)].join(' ')
    );
  expect(built(5)).toEqual(['0 1 2 3', '1 4 5']);
  expect(built(0)).toEqual([]);
  expect(built(Infinity)).toEqual(['0 1 2 3', '1 4 5 6', '2 7']);
});
