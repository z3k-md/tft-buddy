// `bun test`. A comp opened up in the Meta list: the emblem filter, the picks, and what Add makes.
import { expect, test } from 'bun:test';
import { effectScope, nextTick, ref } from 'vue';
import setpack from '../../crates/planner/tests/fixtures/setpack.set19.json';
import split from '../../crates/link/tests/fixtures/emblem_split.json';
import pack from '../../crates/link/tests/fixtures/stats.json';
import { pending, settled } from '../testing';
import { CatalogIndex } from './catalog';
import {
  boardToAdd,
  compAsk,
  filterComps,
  NO_PICKS,
  toggleAdd,
  toggleEmblem,
  toggleSwap,
  useEmblemSplit,
} from './comp';
import { pickLineup } from './stats';
import { catalogFromSetpack, type SetPackJson } from './setpack';
import type { AddList, CompView, EmblemSplit, StatsComp } from './statsTypes';

const index = new CatalogIndex(catalogFromSetpack(setpack as SetPackJson));
const comps = pack.comps as StatsComp[];

test("the emblem filter shows each comp's numbers over the boards it keeps", () => {
  const [a, b] = comps;
  const side = (split as EmblemSplit[])[0].with!;
  const sides: EmblemSplit[] = [
    { key: a.key, with: { ...side, lineup: null }, without: side },
    { key: b.key, with: null, without: side },
  ];
  expect(filterComps([a, b], sides, 'any')).toEqual([a, b]);
  expect(filterComps([a, b], null, 'with')).toEqual([a, b]);
  const [only, ...rest] = filterComps([a, b], sides, 'with');
  expect(rest).toEqual([]);
  expect([only.name, only.count, only.avg_place]).toEqual([a.name, side.count, side.avg_place]);
  expect(only.lineups).toEqual(a.lineups);
  expect(filterComps([a, b], sides, 'without')[1].lineups).toEqual([side.lineup!]);
});

test('a pick clicked again lets go, and changing who joins drops those after', () => {
  const held = toggleEmblem(NO_PICKS, 'jazz');
  expect(held.emblem).toBe('jazz');
  expect(toggleEmblem(held, 'rock').emblem).toBe('rock');
  expect(toggleEmblem(held, 'jazz')).toEqual(NO_PICKS);
  const swap = { out: 'a', into: 'b' };
  expect(toggleSwap(toggleSwap(NO_PICKS, swap), swap)).toEqual(NO_PICKS);

  const list = (size: number, picked: string | null): AddList => ({ size, picked, units: [] });
  const lists = [list(9, 'x'), list(10, 'y')];
  expect(toggleAdd(NO_PICKS, [list(9, null)], 0, 'x').adds).toEqual(['x']);
  expect(toggleAdd(NO_PICKS, lists, 1, 'z').adds).toEqual(['x', 'z']);
  expect(toggleAdd(NO_PICKS, lists, 1, 'y').adds).toEqual(['x']);
  expect(toggleAdd(NO_PICKS, lists, 0, 'z').adds).toEqual(['z']);
  expect(toggleAdd(NO_PICKS, lists, 0, 'x').adds).toEqual([]);

  // Boards without an emblem can't be asked for one.
  expect(compAsk(comps[0], [], 'without', held)).toMatchObject({
    with_emblem: false,
    emblem: null,
  });
  expect(compAsk(comps[0], [], 'any', held)).toMatchObject({ with_emblem: null, emblem: 'jazz' });
});

test("Add takes the board shown, its emblem's trait included", () => {
  const emblem = index.emblems[0];
  const view: CompView = {
    board: [
      { unit_id: 'DA_Kayle19', item_ids: ['DA_VoidStaff', emblem.item.id], new: false },
      { unit_id: 'DA_Smeech19', item_ids: [], new: true },
    ],
    games: 1,
    avg_place: 1,
    emblems: [],
    swaps: [],
    adds: [],
    components: [],
  };
  expect(boardToAdd(index, comps[0], view)).toEqual({
    unit_ids: ['DA_Kayle19', 'DA_Smeech19'],
    bonus_traits: [emblem.trait.id],
  });
  expect(boardToAdd(index, comps[0], null)).toEqual({
    unit_ids: pickLineup(comps[0])!.unit_ids,
    bonus_traits: [],
  });
});

test('the emblem split is for the boards here now, and none when it fails', async () => {
  const asked: ReturnType<typeof pending<EmblemSplit[]>>[] = [];
  const emblemSplit = () => {
    asked.push(pending());
    return asked.at(-1)!.promise;
  };
  const boards = ref<string | null>(null);
  const scope = effectScope();
  const result = scope.run(() => useEmblemSplit({ emblemSplit }, () => boards.value))!;
  expect(asked).toHaveLength(0);
  const set = async (to: string | null) => {
    boards.value = to;
    await nextTick();
  };
  await set('one');
  await set('two');
  const [old, now] = [[], split as EmblemSplit[]];
  asked[1].resolve(now);
  await settled();
  asked[0].resolve(old);
  await settled();
  expect(result.value).toBe(now);

  await set('three');
  asked[2].reject('no boards');
  await settled();
  expect(result.value).toBeNull();

  await set('four');
  await set(null);
  asked[3].resolve(now);
  await settled();
  expect(result.value).toBeNull();
  scope.stop();
});
