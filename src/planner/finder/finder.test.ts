// `bun test`. The search over the frozen Set 19 set pack: its text, its terms, and the question
// they ask the ranked boards.
import { describe, expect, test } from 'bun:test';
import { shallowRef } from 'vue';
import answers from '../../../crates/link/tests/fixtures/explorer.json';
import stats from '../../../crates/link/tests/fixtures/stats.json';
import { mountSetup, settled } from '../../testing';
import { CatalogIndex } from '../catalog';
import { useFinder } from './finder';
import type { FinderTab } from './tabs';
import { averageAt, levelsText } from '../rules/levels';
import { set19 } from '../mock/set19';
import type { Explored, OverviewPack, Term } from '../../contract';
import { itemTerm, termName, unitTerm } from '../rules/terms';

const index = new CatalogIndex(set19);
const idOf = (name: string) => index.units.find((u) => u.name === name)!.id;
const traitId = (name: string) => index.traits.find((t) => t.name === name)!.id;
const [everyones] = answers;
/** Its games went otherwise than everyone's. */
const kayles = answers[2];
const pack = { ...stats, items: [], explorer_boards: 'boards' } as unknown as OverviewPack;

function setup(from: OverviewPack | null = pack) {
  const asked: string[] = [];
  const held = shallowRef(from);
  const names = (terms: readonly Term[]) => terms.map((t) => termName(index, t)).join(' + ');
  const finder = mountSetup(() =>
    useFinder({
      index: shallowRef(index),
      pack: held,
      bridge: {
        explore: async (terms, levels) => {
          asked.push([names(terms), levels && levelsText(levels)].filter(Boolean).join(', '));
          return (terms.length ? kayles : everyones) as unknown as Explored;
        },
      },
    })
  ).result;
  return { finder, asked, pack: held, terms: () => names(finder.terms.value) };
}

describe('useFinder', () => {
  test('the tabs answer for the lit match before it is taken', async () => {
    const { finder, asked, terms } = setup();
    finder.text.value = 'kayle';
    await settled();
    // All the games first, for how they went by level.
    expect(asked).toEqual(['', 'Kayle']);
    expect(finder.answer.value?.terms).toEqual([unitTerm(index, idOf('Kayle'))]);
    expect(terms()).toBe('');

    finder.take(finder.hit.value);
    await settled();
    expect(terms()).toBe('Kayle');
    expect(finder.text.value).toBe('');
    // It's the same question.
    expect(asked).toHaveLength(2);
  });

  test('Top is there while something is typed, and the tab before it comes back', () => {
    const { finder } = setup();
    const go = (to: FinderTab) => (finder.tab.value = to);
    go('comps');
    expect(finder.tabs.value).not.toContain('top');
    finder.text.value = 'kayle';
    expect([finder.tab.value, finder.tabs.value[0]]).toEqual(['top', 'top']);
    go('items');
    finder.text.value = 'kayl';
    finder.take(finder.hit.value);
    expect(finder.tab.value).toBe('items');
    finder.back();
    expect(finder.tab.value).toBe('comps');
    // The next search starts at the top again.
    finder.text.value = 'jinx';
    expect(finder.tab.value).toBe('top');
  });

  test('something clicked in a tab is about that tab', () => {
    const { finder } = setup();
    // From Champions to Items.
    finder.step(1);
    finder.step(1);
    finder.pick({ kind: 'item', id: 'DA_InfinityEdge', on: null });
    expect(finder.tab.value).toBe('items');
    finder.step(-1);
    finder.step(-1);
    finder.step(-1);
    expect(finder.tab.value).toBe('top');
  });

  test('a comp named asks about its carry, and goes on no board itself', async () => {
    const { finder, asked } = setup();
    const comp = pack.comps.find((c) => c.lineups.length && c.name.includes(' '))!;
    finder.text.value = comp.name;
    await settled();
    expect(finder.comp.value).toBe(comp.key);
    expect(finder.addable(finder.hit.value!)).toBe(false);
    expect(asked.at(-1)).toBe(index.nameOf(comp.carries[0]));
  });

  test('↑/↓ stop at the ends, and typing starts from the first again', () => {
    const { finder } = setup();
    finder.text.value = 'penta';
    expect(finder.move(-1)).toBe(false);
    for (let i = 1; i < finder.hits.value.length; i++) expect(finder.move(1)).toBe(true);
    expect(finder.move(1)).toBe(false);
    finder.text.value = 'pentak';
    expect(finder.lit.value).toBe(0);
  });

  test('two champions of one name are undecided until the player moves to one', () => {
    const { finder } = setup();
    finder.text.value = 'akali';
    expect(finder.undecided.value).toBe('Akali');
    finder.move(1);
    expect(finder.undecided.value).toBeNull();
    finder.text.value = 'kda';
    expect(finder.undecided.value).toBeNull();
  });

  test('a champion or an emblem goes on the board, unless something is typed before it', () => {
    const { finder } = setup();
    const addable = (text: string) => {
      finder.text.value = text;
      return finder.addable(finder.hit.value!);
    };
    expect(addable('kayle')).toBe(true);
    expect(addable('@prodigy')).toBe(true);
    expect(addable('infinity edge')).toBe(false);
    expect(addable('5 pentakill')).toBe(false);
    expect(addable('jinx kayle')).toBe(false);
  });

  test('Esc clears the text, then the terms, then has nothing left', () => {
    const { finder, terms } = setup();
    finder.pick(unitTerm(index, idOf('Kayle')));
    finder.text.value = 'ie';
    expect(finder.back()).toBe(true);
    expect([finder.text.value, terms()]).toEqual(['', 'Kayle']);
    expect(finder.back()).toBe(true);
    expect(terms()).toBe('');
    expect(finder.back()).toBe(false);
  });

  test('Backspace takes the last term off', () => {
    const { finder, terms } = setup();
    finder.ask([unitTerm(index, idOf('Kayle')), unitTerm(index, idOf('Jinx'))], 'items');
    expect(finder.erase()).toBe(true);
    expect(terms()).toBe('Kayle');
    finder.erase();
    expect(finder.erase()).toBe(false);
  });

  test('a champion clicked is the whole search, and clicked again it is over', () => {
    const { finder, terms } = setup();
    const [kayle, jinx] = [unitTerm(index, idOf('Kayle')), unitTerm(index, idOf('Jinx'))];
    finder.ask([jinx, kayle], 'comps');
    finder.only(kayle, 'items');
    expect([terms(), finder.tab.value]).toEqual(['Kayle', 'items']);
    finder.only(kayle, 'items');
    expect(terms()).toBe('');
  });

  test('a term turns to its next star or breakpoint, and round', () => {
    const { finder, terms } = setup();
    finder.ask([unitTerm(index, idOf('Kayle'))], 'comps');
    const stars = [3, 1, 2].map(() => (finder.turn(0), finder.terms.value[0]));
    expect(stars).toMatchObject([{ star: 3 }, { star: 1 }, { star: 2 }]);
    finder.ask([{ kind: 'trait', id: traitId('Pentakill'), count: 5 }], 'traits');
    finder.turn(0);
    expect(terms()).toBe('7 Pentakill');
    finder.turn(0);
    expect(terms()).toBe('3 Pentakill');
  });

  test('turning a term leaves what is typed after it', () => {
    const { finder, terms } = setup();
    finder.ask([unitTerm(index, idOf('Kayle'))], 'comps');
    finder.text.value = 'jinx';
    finder.turnExact(0);
    expect([terms(), finder.text.value]).toEqual(['Kayle', 'jinx']);
    expect(finder.terms.value).toMatchObject([{ star: 2, exact: true }]);
    finder.turn(0);
    expect([terms(), finder.text.value]).toEqual(['Kayle', 'jinx']);
    expect(finder.terms.value).toMatchObject([{ star: 3, exact: false }]);
  });

  test('a term taken off leaves what is typed after it', () => {
    const { finder, terms } = setup();
    finder.ask([unitTerm(index, idOf('Kayle')), unitTerm(index, idOf('Yone'))], 'comps');
    finder.text.value = 'jinx';
    finder.drop(0);
    expect([terms(), finder.text.value]).toEqual(['Yone', 'jinx']);
  });

  test('a term taken off leaves a match lit', () => {
    const { finder } = setup();
    finder.ask([unitTerm(index, idOf('Kayle')), unitTerm(index, idOf('Yone'))], 'comps');
    finder.text.value = '2';
    const before = finder.hits.value.length;
    while (finder.move(1));
    finder.drop(1);
    expect(finder.hits.value.length).toBeLessThan(before);
    expect(finder.hit.value).toBe(finder.hits.value[0]);
  });

  test('a component has nothing to turn to, and what is typed stays', () => {
    const { finder } = setup();
    const sword = index.catalog.items.find((i) => i.name === 'B.F. Sword')!;
    finder.ask([itemTerm(index, sword.id)], 'items');
    finder.text.value = 'kay';
    finder.turn(0);
    expect(finder.text.value).toBe('kay');
  });

  test('with nothing searched there are only the levels, until one is picked', async () => {
    const { finder, asked } = setup();
    await settled();
    expect(finder.grid.value).not.toBeNull();
    expect(finder.answer.value).toBeNull();
    finder.pickLevel(0);
    finder.pickLevel(1);
    await settled();
    expect(asked.at(-1)).toBe('level 8 or lower');
    expect(finder.answer.value?.levels).toEqual({ from: 0, to: 8 });
    // They stay while the champions change, and go with Esc.
    finder.only(unitTerm(index, idOf('Kayle')), 'items');
    await settled();
    expect(asked.at(-1)).toBe('Kayle, level 8 or lower');
    expect(finder.back()).toBe(true);
    expect([finder.levels.value, finder.back()]).toEqual([null, false]);
  });

  test('a level’s average is of all its games, whatever is searched and whenever they came', async () => {
    const level8 = { from: 8, to: 8 };
    const par = averageAt(everyones.levels.all, level8);
    expect(averageAt(kayles.levels.all, level8)).not.toBe(par);

    const { finder, pack: from } = setup();
    finder.text.value = 'kayle';
    finder.take(finder.hit.value);
    expect(finder.par.value).toBeNull();
    finder.pickLevel(1);
    await settled();
    expect(finder.par.value).toBe(par);
    from.value = { ...pack, explorer_boards: 'newer' };
    await settled();
    expect(finder.par.value).toBe(par);
  });

  test('a cell is one star at one level, and clicked again neither', () => {
    const { finder } = setup();
    const kayle = unitTerm(index, idOf('Kayle'));
    finder.pick(kayle);
    finder.pickCell(kayle.id, 2, 2);
    expect(finder.terms.value).toEqual([{ ...kayle, exact: true } as Term]);
    expect(finder.levels.value).toEqual({ from: 9, to: 9 });
    finder.pickCell(kayle.id, 3, 1);
    expect(finder.terms.value).toMatchObject([{ star: 3, exact: false }]);
    finder.pickCell(kayle.id, 3, 1);
    expect([finder.terms.value, finder.levels.value]).toEqual([[kayle], null]);
    // A star alone leaves the levels be.
    finder.pickLevel(1);
    finder.pickStar(kayle.id, 1);
    expect(finder.terms.value).toMatchObject([{ star: 1, exact: true }]);
    finder.pickStar(kayle.id, 1);
    expect(finder.terms.value).toEqual([kayle]);
    expect(finder.levels.value).toEqual({ from: 8, to: 8 });
  });

  test('an item goes round the champions that can hold it, and anyone', () => {
    const { finder } = setup();
    const [kayle, jinx] = [idOf('Kayle'), idOf('Jinx')];
    finder.ask([unitTerm(index, kayle), unitTerm(index, jinx)], 'items');
    finder.pick({ kind: 'item', id: 'DA_InfinityEdge', on: null });
    const on = () => finder.terms.value.map((t) => (t.kind === 'item' ? t.on : '')).at(-1);
    const round = [0, 1, 2].map(() => (finder.turn(2), on()));
    expect(round).toEqual([null, kayle, jinx]);
    // Its champion gone, it's anyone's.
    finder.drop(1);
    expect(on()).toBeNull();
  });

  test('without the stats pack it finds what goes on a board, and asks nothing', async () => {
    const { finder, asked } = setup(null);
    finder.text.value = 'infinity edge';
    expect(finder.hits.value).toEqual([]);
    expect(finder.tab.value).toBe('champions');
    finder.text.value = 'kayle';
    await settled();
    expect(finder.hit.value?.name).toBe('Kayle');
    expect(finder.answer.value).toBeNull();
    expect(asked).toEqual([]);
  });
});
