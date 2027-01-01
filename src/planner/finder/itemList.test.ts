// `bun test`. What the Items tab shows for a champion, for what it holds, and for components.
import { describe, expect, test } from 'bun:test';
import { shallowRef } from 'vue';
import answers from '../../../crates/link/tests/fixtures/explorer.json';
import kept from '../../../crates/link/tests/fixtures/stats_builds.json';
import stats from '../../../crates/link/tests/fixtures/stats.json';
import { mountSetup, settled } from '../../testing';
import { CatalogIndex } from '../catalog';
import { useFinder } from './finder';
import { useItemList } from './itemList';
import { plainOf } from '../rules/items';
import { set19 } from '../mock/set19';
import { MAX_TERMS, type Builds, type Explored, type OverviewPack } from '../../contract';
import { itemTerm, unitTerm } from '../rules/terms';

const index = new CatalogIndex(set19);
const all = (kept as Builds[]).find((b) => !b.holding.length)!;
const crafted = index.catalog.items.filter((i) => i.kind === 'completed').map((i) => i.id);
const pack = { ...stats, items: crafted, explorer_boards: 'boards' } as unknown as OverviewPack;
const slams = (answers as unknown as Explored[]).find((a) => a.slams.length)!;
const unit = unitTerm(index, all.unit_id);

function setup(explored = slams, sure = false) {
  const asked: string[][] = [];
  const sought: unknown[][] = [];
  const board: unknown[][] = [];
  const { finder, list } = mountSetup(() => {
    const pk = shallowRef(pack);
    const finder = useFinder({
      index: shallowRef(index),
      pack: pk,
      bridge: { explore: async () => explored },
    });
    const list = useItemList({
      index: () => index,
      pack: pk,
      finder,
      sure,
      seek: (...of) => sought.push(of),
      adjustEmblem: (...of) => board.push(of),
      bridge: {
        statsBuilds: async (unit_id, holding) => {
          asked.push(holding);
          return { ...all, unit_id, holding };
        },
      },
    });
    return { finder, list };
  }).result;
  const held = () => finder.terms.value.slice(1).map((t) => t.id);
  return { finder, list, asked, sought, board, held };
}

describe('useItemList', () => {
  test('only an emblem goes on the board, and comes off it', () => {
    const { finder, list, board, sought, held } = setup();
    const { item, trait } = index.emblems[0];
    list.put(item.id);
    list.letGo(item.id);
    expect([board, sought]).toEqual([
      [
        [trait.id, true],
        [trait.id, false],
      ],
      [],
    ]);
    finder.pick(unit);
    list.put(crafted[0]);
    expect(held()).toEqual([crafted[0]]);
    list.letGo(crafted[0]);
    expect([held(), board]).toMatchObject([[], { length: 2 }]);
  });

  test('with nothing searched, every craftable item and no numbers', () => {
    const { list } = setup();
    expect(list.items.value).toHaveLength(crafted.length);
    expect(list.items.value.every((i) => i.delta === null)).toBe(true);
    expect([list.builds.value, list.slams.value]).toEqual([[], []]);
  });

  test("a champion has the pack's builds, and its items best first", async () => {
    const { finder, list } = setup();
    finder.pick(unit);
    await settled();
    expect(list.builds.value[0].rows).toHaveLength(all.builds.length);
    const deltas = list.items.value.flatMap((i) => i.delta ?? []);
    expect(deltas.length).toBeGreaterThan(0);
    expect(deltas).toEqual([...deltas].sort((a, b) => a - b));
    expect(list.items.value.at(-1)!.delta).toBeNull();
  });

  test('an item clicked is one it holds, up to three, and a right-click lets go', async () => {
    const { finder, list, asked, held } = setup();
    finder.pick(unit);
    const [a, b, c, d] = crafted;
    for (const id of [a, a, b]) list.pick(id);
    await settled();
    expect(held()).toEqual([a, a, b]);
    expect(list.listed(a).held).toBe(2);
    expect(asked.at(-1)).toEqual([a, a, b]);
    // A fourth takes the last one's place.
    list.pick(c);
    expect(held()).toEqual([a, a, c]);
    list.letGo(a);
    expect(held()).toEqual([a, c]);
    list.letGo(d);
    expect(held()).toEqual([a, c]);
  });

  test('one put on anyone stays so when another is clicked', () => {
    const { finder, list } = setup();
    const [a, b] = crafted;
    finder.pick(unit);
    list.pick(a);
    finder.turn(1);
    list.pick(b);
    expect(finder.terms.value.slice(1)).toMatchObject([
      { id: a, on: null },
      { id: b, on: unit.id },
    ]);
  });

  test('of two champions the last gains or loses an item, whatever the first holds', () => {
    const { finder, list } = setup();
    const [a] = crafted;
    const other = unitTerm(index, index.units.find((u) => u.id !== unit.id)!.id);
    const holders = () => finder.terms.value.flatMap((t) => (t.kind === 'item' ? [t.on] : []));
    finder.pick(unit);
    list.pick(a);
    finder.pick(other);
    list.pick(a);
    expect(holders()).toEqual([unit.id, other.id]);
    list.pick(a);
    expect(holders()).toEqual([unit.id]);
  });

  test('a search already as long as it can be loses its first term to an item clicked', () => {
    const { finder, list } = setup();
    const others = index.units.filter((u) => u.id !== unit.id).slice(0, MAX_TERMS - 1);
    for (const u of others) finder.pick(unitTerm(index, u.id));
    finder.pick(unit);
    list.pick(crafted[0]);
    expect(finder.terms.value).toHaveLength(MAX_TERMS);
    expect(finder.terms.value.at(-1)).toMatchObject({ id: crafted[0], on: unit.id });
  });

  test('with no champion, an item clicked is looked up, with the trait and levels searched', () => {
    const { finder, list, sought } = setup();
    const term = itemTerm(index, crafted[0]);
    // Levels picked in another tab don't show in this one.
    finder.pickLevel(1);
    list.pick(term.id);
    expect(sought.at(-1)).toEqual([[term], null]);
    const jazz = finder.traitTerm(
      index.traits.find((t) => t.kind !== 'unique' && !t.lobby_dependent)!.id,
      2
    )!;
    finder.pick(jazz);
    finder.pick(itemTerm(index, crafted[1]));
    list.pick(term.id);
    expect(sought.at(-1)).toEqual([[jazz, term], { from: 8, to: 8 }]);
    expect(finder.terms.value).toHaveLength(2);
  });

  test('the radiants and artifacts are there until a champion is, radiants as their items are', () => {
    const { finder, list } = setup();
    const { radiants, artifacts } = list.others.value!;
    const plain = radiants.map((r) => plainOf(r.id)).filter((id) => crafted.includes(id));
    expect(plain.length).toBeGreaterThan(30);
    expect(plain).toEqual(list.items.value.map((i) => i.id).filter((id) => plain.includes(id)));
    expect(artifacts.length).toBeGreaterThan(0);
    finder.pick(unit);
    expect(list.others.value).toBeNull();
  });

  test('components show what they make, and who holds it', async () => {
    const { finder, list } = setup();
    const sword = index.catalog.items.find((i) => i.name === 'B.F. Sword')!;
    finder.pick(itemTerm(index, sword.id));
    await settled();
    const ids = slams.slams.map((s) => s.item_id).sort();
    expect(list.slams.value.map((s) => s.id).sort()).toEqual(ids);
    expect(list.slams.value.map((s) => s.holder)).toContain(slams.slams[0].holder);
  });

  test('its artifacts and radiants, and with items held only what those become', async () => {
    const plain = index.catalog.items.find((i) => i.name === "Guinsoo's Rageblade")!;
    const [of, other] = ["Radiant Guinsoo's Rageblade", 'Radiant Bloodthirster'].map(
      (name) => index.catalog.items.find((i) => i.name === name)!.id
    );
    const on = (item_id: string, average: number) => ({ item_id, average, boards: 200 });
    const its = {
      unit_id: all.unit_id,
      artifacts: { average: 4, items: [on('worse', 4.2), on('better', 3.8)] },
      radiants: { average: 4.1, items: [on(other, 3.9), on(of, 4)] },
    };
    const { finder, list } = setup({ ...slams, special: its });
    finder.pick(unit);
    await settled();
    const listed = () => list.items.value.map((i) => [i.id, i.delta]);
    expect(list.kinds.value.map((k) => k.none)).toEqual([false, false, false]);
    expect(listed()).toHaveLength(crafted.length);
    finder.showItems('artifact');
    expect(listed()).toEqual([
      ['better', -0.2],
      ['worse', 0.2],
    ]);
    finder.showItems('radiant');
    expect(listed()).toEqual([
      [other, -0.2],
      [of, -0.1],
    ]);
    list.pick(plain.id);
    await settled();
    expect(list.items.value.map((i) => i.id)).toEqual([of]);
    // Made of the one it holds, not one more.
    for (const id of crafted.filter((i) => i !== plain.id).slice(0, 2)) list.pick(id);
    list.pick(of);
    const [, ...items] = finder.terms.value;
    expect(items.map((t) => t.id)).toEqual([
      of,
      ...crafted.filter((i) => i !== plain.id).slice(0, 2),
    ]);
    // Still three at most.
    list.pick('better');
    expect(finder.terms.value.map((t) => t.id)).toEqual([unit.id, of, items[1].id, 'better']);
  });

  test("another champion's artifacts are never listed as this one's", async () => {
    const its = {
      unit_id: 'someone',
      artifacts: { average: 4, items: [{ item_id: 'some', average: 3.9, boards: 200 }] },
      radiants: { average: 4, items: [] },
    };
    const { finder, list } = setup({ ...slams, special: its });
    finder.pick(unit);
    finder.showItems('artifact');
    await settled();
    expect([list.kinds.value, list.kind.value]).toEqual([[], 'completed']);
  });

  test('with no numbers for craftable items, Top starts on what there is', async () => {
    const its = {
      unit_id: all.unit_id,
      artifacts: { average: 4, items: [{ item_id: 'some', average: 3.9, boards: 200 }] },
      radiants: { average: 4, items: [] },
    };
    const none = { ...slams, slams: [], items: [], builds: [], special: its };
    const { finder, list } = setup(none, true);
    finder.pick({ ...unit, star: 3 } as typeof unit);
    await settled();
    expect(list.kinds.value.map((k) => k.none)).toEqual([true, false, true]);
    expect(list.items.value.map((i) => i.id)).toEqual(['some']);
  });

  test('a kind there is none of falls back to the craftable items, and a new search starts there', async () => {
    const its = {
      unit_id: all.unit_id,
      artifacts: { average: 4, items: [{ item_id: 'some', average: 3.9, boards: 200 }] },
      radiants: { average: 4, items: [] },
    };
    const { finder, list } = setup({ ...slams, special: its });
    expect(list.kinds.value).toEqual([]);
    finder.pick(unit);
    await settled();
    finder.showItems('radiant');
    expect(list.kinds.value.filter((k) => k.none).map((k) => k.kind)).toEqual(['radiant']);
    expect(list.kind.value).toBe('completed');
    finder.showItems('artifact');
    expect(list.kind.value).toBe('artifact');
    finder.back();
    finder.pick(unit);
    await settled();
    expect(list.kinds.value).toHaveLength(3);
    expect(list.kind.value).toBe('completed');
  });

  test('a champion at another star is a question for the ranked boards', async () => {
    const { finder, asked } = setup();
    finder.pick({ ...unit, star: 3 } as typeof unit);
    await settled();
    expect(asked).toEqual([]);
  });

  test('so is one at some final levels, or with an item on anyone', async () => {
    const { finder, asked } = setup();
    finder.pick(unit);
    finder.pickLevel(1);
    await settled();
    expect(asked).toEqual([]);
    finder.pickLevel(1);
    finder.pick(itemTerm(index, crafted[0]));
    finder.turn(1);
    await settled();
    expect(asked).toEqual([]);
    finder.turn(1);
    await settled();
    expect(asked).toEqual([[crafted[0]]]);
  });
});
