// `bun test`. The search over the frozen Set 19 set pack: its text, its terms, and the question
// they ask the ranked boards.
import { describe, expect, test } from 'bun:test';
import { shallowRef } from 'vue';
import answers from '../../crates/link/tests/fixtures/explorer.json';
import setpack from '../../crates/planner/tests/fixtures/setpack.set19.json';
import stats from '../../crates/link/tests/fixtures/stats.json';
import { mountSetup, settled } from '../testing';
import { CatalogIndex } from './catalog';
import { useFinder } from './finder';
import { catalogFromSetpack, type SetPackJson } from './setpack';
import type { Explored, OverviewPack, Term } from './statsTypes';
import { termName, unitTerm } from './terms';

const index = new CatalogIndex(catalogFromSetpack(setpack as SetPackJson));
const idOf = (name: string) => index.units.find((u) => u.name === name)!.id;
const traitId = (name: string) => index.traits.find((t) => t.name === name)!.id;
const pack = { ...stats, items: [], explorer_boards: 'boards' } as unknown as OverviewPack;

function setup(from: OverviewPack | null = pack) {
  const asked: string[] = [];
  const names = (terms: readonly Term[]) => terms.map((t) => termName(index, t)).join(' + ');
  const finder = mountSetup(() =>
    useFinder({
      index: shallowRef(index),
      pack: shallowRef(from),
      bridge: {
        explore: async (terms) => {
          asked.push(names(terms));
          return answers[0] as unknown as Explored;
        },
      },
    })
  ).result;
  return { finder, asked, terms: () => names(finder.terms.value) };
}

describe('useFinder', () => {
  test('the tabs answer for the lit match before it is taken', async () => {
    const { finder, asked, terms } = setup();
    finder.text.value = 'kayle';
    await settled();
    expect(asked).toEqual(['Kayle']);
    expect(finder.answer.value?.terms).toEqual([unitTerm(index, idOf('Kayle'))]);
    expect(terms()).toBe('');

    finder.take(finder.hit.value);
    await settled();
    expect(terms()).toBe('Kayle');
    expect(finder.text.value).toBe('');
    // It's the same question.
    expect(asked).toHaveLength(1);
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
    finder.toggle(unitTerm(index, idOf('Kayle')));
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

  test('without the stats pack it finds what goes on a board, and asks nothing', async () => {
    const { finder, asked } = setup(null);
    finder.text.value = 'infinity edge';
    expect(finder.hits.value).toEqual([]);
    finder.text.value = 'kayle';
    await settled();
    expect(finder.hit.value?.name).toBe('Kayle');
    expect(finder.answer.value).toBeNull();
    expect(asked).toEqual([]);
  });
});
