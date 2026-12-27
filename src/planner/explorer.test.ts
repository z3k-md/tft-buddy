// `bun test`. What Explorer holds, how a comp's card shares its room, and the question behind it.
import { expect, test } from 'bun:test';
import { effectScope, nextTick, ref } from 'vue';
import setpack from '../../crates/planner/tests/fixtures/setpack.set19.json';
import { mountSetup, pending, settled } from '../testing';
import { CatalogIndex } from './catalog';
import {
  canHold,
  carryRows,
  craftable,
  fmtShare,
  letGo,
  planEmblems,
  toHolding,
  useAnswers,
  useExplorer,
} from './explorer';
import { catalogFromSetpack, type SetPackJson } from './setpack';
import type { Exploration, ExploreComp, Holding } from './types';

const index = new CatalogIndex(catalogFromSetpack(setpack as SetPackJson));
const SWORD = 'DA_Component_BFSword';
const GLOVE = 'DA_Component_SparringGloves';
const BOW = 'DA_Component_RecurveBow';
const byName = (name: string) => index.catalog.items.find((i) => i.name === name)!;
const IE = byName('Infinity Edge');
const GS = byName('Giant Slayer');
const unit = index.units[0].id;

test("opens with the plan's emblems, one a copy", () => {
  const { item, trait } = index.emblems[0];
  const bonus_traits = [trait.id, 'gone', trait.id];
  expect(planEmblems(index, { bonus_traits })).toEqual([item.id, item.id]);
});

test('sorts what is held into items, components and champions', () => {
  expect(toHolding(index, [SWORD, IE.id, unit, SWORD])).toEqual({
    items: [IE.id],
    components: [SWORD, SWORD],
    units: [unit],
  });
  expect(letGo([SWORD, IE.id, SWORD], SWORD)).toEqual([SWORD, IE.id]);
});

test('holds up to twelve things, eight of them components, and a champion once', () => {
  expect(canHold(index, Array(12).fill(IE.id), IE.id)).toBe(false);
  expect(canHold(index, Array(8).fill(SWORD), SWORD)).toBe(false);
  expect(canHold(index, Array(8).fill(SWORD), IE.id)).toBe(true);
  expect(canHold(index, [unit], unit)).toBe(false);
});

test('an item can be made from its two components, two of one if it takes two', () => {
  expect(craftable(IE, [SWORD, GLOVE])).toBe(true);
  expect(craftable(IE, [SWORD, SWORD])).toBe(false);
  const deathblade = byName('Deathblade');
  expect(craftable(deathblade, [SWORD])).toBe(false);
  expect(craftable(deathblade, [SWORD, SWORD])).toBe(true);
});

const comp = (over: Partial<ExploreComp>): ExploreComp => ({
  key: 'k',
  name: 'Comp',
  expected: 4,
  games: 100,
  fit: 0.5,
  crafted: [],
  left: [],
  lineup: null,
  carries: [],
  ...over,
});
const next = (n: number) =>
  Array.from({ length: n }, () => ({ item_id: GS.id, delta: -0.1, used: 0.2 }));

test("a card tells what is to be made from what is held, and a leftover's items", () => {
  const [row] = carryRows(
    index,
    comp({
      crafted: [IE.id],
      left: [BOW],
      carries: [{ unit_id: unit, item_ids: [IE.id, IE.id], next: next(1) }],
    }),
    [IE.id, SWORD, GLOVE, BOW]
  );
  expect(row.items.map((i) => i.make)).toEqual([false, true]);
  expect(row.slot).toBe(3);
  expect(row.next[0].started).toBe(true);
});

test('carries share the room for next items evenly', () => {
  const shown = (...counts: number[]) =>
    carryRows(
      index,
      comp({ carries: counts.map((n) => ({ unit_id: unit, item_ids: [], next: next(n) })) }),
      []
    ).map((c) => c.next.length);
  expect(shown(9)).toEqual([6]);
  expect(shown(9, 9)).toEqual([3, 3]);
  expect(shown(0, 9)).toEqual([0, 6]);
  expect(shown(9, 9, 9)).toEqual([2, 1, 1]);
  expect(shown(9, 9, 9, 9, 9)).toEqual([1, 0, 0, 0, 0]);
});

test('a share under one percent keeps a decimal', () => {
  expect([0.699, 0.0149, 0.0072].map(fmtShare)).toEqual(['70%', '1%', '0.7%']);
});

test('asks one question at a time, skips ones the player has left, and keeps answers', async () => {
  const asked: { holding: Holding; answer: (boards: number) => void }[] = [];
  const held = ref<string[]>([]);
  const boards = ref('one');
  const active = ref(true);
  const settle = async () => {
    for (let i = 0; i < 6; i++) await Promise.resolve();
    await nextTick();
  };
  const scope = effectScope();
  const { result, busy } = scope.run(() =>
    useExplorer(
      {
        explore: (holding) =>
          new Promise<Exploration>((done) =>
            asked.push({ holding, answer: (n) => done({ boards: n, comps: [], drops: [] }) })
          ),
      },
      () => ({ items: held.value, components: [], units: [] }),
      () => boards.value,
      active
    )
  )!;
  await settle();
  held.value = ['a'];
  await settle();
  held.value = ['a', 'b'];
  await settle();
  expect(asked).toHaveLength(1);
  asked[0].answer(1);
  await settle();
  expect(asked.map((a) => a.holding.items)).toEqual([[], ['a', 'b']]);
  expect(busy.value).toBe(true);
  asked[1].answer(2);
  await settle();
  expect([result.value?.boards, busy.value]).toEqual([2, false]);
  // Known already, in any order.
  held.value = [];
  await settle();
  expect(result.value?.boards).toBe(1);
  held.value = ['b', 'a'];
  await settle();
  expect([result.value?.boards, asked.length]).toEqual([2, 2]);
  // Nothing is asked while it's away, and new boards are asked again.
  active.value = false;
  boards.value = 'two';
  await settle();
  expect(asked).toHaveLength(2);
  active.value = true;
  await settle();
  expect(asked).toHaveLength(3);
  scope.stop();
});

/** `useAnswers` over questions and boards set by hand; each one asked waits to be answered. */
function answers() {
  const asked: ({ question: string } & ReturnType<typeof pending<string>>)[] = [];
  const question = ref('a');
  const boards = ref('one');
  const got = mountSetup(() =>
    useAnswers<string, string>(
      (q) => {
        asked.push({ question: q, ...pending() });
        return asked.at(-1)!.promise;
      },
      () => question.value,
      String,
      () => boards.value,
      ref(true)
    )
  ).result;
  return { ...got, asked, question, boards };
}

test("an answer from the old boards isn't kept for the new ones", async () => {
  const { asked, question, boards, result } = answers();
  await settled();
  boards.value = 'two';
  question.value = 'b';
  await settled();
  asked[0].resolve('a from one');
  await settled();
  asked[1].resolve('b from two');
  await settled();
  question.value = 'a';
  await settled();
  expect(asked.map((a) => a.question)).toEqual(['a', 'b', 'a']);
  asked[2].resolve('a from two');
  await settled();
  expect(result.value).toBe('a from two');
});

test('a failed question says why, and a retry asks it again', async () => {
  const { asked, result, error, busy, retry } = answers();
  await settled();
  asked[0].reject('the boards are gone');
  await settled();
  expect([result.value, error.value, busy.value]).toEqual([null, 'the boards are gone', false]);
  retry();
  await settled();
  expect([error.value, busy.value]).toEqual(['', true]);
  asked[1].resolve('here');
  await settled();
  expect([result.value, error.value, busy.value]).toEqual(['here', '', false]);
});
