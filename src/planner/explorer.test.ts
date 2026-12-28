// `bun test`. Explorer's bar as the planner's keys and clicks drive it: the terms, what is asked
// for while typing, the breakpoints, the comps and the way back out.
import { describe, expect, test } from 'bun:test';
import { nextTick, ref, shallowRef } from 'vue';
import setpack from '../../crates/planner/tests/fixtures/setpack.set19.json';
import { mountSetup, settled } from '../testing';
import { CatalogIndex } from './catalog';
import { useExplorer } from './explorer';
import { createMockBridge } from './mock';
import { catalogFromSetpack, type SetPackJson } from './setpack';
import type { Term } from './statsTypes';
import { termName, unitTerm } from './terms';

const catalog = catalogFromSetpack(setpack as SetPackJson);
const index = new CatalogIndex(catalog);
const KAYLE = unitTerm(index, 'DA_Kayle19');

async function setup() {
  const mock = createMockBridge({ catalog });
  const asked: Term[][] = [];
  const bridge = {
    ...mock,
    explore: (terms: Term[]) => {
      asked.push(terms);
      return mock.explore(terms);
    },
  };
  const x = mountSetup(() =>
    useExplorer({
      index: shallowRef(index),
      bridge,
      comps: shallowRef([]),
      boards: () => 'mock',
      active: ref(true),
    })
  ).result;
  const rest = async () => {
    for (let i = 0; i < 4; i++) await settled();
  };
  const type = async (text: string) => {
    x.text.value = text;
    await rest();
  };
  const enter = async (...lines: string[]) => {
    for (const line of lines) {
      await type(line);
      x.commit();
      await rest();
    }
  };
  const named = (terms: Term[]) => terms.map((t) => termName(index, t)).join(' + ');
  await rest();
  return { x, asked, type, enter, rest, bar: () => named(x.terms.value), named };
}

describe('useExplorer', () => {
  test('starts with no terms, and answers for all the boards', async () => {
    const { x, asked } = await setup();
    expect(asked).toEqual([[]]);
    expect(x.answer.value?.explored.comps.length).toBeGreaterThan(0);
  });

  test('typing answers for the lit suggestion, and Enter keeps it', async () => {
    const { x, asked, type, bar, rest, named } = await setup();
    await type('ie');
    expect(named(x.answer.value!.terms)).toBe('Infinity Edge');
    expect(bar()).toBe('');
    const questions = asked.length;
    x.commit();
    await rest();
    expect(bar()).toBe('Infinity Edge');
    expect(x.text.value).toBe('');
    // It's the answer already up.
    expect(asked).toHaveLength(questions);
  });

  test('the arrows move the lit suggestion, and stop at the ends', async () => {
    const { x, type, bar } = await setup();
    await type('penta');
    x.move(-1);
    expect(x.lit.value).toBe(0);
    x.move(1);
    x.commit();
    expect(bar()).toBe('5 Pentakill');
  });

  test('each suggestion says what it does to the terms', async () => {
    const { x, enter, type } = await setup();
    await enter('kayle');
    await type('penta');
    const gain = x.gainOf(x.reading.value.hits[0]);
    expect(gain?.average).toBeNumber();
    expect(gain?.without).toBe(x.answer.value!.explored.without[1]);
  });

  test('←/→ move the last trait through its breakpoints, and stop at the ends', async () => {
    const { x, enter, rest, bar } = await setup();
    await enter('kayle', '3 pentakill');
    const flip = async (by: 1 | -1) => {
      x.flip(by);
      await rest();
      return bar();
    };
    expect(await flip(1)).toBe('Kayle + 5 Pentakill');
    expect(await flip(1)).toBe('Kayle + 7 Pentakill');
    expect(await flip(1)).toBe('Kayle + 7 Pentakill');
    expect(await flip(-1)).toBe('Kayle + 5 Pentakill');
  });

  test('a click on a chip turns its star or breakpoint, round to the first', async () => {
    const { x, enter } = await setup();
    await enter('kayle', '7 pentakill');
    x.turn(0);
    expect(x.terms.value[0]).toEqual({ ...KAYLE, star: 3 } as Term);
    x.turn(0);
    x.turn(1);
    expect(x.terms.value).toMatchObject([{ star: 1 }, { count: 3 }]);
  });

  test('Shift+Enter lists every match, and Enter then takes the marked one', async () => {
    const { x, type, bar } = await setup();
    await type('ka');
    const { hits } = x.reading.value;
    expect(hits.length).toBeGreaterThan(1);
    x.list();
    expect(x.matches.value).toEqual(hits);
    x.move(1);
    x.move(1);
    x.commit();
    expect(bar()).toBe(hits[1].name);
    expect(x.matches.value).toBeNull();
  });

  test('Enter opens the marked comp, ↓ hands over to the next, and it stays open', async () => {
    const { x, enter, rest } = await setup();
    await enter('kayle');
    const rows = x.answer.value!.explored.comps.flatMap((g) => g.rows);
    x.move(1);
    expect(x.openRow.value).toBeNull();
    x.commit();
    expect(x.openRow.value).toBe(rows[0]);
    expect(x.target.value).toEqual({ comp: rows[0] });
    x.move(1);
    expect(x.openRow.value).toBe(rows[1]);
    // Its board: everyone on it stands somewhere.
    const hexes = x.answer.value!.hexes.get(rows[1])!;
    expect(hexes).toHaveLength(rows[1].carriers.length + rows[1].unit_ids.length);
    expect(hexes.every(Boolean)).toBe(true);
    x.toggleRow(rows[1]);
    await rest();
    expect(x.openRow.value).toBeNull();
  });

  test('Esc drops the text, then the open comp, then the terms, then leaves', async () => {
    const { x, enter, type, bar } = await setup();
    await enter('kayle');
    x.toggleRow(x.answer.value!.explored.comps[0].rows[0]);
    await type('ie');
    expect(x.back()).toBe(true);
    expect(x.text.value).toBe('');
    expect(x.openRow.value).not.toBeNull();
    expect(x.back()).toBe(true);
    expect(x.openRow.value).toBeNull();
    expect(bar()).toBe('Kayle');
    expect(x.back()).toBe(true);
    expect(bar()).toBe('');
    expect(x.back()).toBe(false);
  });

  test('Backspace takes the last term off', async () => {
    const { x, enter, bar } = await setup();
    await enter('kayle', 'ie');
    x.erase();
    expect(bar()).toBe('Kayle');
  });

  test('Ctrl+Enter is for the lit suggestion', async () => {
    const { x, type } = await setup();
    expect(x.target.value).toBeNull();
    await type('kayle');
    expect(x.target.value).toEqual({ term: KAYLE });
    await type('zzzz');
    expect(x.target.value).toBeNull();
  });

  test('the board’s search starts it over with terms, or with every match of a text', async () => {
    const { x, enter, bar } = await setup();
    await enter('ie');
    x.start([KAYLE]);
    expect(bar()).toBe('Kayle');
    x.start('ka');
    await nextTick();
    expect(bar()).toBe('');
    expect(x.matches.value?.length).toBeGreaterThan(1);
    expect(x.read('kayle 5 pentakill')).toEqual([KAYLE, PENTAKILL_5]);
    expect(x.read('zzzz')).toBeNull();
  });
});

const PENTAKILL_5: Term = {
  kind: 'trait',
  id: index.traits.find((t) => t.name === 'Pentakill')!.id,
  count: 5,
};
