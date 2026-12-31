// `bun test`. The comps' boards with an emblem and without.
import { expect, test } from 'bun:test';
import { effectScope, nextTick, ref } from 'vue';
import split from '../../../crates/link/tests/fixtures/emblem_split.json';
import pack from '../../../crates/link/tests/fixtures/stats.json';
import { pending, settled } from '../../testing';
import { filterComps, useEmblemSplit } from './comp';
import type { EmblemSplit, StatsComp } from '../contract/statsTypes';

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
