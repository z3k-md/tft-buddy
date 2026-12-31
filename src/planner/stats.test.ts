// `bun test`. The overview, kept current.
import { expect, test } from 'bun:test';
import { mountSetup, pending, settled } from '../testing';
import type { OverviewPack, StatsOverview } from '../contract';
import type { PlannerBridge } from './bridge';
import { useStats } from './stats';

test('the overview is asked for again on each event, and an older answer never replaces a newer one', async () => {
  const asked: ReturnType<typeof pending<StatsOverview>>[] = [];
  let changed = () => {};
  const bridge = {
    stats: () => {
      asked.push(pending());
      return asked.at(-1)!.promise;
    },
    onStats: async (cb: () => void) => {
      changed = cb;
      return () => undefined;
    },
  } as unknown as PlannerBridge;
  const { overview, pack } = mountSetup(() => useStats(bridge)).result;
  await settled();
  changed();
  expect(asked).toHaveLength(2);
  const ready = { status: { kind: 'ready' }, fetched_ms: 1, pack: {} as OverviewPack } as const;
  asked[1].resolve(ready);
  await settled();
  asked[0].resolve({ status: { kind: 'loading' }, fetched_ms: null, pack: null });
  await settled();
  expect(overview.value).toBe(ready);
  expect(pack.value).toBe(ready.pack);
  // One that fails leaves what was there.
  changed();
  asked[2].reject('no backend');
  await settled();
  expect(overview.value).toBe(ready);
});
