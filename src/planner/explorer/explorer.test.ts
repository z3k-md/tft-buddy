// `bun test`. Explorer over the frozen Set 19 set pack: its filters, what they ask the ranked
// boards, and what it lists of the answer.
import { describe, expect, test } from 'bun:test';
import { shallowRef } from 'vue';
import { mountSetup, settled } from '../../testing';
import { anyStar, twoStars } from './cards';
import { useExplorer } from './explorer';
import {
  EDGE,
  index,
  itemId,
  KAYLE,
  pack,
  PENTAKILL,
  RAGEBLADE,
  said,
  SMEECH,
  table,
  YORICK,
} from './testing';
import { MAX_FILTERS, type Filter, type OverviewPack, type Term } from '../../contract';
import { TermSearch } from '../search/termSearch';

const kayle = twoStars(KAYLE);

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
  return { explorer, asked, type, filters: () => said(explorer.filters.cards.value) };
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
    explorer.filters.erase();
    explorer.filters.erase();
    expect(filters()).toEqual(["Kayle 1 +Guinsoo's Rageblade"]);
  });

  test('a champion already filtered by is offered only when nothing else is meant', () => {
    const { explorer, type } = setup();
    type('kayle');
    const names = (text: string) => {
      explorer.text.value = text;
      return explorer.hits.value.map(({ term }) => term.id);
    };
    expect(names('kayle')).toEqual([KAYLE]);
    expect(names('ka')).not.toContain(KAYLE);
  });

  test('a "not" and back keeps what a champion was wanted with', () => {
    const { explorer, type, filters } = setup();
    type('kayle guinsoo');
    explorer.filters.flip(0);
    expect(filters()).toEqual(['not Kayle']);
    explorer.filters.flip(0);
    expect(filters()).toEqual(["Kayle 2 +Guinsoo's Rageblade"]);
    explorer.filters.hold(0, RAGEBLADE, true);
    expect(filters()).toEqual(["Kayle 2 -Guinsoo's Rageblade"]);
    explorer.filters.clearItem(0, 0);
    expect(filters()).toEqual(['Kayle 2']);
    explorer.filters.hold(0, RAGEBLADE);
    explorer.filters.flip(0);
    // What it hides isn't there to take off: the whole card goes.
    explorer.filters.erase();
    expect(filters()).toEqual([]);
  });

  test('Enter takes the match that is lit, the first until another is', () => {
    const { explorer, filters } = setup();
    explorer.text.value = 'ka';
    const second = explorer.hits.value[1].term;
    explorer.move(1);
    explorer.take();
    expect(explorer.filters.cards.value.map((c) => c.term)).toEqual([second]);
    explorer.text.value = 'ka';
    explorer.move(1);
    explorer.text.value = 'kayle';
    explorer.take();
    expect(filters()[1]).toBe('Kayle 2');
  });

  test('a fourth item is not added, and the box says why', () => {
    const { explorer, type, filters } = setup();
    for (let n = 0; n < 3; n++) type('kayle guinsoo');
    const before = filters();
    type('kayle guinsoo');
    expect([explorer.full.value, filters()]).toEqual(['3 items at most', before]);
  });

  test('a card can name twelve items, held or not', () => {
    const { explorer, type } = setup();
    type('kayle');
    const others = index.catalog.items.filter((i) => i.kind === 'completed' && i.id !== RAGEBLADE);
    for (const { id } of others.slice(0, 12)) explorer.filters.hold(0, id, true);
    type('kayle guinsoo');
    expect(explorer.full.value).toBe('12 items at most');
  });

  test('a number beside a trait says nothing of the champion before it', () => {
    const { type, filters } = setup();
    type('kayle 5 pentakill');
    expect(filters()).toEqual(['Kayle 2', '5 Pentakill']);
    type('smeech 2 pentakill');
    expect(filters()[0]).toBe('Kayle 2');
  });

  test('a click on a trait goes to its next breakpoint, and from the last to the first', () => {
    const { explorer, type, filters } = setup();
    const { breakpoints } = index.trait(PENTAKILL)!;
    type(`${breakpoints.at(-2)} pentakill`);
    explorer.filters.turn(0);
    expect(filters()).toEqual([`${breakpoints.at(-1)} Pentakill`]);
    explorer.filters.turn(0);
    expect(filters()).toEqual([`${breakpoints[0]} Pentakill`]);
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
    expect(said(explorer.filters.cards.value)).toEqual(['Kayle 2']);
  });

  test('a search for a level alone comes along, and components as what they make', () => {
    const { explorer, filters } = setup();
    explorer.enter([], { from: 8, to: 8 });
    expect([filters(), explorer.filters.levels.value]).toEqual([[], { from: 8, to: 8 }]);
    const part = (name: string): Term => ({ kind: 'component', id: itemId(name) });
    explorer.enter([part('B.F. Sword'), part('Sparring Gloves')], null);
    expect(filters()).toEqual(['Infinity Edge']);
    explorer.enter([part('B.F. Sword'), kayle, part('B.F. Sword')], null);
    expect(filters()).toEqual(['Kayle 2', 'Deathblade']);
    // They are of the one asked for by name, not of another.
    const edge: Term = { kind: 'item', id: EDGE, on: null };
    explorer.enter([edge, part('B.F. Sword'), part('Sparring Gloves')], null);
    expect(filters()).toEqual(['Infinity Edge']);
    explorer.enter([part('B.F. Sword')], null);
    expect(filters()).toEqual(['B.F. Sword']);
  });

  test('what there is no room for is not added, not even in part', () => {
    const { explorer, type, filters } = setup();
    const others = index.units.filter((u) => u.id !== KAYLE && u.id !== SMEECH).map((u) => u.id);
    explorer.filters.addUnits(others.slice(0, MAX_FILTERS - 1));
    const before = filters();
    expect(before).toHaveLength(MAX_FILTERS - 1);
    type('kayle smeech');
    expect([explorer.full.value, filters()]).toEqual(['16 filters at most', before]);
    explorer.filters.addUnits([KAYLE, SMEECH]);
    expect([filters(), explorer.filters.canAddUnits([KAYLE, SMEECH])]).toEqual([before, false]);
    type('kayle');
    expect(filters()).toHaveLength(MAX_FILTERS);
    const smeech = twoStars(SMEECH);
    expect([explorer.filters.canAdd(smeech), explorer.filters.canAdd(smeech, true)]).toEqual([
      false,
      false,
    ]);
  });

  test('one of two in an "or" is still to be asked for by itself', () => {
    const { explorer, filters } = setup();
    explorer.filters.addUnits([KAYLE, SMEECH]);
    explorer.filters.join(1);
    explorer.filters.addUnits([KAYLE, SMEECH]);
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
    explorer.filters.join(1);
    type('kayle');
    expect(filters()).toEqual(['Smeech 2', 'or Yorick 2', 'Kayle 2']);
    await settled();
    expect(asked.at(-1)!.map((f) => f.any.length)).toEqual([2, 1]);
    explorer.filters.carry(2, 1);
    expect(filters()).toEqual(['Smeech 2', 'or Kayle 2', 'or Yorick 2']);
    explorer.text.value = 'a';
    expect([explorer.back(), explorer.back()]).toEqual([true, false]);
  });

  test('a search comes along once, and the board one champion at a time', () => {
    const { explorer, filters } = setup();
    // A search asks for any star until one is clicked.
    explorer.enter([anyStar(KAYLE)], null);
    explorer.filters.toggleUnit(SMEECH);
    expect(filters()).toEqual(['Kayle 2', 'Smeech 2']);
    // The same search again leaves what was made of it.
    explorer.enter([anyStar(KAYLE)], null);
    expect(filters()).toHaveLength(2);
    explorer.filters.addUnits([KAYLE, YORICK]);
    explorer.filters.toggleUnit(KAYLE);
    expect(filters()).toEqual(['Smeech 2', 'Yorick 2']);
    explorer.enter([twoStars(YORICK)], { from: 9, to: 9 });
    expect(filters()).toEqual(['Yorick 2']);
    explorer.filters.clear();
    expect([filters(), explorer.filters.levels.value]).toEqual([[], null]);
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
    explorer.filters.giveTo(SMEECH);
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
    explorer.filters.toggleUnit(SMEECH);
    await settled();
    expect(explorer.on.value).toBeNull();
  });
});
